//! Decides which declaration a written name means.
//!
//! A reference is *exact* when scope, imports or a declared type lead to it. It is
//! *inferred* when the project has only one thing it could be. Everything else is
//! counted as outside the project or unresolved, never drawn.

use foldhash::{HashMap, HashMapExt};
use std::sync::Arc;

use super::modules::{family, Family, Manifests, Module, Modules};
use super::record::{FileRecord, Kind};
use super::{Edge, EdgeKind, End, Link, Resolution};
use crate::flow::{Ix, Name, Path, Root, SlotKind};
use crate::syntax::DeclarationKind;

const DEPTH: usize = 12;

/// What a name leads to.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Symbol(u32),
    Module(Module),
    /// Known to come from outside: its members are too.
    Outside,
}

/// The type of every variable and call result, as far as the code says.
///
/// Types depend on each other in chains and cycles, so they are found in rounds: each
/// round reads only what earlier rounds settled. That keeps the work proportional to
/// the project and the answer the same on every run.
#[derive(Debug, Clone, Default)]
pub struct Types {
    slots: Vec<Vec<Option<Target>>>,
    calls: Vec<Vec<Option<Target>>>,
}

const ROUNDS: usize = 8;

struct Import {
    module: Module,
    rest: Vec<String>,
}

pub struct Linker<'a> {
    files: &'a [&'a FileRecord],
    /// First global symbol of each file.
    offsets: &'a [u32],
    modules: Modules<'a>,
    imports: Vec<Vec<Import>>,
    top: Vec<HashMap<&'a str, Vec<u32>>>,
    members: HashMap<u32, HashMap<&'a str, Vec<u32>>>,
    /// Members written outside their type, by type name.
    qualified: HashMap<(Family, &'a str, &'a str), Vec<u32>>,
    functions: HashMap<(Family, &'a str), Vec<u32>>,
    methods: HashMap<(Family, &'a str), Vec<u32>>,
    bases: HashMap<u32, Vec<u32>>,
    /// Implementation blocks written away from their type.
    implements: HashMap<u32, u32>,
    types: Arc<Types>,
}

impl<'a> Linker<'a> {
    pub fn new(files: &'a [&'a FileRecord], offsets: &'a [u32], manifests: &'a Manifests) -> Self {
        let modules = Modules::new(files, manifests);
        let imports = super::in_parallel(files.len(), |ix| {
            let file = files[ix];
            let find = |i: &crate::flow::Import| {
                let (module, rest) = modules.find(ix as u32, file, &i.module, i.nesting);
                Import { module, rest }
            };
            file.flow.imports.iter().map(find).collect()
        });
        let mut top = vec![HashMap::<&str, Vec<u32>>::new(); files.len()];
        let mut members: HashMap<u32, HashMap<&str, Vec<u32>>> = HashMap::new();
        let mut qualified: HashMap<(Family, &str, &str), Vec<u32>> = HashMap::new();
        let mut functions: HashMap<(Family, &str), Vec<u32>> = HashMap::new();
        let mut methods: HashMap<(Family, &str), Vec<u32>> = HashMap::new();
        let mut implementations = Vec::new();
        for (ix, file) in files.iter().enumerate() {
            let family = family(file.dialect);
            // Namespaces of these languages are open to the whole file.
            let open = matches!(family, Family::C | Family::CSharp);
            for (at, symbol) in (offsets[ix]..).zip(&file.symbols) {
                let name = symbol.name.as_str();
                let mut parent = symbol.parent;
                while let Some(p) =
                    parent.filter(|p| open && file.symbols[*p as usize].kind == Kind::Module)
                {
                    parent = file.symbols[p as usize].parent;
                }
                if let Some(written) = symbol.parent.filter(|p| Some(*p) != parent) {
                    let inside = members.entry(offsets[ix] + written).or_default();
                    inside.entry(name).or_default().push(at);
                }
                match (parent, symbol.qualifier.as_deref()) {
                    (Some(parent), qualifier) => {
                        if family == Family::Lua && qualifier.is_some() {
                            // The table is what `require` gives back.
                            top[ix].entry(name).or_default().push(at);
                        }
                        let inside = members.entry(offsets[ix] + parent).or_default();
                        inside.entry(name).or_default().push(at);
                    }
                    (None, Some(qualifier)) => {
                        let key = (family, qualifier, name);
                        qualified.entry(key).or_default().push(at);
                        top[ix].entry(name).or_default().push(at);
                    }
                    (None, None) if symbol.role == DeclarationKind::Implementation => {
                        implementations.push((ix as u32, at));
                    }
                    (None, None) => top[ix].entry(name).or_default().push(at),
                }
                if symbol.kind.is_callable() && symbol.has_body {
                    let belongs = symbol.qualifier.is_some()
                        || parent.is_some_and(|p| file.symbols[p as usize].kind.is_type());
                    let index = if belongs {
                        &mut methods
                    } else {
                        &mut functions
                    };
                    index.entry((family, name)).or_default().push(at);
                }
            }
        }
        let mut linker = Self {
            files,
            offsets,
            modules,
            imports,
            top,
            members,
            qualified,
            functions,
            methods,
            bases: HashMap::new(),
            implements: HashMap::new(),
            types: Arc::default(),
        };
        for (ix, block) in implementations {
            let name = &linker.symbol(block).name;
            let Some(Target::Symbol(of)) = linker.name(ix, None, name, 0) else {
                continue;
            };
            if !linker.symbol(of).kind.is_type() {
                continue;
            }
            linker.implements.insert(block, of);
            for (name, found) in linker.members.get(&block).cloned().unwrap_or_default() {
                let members = linker.members.entry(of).or_default();
                members.entry(name).or_default().extend(found);
            }
        }
        let mut bases: HashMap<u32, Vec<u32>> = HashMap::new();
        for ix in 0..files.len() as u32 {
            for base in &files[ix as usize].flow.bases {
                let Some(owner) = files[ix as usize].owner(Some(base.owner)) else {
                    continue;
                };
                let owner = offsets[ix as usize] + owner;
                if let Some(Target::Symbol(target)) =
                    linker.written_type(ix, Some(owner), &base.name, 0)
                {
                    if target != owner && linker.symbol(target).kind.is_type() {
                        bases.entry(owner).or_default().push(target);
                    }
                }
            }
        }
        linker.bases = bases;
        linker
    }

    /// Reuses types settled for exactly these files.
    pub fn with_types(mut self, types: Arc<Types>) -> Self {
        self.types = types;
        self
    }

    pub fn settle_types(&mut self) -> Arc<Types> {
        let unknown = |count: fn(&FileRecord) -> usize| -> Vec<Vec<Option<Target>>> {
            self.files.iter().map(|f| vec![None; count(f)]).collect()
        };
        self.types = Arc::new(Types {
            slots: unknown(|f| f.flow.slots.len()),
            calls: unknown(|f| f.flow.calls.len()),
        });
        for _ in 0..ROUNDS {
            let found = super::in_parallel(self.files.len(), |ix| self.round(ix as u32));
            let types = Arc::make_mut(&mut self.types);
            let mut settled = false;
            for (ix, (slots, calls)) in found.into_iter().enumerate() {
                settled |= !slots.is_empty() || !calls.is_empty();
                for (at, target) in slots {
                    types.slots[ix][at] = Some(target);
                }
                for (at, target) in calls {
                    types.calls[ix][at] = Some(target);
                }
            }
            if !settled {
                break;
            }
        }
        self.types.clone()
    }

    #[allow(clippy::type_complexity)]
    fn round(&self, ix: u32) -> (Vec<(usize, Target)>, Vec<(usize, Target)>) {
        let open = |types: &[Option<Target>]| -> Vec<usize> {
            (0..types.len()).filter(|at| types[*at].is_none()).collect()
        };
        let slots = open(&self.types.slots[ix as usize])
            .into_iter()
            .filter_map(|at| Some((at, self.find_slot_type(ix, at as Ix)?)))
            .collect();
        let calls = open(&self.types.calls[ix as usize])
            .into_iter()
            .filter_map(|at| Some((at, self.find_result(ix, at as Ix)?)))
            .collect();
        (slots, calls)
    }

    fn file_of(&self, symbol: u32) -> u32 {
        self.offsets.partition_point(|first| *first <= symbol) as u32 - 1
    }

    fn symbol(&self, symbol: u32) -> &'a super::Symbol {
        let file = self.file_of(symbol) as usize;
        &self.files[file].symbols[(symbol - self.offsets[file]) as usize]
    }

    fn family(&self, file: u32) -> Family {
        family(self.files[file as usize].dialect)
    }

    fn global(&self, file: u32, local: u32) -> u32 {
        self.offsets[file as usize] + local
    }

    /// Prefers a definition over a prototype or an overload signature.
    fn best(&self, found: &[u32]) -> Option<u32> {
        let chosen = found
            .iter()
            .copied()
            .find(|s| self.symbol(*s).has_body)
            .or_else(|| found.first().copied())?;
        Some(self.definition(chosen))
    }

    /// The body behind a prototype, when the project has exactly one.
    fn definition(&self, symbol: u32) -> u32 {
        let declared = self.symbol(symbol);
        let file = self.file_of(symbol);
        if declared.has_body || !declared.kind.is_callable() || self.family(file) != Family::C {
            return symbol;
        }
        let owner = declared
            .parent
            .map(|p| &self.files[file as usize].symbols[p as usize])
            .filter(|p| p.kind.is_type());
        let found = match owner {
            Some(owner) => {
                self.qualified
                    .get(&(Family::C, owner.name.as_str(), declared.name.as_str()))
            }
            None => self.functions.get(&(Family::C, declared.name.as_str())),
        };
        match found.map(Vec::as_slice) {
            Some([only]) if self.symbol(*only).has_body => *only,
            _ => symbol,
        }
    }

    fn enclosing_type(&self, file: u32, owner: Option<u32>) -> Option<u32> {
        let mut current = owner;
        while let Some(at) = current {
            let symbol = self.symbol(at);
            if symbol.kind.is_type() {
                return Some(self.implements.get(&at).copied().unwrap_or(at));
            }
            if let Some(qualifier) = symbol
                .qualifier
                .as_deref()
                .filter(|_| symbol.parent.is_none())
            {
                return match self.name(file, None, qualifier, 0) {
                    Some(Target::Symbol(found)) if self.symbol(found).kind.is_type() => Some(found),
                    _ => None,
                };
            }
            current = symbol.parent.map(|p| self.global(file, p));
        }
        None
    }

    fn member(&self, of: u32, name: &str, depth: usize) -> Option<u32> {
        if depth > DEPTH {
            return None;
        }
        if let Some(found) = self.members.get(&of).and_then(|m| m.get(name)) {
            return self.best(found);
        }
        let declared = self.symbol(of);
        let family = self.family(self.file_of(of));
        if declared.kind.is_type() {
            if let Some(found) = self.qualified.get(&(family, declared.name.as_str(), name)) {
                return self.best(found);
            }
        }
        self.bases
            .get(&of)?
            .iter()
            .find_map(|base| self.member(*base, name, depth + 1))
    }

    fn inside(&self, module: &Module, name: &str, depth: usize) -> Option<Target> {
        if depth > DEPTH {
            return None;
        }
        match module {
            Module::External | Module::Missing => Some(Target::Outside),
            Module::Folder(_) => self
                .modules
                .child(module, self.files, name)
                .map(Target::Module),
            Module::Files(files) => files.iter().find_map(|ix| {
                let found = self.top[*ix as usize].get(name)?;
                self.best(found).map(Target::Symbol)
            }),
            Module::File(ix) => {
                let file = self.files[*ix as usize];
                if name == "default" {
                    let named = file.flow.default_export.as_deref();
                    return named
                        .and_then(|name| self.inside(module, name, depth + 1))
                        .or(Some(Target::Module(module.clone())));
                }
                if let Some(found) = self.top[*ix as usize].get(name) {
                    return self.best(found).map(Target::Symbol);
                }
                if let Some(child) = self.modules.child(module, self.files, name) {
                    return Some(Target::Module(child));
                }
                let passes_on = matches!(self.family(*ix), Family::Python | Family::Lua);
                self.imported(*ix, name, !passes_on, depth + 1)
            }
        }
    }

    /// Follows the file's own imports. `public` keeps to what it passes on.
    fn imported(&self, ix: u32, name: &str, public: bool, depth: usize) -> Option<Target> {
        if depth > DEPTH {
            return None;
        }
        let file = self.files[ix as usize];
        let imports = || file.flow.imports.iter().zip(&self.imports[ix as usize]);
        for (written, import) in imports().filter(|(w, _)| w.reexport || !public) {
            if written.alias.as_deref() == Some(name) {
                return Some(self.follow(import, None, depth));
            }
            if let Some(named) = written.names.iter().find(|n| n.local == name) {
                return Some(self.follow(import, Some(&named.original), depth));
            }
        }
        for (_, import) in imports().filter(|(w, _)| w.wildcard && (w.reexport || !public)) {
            if matches!(import.module, Module::External | Module::Missing) {
                continue;
            }
            match self.follow(import, Some(name), depth) {
                Target::Outside => {}
                found => return Some(found),
            }
        }
        None
    }

    fn follow(&self, import: &Import, name: Option<&str>, depth: usize) -> Target {
        let mut current = Target::Module(import.module.clone());
        if matches!(import.module, Module::External | Module::Missing) {
            return Target::Outside;
        }
        for part in import.rest.iter().map(String::as_str).chain(name) {
            match self.step(&current, part, depth + 1) {
                Some(next) => current = next,
                None => return Target::Outside,
            }
        }
        current
    }

    /// What `.name` or `::name` means on something already found.
    fn step(&self, from: &Target, name: &str, depth: usize) -> Option<Target> {
        if depth > DEPTH {
            return None;
        }
        match from {
            Target::Outside => Some(Target::Outside),
            Target::Module(module) => self.inside(module, name, depth),
            Target::Symbol(symbol) => match self.symbol(*symbol).kind {
                Kind::Type | Kind::Contract | Kind::Module => {
                    self.member(*symbol, name, 0).map(Target::Symbol)
                }
                Kind::Data => {
                    // An object literal holds its own members.
                    if let Some(found) = self.member(*symbol, name, 0) {
                        return Some(Target::Symbol(found));
                    }
                    let typed = self.type_of_symbol(*symbol)?;
                    self.step(&typed, name, depth + 1)
                }
                _ => None,
            },
        }
    }

    fn name(&self, file: u32, owner: Option<u32>, name: &str, depth: usize) -> Option<Target> {
        let family = self.family(file);
        if name == "super" {
            let of = self.enclosing_type(file, owner)?;
            return match self.bases.get(&of).and_then(|b| b.first()) {
                Some(base) => Some(Target::Symbol(*base)),
                None => Some(Target::Outside),
            };
        }
        if name == "Self" && family == Family::Rust {
            return self.enclosing_type(file, owner).map(Target::Symbol);
        }
        // Outwards through the parts that contain the reference.
        let bare_members = matches!(family, Family::Kotlin | Family::CSharp | Family::C);
        let mut current = owner;
        while let Some(at) = current {
            let symbol = self.symbol(at);
            if !symbol.kind.is_type() || bare_members {
                if let Some(found) = self.member(at, name, 0) {
                    return Some(Target::Symbol(found));
                }
            } else if let Some(found) = self.members.get(&at).and_then(|m| m.get(name)) {
                // Types nested in types are in scope by name; members are not.
                if let Some(found) = self.best(found).filter(|f| self.symbol(*f).kind.is_type()) {
                    return Some(Target::Symbol(found));
                }
            }
            if bare_members && symbol.parent.is_none() && symbol.qualifier.is_some() {
                let of = self.enclosing_type(file, Some(at));
                if let Some(found) = of.and_then(|of| self.member(of, name, 0)) {
                    return Some(Target::Symbol(found));
                }
            }
            current = symbol.parent.map(|p| self.global(file, p));
        }
        if let Some(found) = self.top[file as usize].get(name) {
            return self.best(found).map(Target::Symbol);
        }
        if let Some(found) = self.imported(file, name, false, depth) {
            return Some(found);
        }
        if let Some(peers) = self.modules.peers(self.files[file as usize]) {
            if let Some(found) = self.inside(&Module::Files(peers), name, depth) {
                return Some(found);
            }
        }
        if family == Family::Rust {
            // `store::open()` with `mod store;` in this file, or a known crate.
            let (module, rest) = self.modules.find(file, self.files[file as usize], name, 0);
            if rest.is_empty() && matches!(module, Module::File(_)) {
                return Some(Target::Module(module));
            }
        }
        None
    }

    /// The type a value has, as far as the code says.
    fn type_of_symbol(&self, symbol: u32) -> Option<Target> {
        let declared = self.symbol(symbol);
        if declared.kind.is_type() {
            return Some(Target::Symbol(symbol));
        }
        // Names are also looked up before any type is settled.
        let slots = self.types.slots.get(self.file_of(symbol) as usize)?;
        slots.get(declared.slot? as usize)?.clone()
    }

    fn find_slot_type(&self, file: u32, slot: Ix) -> Option<Target> {
        let record = self.files[file as usize];
        let slot = &record.flow.slots[slot as usize];
        let owner = record.owner(slot.owner).map(|o| self.global(file, o));
        if let Some(written) = &slot.type_name {
            return Some(self.named_type(file, owner, written, 0));
        }
        if slot.sources.is_empty() && !slot.text.is_empty() {
            // Written out in place: a list, a string, a number.
            return Some(Target::Outside);
        }
        slot.sources
            .iter()
            .find_map(|source| self.type_of(file, owner, source, 0))
    }

    /// A type as written, such as `store.Store`.
    fn written_type(
        &self,
        file: u32,
        owner: Option<u32>,
        written: &str,
        depth: usize,
    ) -> Option<Target> {
        if written.starts_with("crate.") || written.starts_with("super.") {
            let mut parts = written.split('.').map(Name::from);
            let path = Path {
                root: Root::Name(parts.next()?),
                rest: parts.collect(),
            };
            return self.target(file, owner, &path, depth);
        }
        let mut parts = written.split('.');
        let mut current = self.name(file, owner, parts.next()?, depth)?;
        for part in parts {
            current = self.step(&current, part, depth + 1)?;
        }
        Some(current)
    }

    fn named_type(&self, file: u32, owner: Option<u32>, written: &str, depth: usize) -> Target {
        match self.written_type(file, owner, written, depth) {
            Some(Target::Symbol(found)) if self.symbol(found).kind == Kind::Data => {
                self.type_of_symbol(found).unwrap_or(Target::Outside)
            }
            Some(found) => found,
            // A declared type the project does not declare is somebody else's.
            None => Target::Outside,
        }
    }

    fn type_of(&self, file: u32, owner: Option<u32>, path: &Path, depth: usize) -> Option<Target> {
        if depth > DEPTH {
            return None;
        }
        let found = if path.rest.is_empty() {
            self.start(file, owner, &path.root, depth)?
        } else {
            self.target(file, owner, path, depth)?
        };
        match found {
            Target::Symbol(symbol) => self.type_of_symbol(symbol),
            other => Some(other),
        }
    }

    /// What the first part of a path stands for when something is read from it.
    fn start(&self, file: u32, owner: Option<u32>, root: &Root, depth: usize) -> Option<Target> {
        match root {
            Root::Slot(slot) => {
                let record = self.files[file as usize];
                let declared = record.flow.slots[*slot as usize].declaration;
                // A file-level value is itself a part of the project.
                let part = record
                    .owner(declared)
                    .filter(|local| record.symbols[*local as usize].slot == Some(*slot));
                match part {
                    Some(local) => Some(Target::Symbol(self.global(file, local))),
                    None => self.types.slots[file as usize][*slot as usize].clone(),
                }
            }
            Root::This => self.enclosing_type(file, owner).map(Target::Symbol),
            Root::Name(name) => {
                let found = self.name(file, owner, name, depth);
                // Only these can use a name that nothing they read introduces.
                let loose = matches!(self.family(file), Family::C | Family::Lua);
                found.or((!loose).then_some(Target::Outside))
            }
            Root::Call(call) => self.types.calls[file as usize][*call as usize].clone(),
        }
    }

    fn find_result(&self, file: u32, call: Ix) -> Option<Target> {
        let depth = 0;
        let record = self.files[file as usize];
        let call = &record.flow.calls[call as usize];
        let owner = record.owner(call.owner).map(|o| self.global(file, o));
        let callee = match self.target(file, owner, &call.callee, depth)? {
            Target::Symbol(callee) => callee,
            other => return Some(other),
        };
        let declared = self.symbol(callee);
        if declared.kind.is_type() {
            return Some(Target::Symbol(callee));
        }
        let home = self.file_of(callee);
        let function = &self.files[home as usize].flow.functions[declared.function? as usize];
        if let Some(written) = &function.return_type {
            return Some(self.named_type(home, Some(callee), written, depth + 1));
        }
        function
            .returns
            .iter()
            .find_map(|path| self.type_of(home, Some(callee), path, depth + 1))
    }

    fn target(&self, file: u32, owner: Option<u32>, path: &Path, depth: usize) -> Option<Target> {
        if let Root::Name(first) = &path.root {
            if self.family(file) == Family::Rust && matches!(&**first, "crate" | "super") {
                let written = std::iter::once(first).chain(&path.rest);
                let written = written.map(|part| &**part).collect::<Vec<_>>().join("::");
                let record = self.files[file as usize];
                let (module, rest) = self.modules.find(file, record, &written, 0);
                let import = Import { module, rest };
                return Some(self.follow(&import, None, depth));
            }
        }
        let mut current = self.start(file, owner, &path.root, depth)?;
        if matches!(path.root, Root::Slot(_) | Root::Call(_)) && path.rest.is_empty() {
            // Reading a variable is not a reference to its type.
            return match (&path.root, current) {
                (Root::Slot(_), Target::Symbol(s)) if !self.symbol(s).kind.is_type() => {
                    Some(Target::Symbol(s))
                }
                _ => None,
            };
        }
        for part in &path.rest {
            current = self.step(&current, part, depth + 1)?;
        }
        Some(current)
    }

    fn resolve(&self, file: u32, owner: Option<u32>, path: &Path) -> Resolution {
        let family = self.family(file);
        match self.target(file, owner, path, 0) {
            Some(Target::Symbol(symbol)) => return Resolution::exact(End::Symbol(symbol)),
            Some(Target::Module(Module::File(ix))) => return Resolution::exact(End::File(ix)),
            Some(_) => return Resolution::Outside,
            None => {}
        }
        let (index, name) = match (&path.root, path.rest.last()) {
            (_, Some(name)) => {
                // A receiver whose type is known simply does not have this member here.
                let mut receiver = path.clone();
                receiver.rest.pop();
                let known = self.type_of(file, owner, &receiver, 0).is_some();
                if known || COMMON.contains(&&**name) {
                    return Resolution::Unknown;
                }
                (&self.methods, name)
            }
            (Root::Name(name), None) => (&self.functions, name),
            _ => return Resolution::Unknown,
        };
        match index.get(&(family, &**name)).map(Vec::as_slice) {
            Some([only]) => Resolution::Link(Link {
                end: End::Symbol(*only),
                exact: false,
            }),
            _ => Resolution::Unknown,
        }
    }

    /// Everything one file refers to: a resolution per call, and its edges.
    pub fn file(&self, ix: u32) -> (Vec<Resolution>, Vec<Edge>) {
        let record = self.files[ix as usize];
        let mut edges = Vec::new();
        let global = |owner: Option<Ix>| record.owner(owner).map(|o| self.global(ix, o));
        let from = |owner: Option<u32>| owner.map_or(End::File(ix), End::Symbol);
        let mut add = |from: End, kind: EdgeKind, link: Link| {
            if from != link.end {
                edges.push(Edge {
                    from,
                    to: link.end,
                    kind,
                    exact: link.exact,
                });
            }
        };
        // The data a path passes through on its way to a member.
        let through = |owner: Option<u32>, path: &Path| {
            let (_, before) = path.rest.split_last()?;
            let path = Path {
                root: path.root.clone(),
                rest: before.to_vec(),
            };
            self.memory(ix, owner, &path).map(|s| Link {
                end: End::Symbol(s),
                exact: true,
            })
        };
        let mut calls = Vec::with_capacity(record.flow.calls.len());
        for call in &record.flow.calls {
            let owner = global(call.owner);
            let resolution = match self.resolve(ix, owner, &call.callee) {
                Resolution::Unknown if call.passes => Resolution::Outside,
                found => found,
            };
            if let Resolution::Link(link) = resolution {
                add(from(owner), EdgeKind::Call, link);
            }
            if let Some(link) = through(owner, &call.callee) {
                add(from(owner), EdgeKind::Read, link);
            }
            calls.push(resolution);
        }
        let reads = record.flow.reads.iter().map(|r| (r, EdgeKind::Read));
        let writes = record
            .flow
            .writes
            .iter()
            .map(|w| (&w.access, EdgeKind::Write));
        for (access, kind) in reads.chain(writes) {
            let owner = global(access.owner);
            let found = match self.target(ix, owner, &access.path, 0) {
                Some(Target::Symbol(symbol)) => Some(Link {
                    end: End::Symbol(symbol),
                    exact: true,
                }),
                _ => through(owner, &access.path),
            };
            if let Some(link) = found {
                let End::Symbol(symbol) = link.end else {
                    continue;
                };
                let kind = match self.symbol(symbol).kind {
                    Kind::Type | Kind::Contract => EdgeKind::Type,
                    Kind::Module => continue,
                    _ => kind,
                };
                add(from(owner), kind, link);
            }
        }
        for used in &record.type_uses {
            let owner = used.owner.map(|o| self.global(ix, o));
            if let Some(Target::Symbol(found)) = self.name(ix, owner, &used.name, 0) {
                if self.symbol(found).kind.is_type() {
                    add(
                        from(owner),
                        EdgeKind::Type,
                        Link {
                            end: End::Symbol(found),
                            exact: true,
                        },
                    );
                }
            }
        }
        for base in &record.flow.bases {
            let owner = global(Some(base.owner));
            if let Some(Target::Symbol(found)) = self.written_type(ix, owner, &base.name, 0) {
                add(
                    from(owner),
                    EdgeKind::Inherit,
                    Link {
                        end: End::Symbol(found),
                        exact: true,
                    },
                );
            }
        }
        for (written, import) in record.flow.imports.iter().zip(&self.imports[ix as usize]) {
            let mut targets = Vec::new();
            match &import.module {
                Module::File(target) if written.names.is_empty() || import.rest.is_empty() => {
                    targets.push(*target);
                }
                Module::File(_) | Module::Files(_) | Module::Folder(_) => {}
                Module::External | Module::Missing => continue,
            }
            for name in &written.names {
                match self.follow(import, Some(&name.original), 0) {
                    Target::Symbol(symbol) => targets.push(self.file_of(symbol)),
                    Target::Module(Module::File(file)) => targets.push(file),
                    _ => {}
                }
            }
            targets.sort_unstable();
            targets.dedup();
            for target in targets {
                add(
                    End::File(ix),
                    EdgeKind::Import,
                    Link {
                        end: End::File(target),
                        exact: true,
                    },
                );
            }
        }
        // Building on a type already says that it is used.
        let inherits: Vec<_> = edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Inherit)
            .map(|e| (e.from, e.to))
            .collect();
        edges.retain(|e| e.kind != EdgeKind::Type || !inherits.contains(&(e.from, e.to)));
        (calls, edges)
    }

    /// The stored data a path reads or writes, if the project declares it.
    pub fn memory(&self, file: u32, owner: Option<u32>, path: &Path) -> Option<u32> {
        (0..=path.rest.len()).rev().find_map(|kept| {
            let shorter = Path {
                root: path.root.clone(),
                rest: path.rest[..kept].to_vec(),
            };
            match self.target(file, owner, &shorter, 0) {
                Some(Target::Symbol(s)) if self.symbol(s).kind == Kind::Data => Some(s),
                _ => None,
            }
        })
    }

    /// Parameters of whatever a call to `symbol` runs, with their file.
    pub fn parameters(&self, end: End) -> Option<(u32, Vec<Ix>)> {
        let symbol = match end {
            End::File(file) => return Some((file, props(self.files[file as usize]))),
            End::Symbol(symbol) => symbol,
        };
        let declared = self.symbol(symbol);
        if declared.kind.is_type() {
            let file = self.file_of(symbol);
            let constructor = [
                "constructor",
                "__init__",
                "new",
                "init",
                declared.name.as_str(),
            ]
            .iter()
            .find_map(|name| self.member(symbol, name, 0))
            .filter(|c| self.symbol(*c).function.is_some());
            return match constructor {
                Some(constructor) => self.parameters(End::Symbol(constructor)),
                // Kotlin states its constructor in the header; others name fields.
                None => {
                    let record = self.files[file as usize];
                    let owned = |slot: &crate::flow::Slot| {
                        slot.owner.is_none()
                            && record.owner(slot.declaration).is_some_and(|local| {
                                let part = &record.symbols[local as usize];
                                self.global(file, local) == symbol
                                    || part.parent.map(|p| self.global(file, p)) == Some(symbol)
                            })
                    };
                    let fields = (0..)
                        .zip(&record.flow.slots)
                        .filter(|(_, slot)| owned(slot))
                        .map(|(ix, _)| ix)
                        .collect();
                    Some((file, fields))
                }
            };
        }
        let file = self.file_of(symbol);
        let function = declared.function?;
        let function = &self.files[file as usize].flow.functions[function as usize];
        Some((file, function.parameters.clone()))
    }

    /// Whether a call through a value leaves out the function's first parameter.
    pub fn passes_receiver(&self, file: u32, call: Ix, target: u32) -> bool {
        if self.family(file) != Family::Zig {
            return false;
        }
        let record = self.files[file as usize];
        let callee = &record.flow.calls[call as usize].callee;
        let through_value = match callee.root {
            Root::Slot(slot) => record.flow.slots[slot as usize].owner.is_some(),
            _ => false,
        };
        through_value && self.symbol(target).parent.is_some()
    }
}

