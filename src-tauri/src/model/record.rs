//! One file, reduced to what the rest of the model needs from it.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::flow::{self, FileFlow, Ix, Name, Root, Slot, SlotKind};
use crate::syntax::{self, Coverage, DeclarationKind, Dialect, FileAnalysis, RelationKind};

/// What a part is. The interface gives each its own shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Directory,
    File,
    Module,
    Type,
    Contract,
    Function,
    Method,
    Data,
}

impl Kind {
    pub fn is_type(self) -> bool {
        matches!(self, Self::Type | Self::Contract)
    }

    pub fn is_callable(self) -> bool {
        matches!(self, Self::Function | Self::Method)
    }
}

/// A named part of a file that people recognise: not a parameter or local variable.
#[derive(Debug, Clone)]
pub struct Symbol {
    pub name: String,
    /// Readable identity inside the file, such as `Store.save` or `parse~2`.
    pub key: String,
    pub kind: Kind,
    pub role: DeclarationKind,
    pub parent: Option<u32>,
    /// `None` for a field that exists because a method assigns it.
    pub declaration: Option<Ix>,
    pub line: u32,
    pub end_line: u32,
    /// Changes when the text of this part changes, not when a nested part does.
    pub digest: u64,
    pub has_body: bool,
    /// The type a member written outside its type belongs to.
    pub qualifier: Option<String>,
    pub slot: Option<Ix>,
    pub function: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeUse {
    pub owner: Option<u32>,
    pub name: Name,
}

/// Why a file is shown without what is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Unread {
    /// There are very many files. It is read when somebody comes near.
    Later,
    /// It is very large, or not text.
    Never,
}

#[derive(Debug, Clone)]
pub struct FileRecord {
    pub path: String,
    pub dialect: Dialect,
    pub digest: String,
    pub lines: u32,
    /// Some of the file could not be read; what is shown is incomplete.
    pub partial: bool,
    pub unread: Option<Unread>,
    pub symbols: Vec<Symbol>,
    /// The nearest recognisable part around each declaration.
    pub enclosing: Vec<Option<u32>>,
    pub type_uses: Vec<TypeUse>,
    pub flow: FileFlow,
}

impl FileRecord {
    pub fn read(path: &str, source: &str, dialect: Dialect) -> Self {
        let (analysis, tree) = syntax::analyze_file(path, source, dialect);
        let mut flow = flow::read(source, &analysis, tree.as_ref());
        let lines = Lines::new(source);
        let (mut symbols, enclosing) = symbols(source, &analysis, &flow, &lines);
        assigned_fields(&mut symbols, &enclosing, &mut flow);
        let type_uses = type_uses(source, &analysis, &enclosing);
        Self {
            path: path.to_owned(),
            dialect,
            digest: analysis.identity.source_digest.clone(),
            lines: lines.count(),
            unread: None,
            partial: analysis.identity.coverage != Coverage::SupportedSubset || flow.truncated,
            symbols,
            enclosing,
            type_uses,
            flow,
        }
    }

    /// A file whose content is not known. `lines` only gives it a likely size.
    pub fn unread(path: &str, dialect: Dialect, why: Unread, bytes: u64, stamp: &str) -> Self {
        Self {
            path: path.to_owned(),
            dialect,
            digest: format!("unread {bytes} {stamp}"),
            lines: u32::try_from(bytes / 32).unwrap_or(u32::MAX).max(1),
            partial: false,
            unread: Some(why),
            symbols: Vec::new(),
            enclosing: Vec::new(),
            type_uses: Vec::new(),
            flow: FileFlow::default(),
        }
    }

    /// The part that a value or call belongs to; `None` means the file itself.
    pub fn owner(&self, declaration: Option<Ix>) -> Option<u32> {
        self.enclosing.get(declaration? as usize).copied().flatten()
    }
}

struct Lines(Vec<usize>, usize);

impl Lines {
    fn new(source: &str) -> Self {
        let starts = std::iter::once(0)
            .chain(source.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Self(starts, source.len())
    }

    fn at(&self, byte: usize) -> u32 {
        self.0.partition_point(|start| *start <= byte) as u32
    }

    fn count(&self) -> u32 {
        let open = self.0.last() == Some(&self.1);
        (self.0.len() - usize::from(open && self.0.len() > 1)) as u32
    }
}

fn kind_of(role: &DeclarationKind) -> Option<Kind> {
    use DeclarationKind as D;
    Some(match role {
        D::Function | D::Snippet => Kind::Function,
        D::Method => Kind::Method,
        D::Class | D::Struct | D::Enum | D::Implementation | D::TypeAlias | D::Component => {
            Kind::Type
        }
        D::Interface | D::Trait => Kind::Contract,
        D::Module => Kind::Module,
        D::Binding | D::Field | D::Variant => Kind::Data,
        D::Parameter => return None,
    })
}

fn symbols(
    source: &str,
    analysis: &FileAnalysis,
    flow: &FileFlow,
    lines: &Lines,
) -> (Vec<Symbol>, Vec<Option<u32>>) {
    let declarations = &analysis.declarations;
    let by_id: HashMap<&str, usize> = declarations
        .iter()
        .enumerate()
        .map(|(ix, d)| (d.id.as_str(), ix))
        .collect();
    let parents: Vec<Option<usize>> = declarations
        .iter()
        .map(|d| d.parent_id.as_deref().and_then(|id| by_id.get(id)).copied())
        .collect();
    let function_of: HashMap<Ix, u32> = (0..)
        .zip(&flow.functions)
        .map(|(at, f)| (f.declaration, at))
        .collect();
    let slot_of: HashMap<Ix, Ix> = (0..)
        .zip(&flow.slots)
        .filter_map(|(at, slot)| Some((slot.declaration?, at)))
        .collect();
    let imported: HashSet<&str> = flow
        .imports
        .iter()
        .flat_map(|i| {
            i.alias
                .as_deref()
                .into_iter()
                .chain(i.names.iter().map(|n| n.local.as_str()))
        })
        .collect();
    let callable = |ix: usize| {
        matches!(
            declarations[ix].kind,
            DeclarationKind::Function | DeclarationKind::Method | DeclarationKind::Snippet
        )
    };
    let inside_callable = |mut ix: usize| {
        while let Some(parent) = parents[ix] {
            if callable(parent) {
                return true;
            }
            ix = parent;
        }
        false
    };

    let mut symbols: Vec<Symbol> = Vec::new();
    // Set for declarations that are, or were merged into, a symbol.
    let mut own: Vec<Option<u32>> = vec![None; declarations.len()];
    for (ix, declaration) in declarations.iter().enumerate() {
        let Some(kind) = kind_of(&declaration.kind) else {
            continue;
        };
        let at = ix as Ix;
        let slot = slot_of.get(&at).copied();
        let written = declaration.syntax_kind.as_str();
        let skip = match kind {
            Kind::Data => {
                inside_callable(ix)
                    || slot.is_some_and(|s| flow.slots[s as usize].nested)
                    || written.contains("svelte_")
                    || parents[ix].is_none() && imported.contains(declaration.name.as_str())
            }
            Kind::Function | Kind::Method => written == "declaration" && inside_callable(ix),
            // `mod store;` is the file it names.
            Kind::Module if written == "mod_item" => source
                .get(declaration.range.start_byte..declaration.range.end_byte)
                .is_some_and(|text| text.ends_with(';')),
            _ => matches!(
                written,
                "using_directive"
                    | "package_declaration"
                    | "package_header"
                    | "file_scoped_namespace_declaration"
            ),
        };
        if skip {
            continue;
        }
        let function = function_of.get(&at).copied();
        let (container, name) = declaration
            .name
            .rsplit_once(['.', ':'])
            .filter(|(before, after)| kind.is_callable() && !before.is_empty() && !after.is_empty())
            .map_or((None, declaration.name.as_str()), |(before, after)| {
                (Some(before.trim_end_matches(':')), after)
            });
        let qualifier = function
            .and_then(|f| flow.functions[f as usize].qualifier.clone())
            .or_else(|| container.map(str::to_owned));
        own[ix] = Some(symbols.len() as u32);
        symbols.push(Symbol {
            name: name.to_owned(),
            key: String::new(),
            kind,
            role: declaration.kind,
            parent: None,
            declaration: Some(at),
            line: lines.at(declaration.range.start_byte),
            end_line: lines.at(declaration.range.end_byte.saturating_sub(1)),
            digest: 0,
            has_body: function.is_some() && has_body(written, source, declaration),
            qualifier,
            slot,
            function,
        });
    }

    // An implementation block is part of the type it implements when that is here.
    let local_types: HashMap<String, u32> = (0..)
        .zip(&symbols)
        .filter(|(_, s)| s.kind.is_type() && s.role != DeclarationKind::Implementation)
        .map(|(at, s)| (s.name.clone(), at))
        .collect();
    let bindings: HashMap<String, u32> = (0..)
        .zip(&symbols)
        .filter(|(_, s)| s.kind == Kind::Data)
        .map(|(at, s)| (s.name.clone(), at))
        .collect();
    let mut merged: HashMap<u32, u32> = HashMap::new();
    for at in 0..symbols.len() as u32 {
        let symbol = &symbols[at as usize];
        if symbol.role == DeclarationKind::Implementation {
            let name = bare_name(&symbol.name).to_owned();
            if let Some(&target) = local_types.get(&name) {
                merged.insert(at, target);
            } else {
                symbols[at as usize].name = name;
            }
        }
    }
    for ix in 0..declarations.len() {
        let Some(at) = own[ix] else { continue };
        let mut parent = parents[ix];
        while let Some(candidate) = parent.filter(|p| own[*p].is_none()) {
            parent = parents[candidate];
        }
        let written_parent = parent.and_then(|p| own[p]).filter(|p| *p != at);
        let qualified = symbols[at as usize].qualifier.as_deref().and_then(|name| {
            let name = name.rsplit(['.', ':']).next().unwrap_or(name);
            local_types.get(name).or_else(|| {
                bindings
                    .get(name)
                    .filter(|_| analysis.identity.dialect == Dialect::Lua)
            })
        });
        let parent = written_parent
            .or(qualified.copied())
            .filter(|p| *p != at)
            .map(|p| merged.get(&p).copied().unwrap_or(p));
        symbols[at as usize].parent = parent;
        if let Some(table) = qualified.filter(|_| written_parent.is_none()) {
            // `function Store.save()` makes a Lua table a type in all but name.
            if symbols[*table as usize].kind == Kind::Data {
                symbols[*table as usize].kind = Kind::Type;
            }
        }
    }
    for at in own.iter_mut().flatten() {
        *at = merged.get(at).copied().unwrap_or(*at);
    }

    // A prototype beside its definition says nothing more.
    let defined: HashSet<(Option<u32>, String)> = symbols
        .iter()
        .filter(|s| s.has_body)
        .map(|s| (s.parent, s.name.clone()))
        .collect();
    let mut dropped: HashSet<u32> = merged.keys().copied().collect();
    let c_family = matches!(analysis.identity.dialect, Dialect::C | Dialect::Cpp);
    for (at, symbol) in (0..).zip(&symbols) {
        if c_family
            && symbol.kind.is_callable()
            && !symbol.has_body
            && defined.contains(&(symbol.parent, symbol.name.clone()))
        {
            dropped.insert(at);
        }
    }
    let mut moved = vec![None; symbols.len()];
    let mut kept: Vec<Symbol> = Vec::with_capacity(symbols.len());
    for (at, symbol) in symbols.into_iter().enumerate() {
        if !dropped.contains(&(at as u32)) {
            moved[at] = Some(kept.len() as u32);
            kept.push(symbol);
        }
    }
    for symbol in &mut kept {
        symbol.parent = symbol.parent.and_then(|p| moved[p as usize]);
    }
    name_keys(&mut kept);
    digests(source, analysis, &mut kept);

    let mut enclosing: Vec<Option<u32>> = vec![None; declarations.len()];
    for (ix, around) in enclosing.iter_mut().enumerate() {
        let mut current = Some(ix);
        while let Some(at) = current {
            if let Some(symbol) = own[at].and_then(|s| moved[s as usize]) {
                *around = Some(symbol);
                break;
            }
            current = parents[at];
        }
    }
    (kept, enclosing)
}

/// `self.store = Store()` declares a field in languages without field declarations.
fn assigned_fields(symbols: &mut Vec<Symbol>, enclosing: &[Option<u32>], flow: &mut FileFlow) {
    let mut known: HashMap<(u32, Name), Option<Ix>> = symbols
        .iter()
        .filter_map(|s| Some(((s.parent?, Name::from(s.name.as_str())), None)))
        .collect();
    for write in &flow.writes {
        let (Root::This, [name]) = (&write.access.path.root, &write.access.path.rest[..]) else {
            continue;
        };
        let mut owner = write
            .access
            .owner
            .and_then(|declaration| enclosing[declaration as usize]);
        while let Some(at) = owner.filter(|at| !symbols[*at as usize].kind.is_type()) {
            owner = symbols[at as usize].parent;
        }
        let Some(owner) = owner else { continue };
        match known.get(&(owner, name.clone())) {
            Some(Some(slot)) => {
                let slot = &mut flow.slots[*slot as usize];
                slot.sources.extend(write.sources.iter().cloned());
            }
            Some(None) => {}
            None => {
                let slot = flow.slots.len() as Ix;
                flow.slots.push(Slot {
                    kind: SlotKind::Local,
                    name: name.to_string(),
                    owner: write.access.owner,
                    declaration: None,
                    position: None,
                    type_name: None,
                    sources: write.sources.clone(),
                    line: write.access.line,
                    nested: false,
                    text: write.text.clone(),
                });
                let mut hasher = DefaultHasher::new();
                hash_words(&write.text, &mut hasher);
                known.insert((owner, name.clone()), Some(slot));
                symbols.push(Symbol {
                    name: name.to_string(),
                    key: format!("{}.{name}", symbols[owner as usize].key),
                    kind: Kind::Data,
                    role: DeclarationKind::Field,
                    parent: Some(owner),
                    declaration: None,
                    line: write.access.line,
                    end_line: write.access.line,
                    digest: hasher.finish(),
                    has_body: false,
                    qualifier: None,
                    slot: Some(slot),
                    function: None,
                });
            }
        }
    }
}

/// `Store` in `Store<T>` or `crate::Store`.
fn bare_name(written: &str) -> &str {
    let base = written.split('<').next().unwrap_or(written);
    base.rsplit("::")
        .next()
        .unwrap_or(base)
        .trim_matches(['&', ' '])
}

fn has_body(written: &str, source: &str, declaration: &syntax::Declaration) -> bool {
    // Prototypes, trait requirements and overload signatures end without a block.
    if written.ends_with("_signature") || matches!(written, "declaration" | "field_declaration") {
        return false;
    }
    source
        .get(declaration.range.start_byte..declaration.range.end_byte)
        .is_some_and(|text| !text.trim_end().ends_with(';') || text.contains("=>"))
}

fn name_keys(symbols: &mut [Symbol]) {
    fn key(at: usize, symbols: &mut [Symbol], used: &mut HashSet<String>, depth: usize) -> String {
        if !symbols[at].key.is_empty() || depth > 64 {
            return symbols[at].key.clone();
        }
        let prefix = symbols[at]
            .parent
            .map(|parent| key(parent as usize, symbols, used, depth + 1))
            .or_else(|| symbols[at].qualifier.clone());
        let base = match prefix {
            Some(prefix) => format!("{prefix}.{}", symbols[at].name),
            None => symbols[at].name.clone(),
        };
        let mut unique = base.clone();
        let mut copy = 2;
        while !used.insert(unique.clone()) {
            unique = format!("{base}~{copy}");
            copy += 1;
        }
        symbols[at].key.clone_from(&unique);
        unique
    }
    let mut used = HashSet::new();
    for at in 0..symbols.len() {
        key(at, symbols, &mut used, 0);
    }
}

fn digests(source: &str, analysis: &FileAnalysis, symbols: &mut [Symbol]) {
    let range = |symbol: &Symbol| {
        symbol.declaration.map_or((0, 0), |ix| {
            let range = &analysis.declarations[ix as usize].range;
            (range.start_byte, range.end_byte)
        })
    };
    let ranges: Vec<_> = symbols.iter().map(range).collect();
    let mut nested: Vec<Vec<(usize, usize)>> = vec![Vec::new(); symbols.len()];
    for (at, symbol) in symbols.iter().enumerate() {
        if let Some(parent) = symbol.parent {
            nested[parent as usize].push(ranges[at]);
        }
    }
    for (at, symbol) in symbols.iter_mut().enumerate() {
        let (mut from, end) = ranges[at];
        let mut hasher = DefaultHasher::new();
        nested[at].sort_unstable();
        for (start, stop) in &nested[at] {
            // Members merged from elsewhere lie outside this range.
            if *start >= from && *stop <= end {
                hash_words(&source[from..*start], &mut hasher);
                from = *stop;
            }
        }
        hash_words(&source[from..end], &mut hasher);
        symbol.digest = hasher.finish();
    }
}

/// Reformatting is not a change of meaning worth pointing at.
fn hash_words(text: &str, hasher: &mut DefaultHasher) {
    for word in text.split_whitespace() {
        word.hash(hasher);
    }
}

fn type_uses(source: &str, analysis: &FileAnalysis, enclosing: &[Option<u32>]) -> Vec<TypeUse> {
    let by_id: HashMap<&str, usize> = analysis
        .declarations
        .iter()
        .enumerate()
        .map(|(ix, d)| (d.id.as_str(), ix))
        .collect();
    let mut names: HashSet<Name> = HashSet::new();
    let mut seen = HashSet::new();
    let mut uses = Vec::new();
    for fact in &analysis.relations {
        if fact.kind != RelationKind::WrittenType {
            continue;
        }
        let owner = fact
            .owner_id
            .as_deref()
            .and_then(|id| by_id.get(id))
            .and_then(|ix| enclosing[*ix]);
        let Some(written) = source.get(fact.target_range.start_byte..fact.target_range.end_byte)
        else {
            continue;
        };
        for name in written.split(|c: char| !c.is_alphanumeric() && c != '_') {
            if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
                continue;
            }
            let name = names.get(name).cloned().unwrap_or_else(|| {
                let name = Name::from(name);
                names.insert(name.clone());
                name
            });
            let found = TypeUse { owner, name };
            if seen.insert(found.clone()) {
                uses.push(found);
            }
        }
    }
    uses.shrink_to_fit();
    uses
}