fn props(file: &FileRecord) -> Vec<Ix> {
    (0..)
        .zip(&file.flow.slots)
        .filter(|(_, s)| s.kind == SlotKind::Parameter && s.owner.is_none())
        .map(|(ix, _)| ix)
        .collect()
}

/// Names every standard library uses. One project method with such a name is no
/// evidence that a call on an unknown value means it.
const COMMON: &[&str] = &[
    "add",
    "all",
    "any",
    "append",
    "apply",
    "as_ref",
    "as_str",
    "bind",
    "call",
    "catch",
    "clear",
    "clone",
    "close",
    "collect",
    "concat",
    "contains",
    "copy",
    "count",
    "create",
    "default",
    "delete",
    "done",
    "drop",
    "each",
    "emit",
    "end",
    "entries",
    "entry",
    "eq",
    "error",
    "exec",
    "execute",
    "exists",
    "extend",
    "fetch",
    "filter",
    "find",
    "finish",
    "first",
    "flush",
    "fmt",
    "format",
    "from",
    "get",
    "handle",
    "has",
    "hash",
    "includes",
    "index",
    "init",
    "insert",
    "into",
    "is_empty",
    "is_some",
    "items",
    "iter",
    "join",
    "keys",
    "kind",
    "last",
    "len",
    "length",
    "listen",
    "load",
    "lock",
    "log",
    "map",
    "match",
    "max",
    "min",
    "name",
    "new",
    "next",
    "now",
    "off",
    "on",
    "open",
    "parse",
    "path",
    "peek",
    "play",
    "pop",
    "post",
    "print",
    "push",
    "put",
    "read",
    "recv",
    "reduce",
    "register",
    "release",
    "remove",
    "render",
    "replace",
    "request",
    "reset",
    "resolve",
    "reverse",
    "run",
    "save",
    "seek",
    "send",
    "set",
    "size",
    "slice",
    "sort",
    "spawn",
    "split",
    "start",
    "state",
    "status",
    "stop",
    "submit",
    "swap",
    "take",
    "test",
    "text",
    "then",
    "to_string",
    "toString",
    "trim",
    "try_from",
    "unwrap",
    "update",
    "validate",
    "value",
    "values",
    "wait",
    "with",
    "write",
];
