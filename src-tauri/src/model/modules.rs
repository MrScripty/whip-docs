//! Finds the file, package or folder that an import names, by each language's rules.

use foldhash::{HashMap, HashMapExt, HashSet};
use std::sync::Arc;

use super::record::FileRecord;
use crate::syntax::Dialect;

/// Languages whose files can refer to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Rust,
    Script,
    Python,
    Lua,
    Kotlin,
    Zig,
    CSharp,
    C,
    Odin,
}

pub fn family(dialect: Dialect) -> Family {
    match dialect {
        Dialect::Rust => Family::Rust,
        Dialect::TypeScript
        | Dialect::Tsx
        | Dialect::JavaScript
        | Dialect::Jsx
        | Dialect::Svelte5 => Family::Script,
        Dialect::Python => Family::Python,
        Dialect::Lua => Family::Lua,
        Dialect::Kotlin => Family::Kotlin,
        Dialect::Zig => Family::Zig,
        Dialect::CSharp => Family::CSharp,
        Dialect::C | Dialect::Cpp => Family::C,
        Dialect::Odin => Family::Odin,
    }
}

/// What the project's own manifests say about names that are not paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifests {
    /// Package name to folder, for every `package.json` and `Cargo.toml`.
    pub npm: Vec<(String, String)>,
    pub cargo: Vec<(String, String)>,
    /// `tsconfig` path prefixes to folders.
    pub aliases: Vec<(String, String)>,
}

/// Where a written module leads.
#[derive(Debug, Clone, PartialEq)]
pub enum Module {
    File(u32),
    /// All files of a package or namespace.
    Files(Arc<[u32]>),
    /// A Python folder without `__init__`.
    Folder(Arc<str>),
    /// Outside the project.
    External,
    /// Meant to be inside the project, but not found.
    Missing,
}

const SCRIPT_ENDINGS: &[&str] = &[
    "",
    ".ts",
    ".tsx",
    ".js",
    ".jsx",
    ".mjs",
    ".svelte",
    ".svelte.ts",
    ".svelte.js",
    ".d.ts",
    "/index.ts",
    "/index.tsx",
    "/index.js",
    "/index.jsx",
    "/index.svelte",
];

pub struct Modules<'a> {
    manifests: &'a Manifests,
    files: HashMap<&'a str, u32>,
    /// Final path segment to files, for absolute imports.
    by_name: HashMap<&'a str, Vec<(u32, &'a str)>>,
    packages: HashMap<(Family, String), Arc<[u32]>>,
    folders: HashMap<String, Arc<[u32]>>,
    /// Rust module path of every file, and back.
    rust: HashMap<String, u32>,
    rust_of: HashMap<u32, String>,
}

impl<'a> Modules<'a> {
    pub fn new(files: &[&'a FileRecord], manifests: &'a Manifests) -> Self {
        let mut by_name: HashMap<&str, Vec<(u32, &str)>> = HashMap::new();
        let mut packages: HashMap<(Family, String), Vec<u32>> = HashMap::new();
        let mut folders: HashMap<String, Vec<u32>> = HashMap::new();
        let mut rust: HashMap<String, u32> = HashMap::new();
        let mut rust_of: HashMap<u32, String> = HashMap::new();
        // Where crates begin that have no manifest here, as when only `src` was opened.
        let starts: HashSet<&str> = files
            .iter()
            .filter(|file| family(file.dialect) == Family::Rust)
            .filter(|file| matches!(name_of(&file.path), "lib.rs" | "main.rs"))
            .map(|file| folder_of(&file.path))
            .collect();
        for (ix, file) in (0..).zip(files) {
            let path = file.path.as_str();
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            by_name.entry(name).or_default().push((ix, path));
            let family = family(file.dialect);
            match family {
                Family::Odin => folders.entry(folder.to_owned()).or_default().push(ix),
                Family::Kotlin | Family::CSharp => {
                    let mut names: Vec<String> = file.flow.package.iter().cloned().collect();
                    names.extend(
                        file.symbols
                            .iter()
                            .filter(|s| s.kind == super::Kind::Module)
                            .map(|s| s.name.clone()),
                    );
                    if names.is_empty() {
                        names.push(String::new());
                    }
                    for name in names {
                        packages.entry((family, name)).or_default().push(ix);
                    }
                }
                Family::Rust => {
                    let module = rust_module(path, manifests, &starts);
                    rust.insert(module.clone(), ix);
                    rust_of.insert(ix, module);
                }
                _ => {}
            }
        }
        // Without a library beside it, a binary is the crate itself.
        let binaries: Vec<(String, u32)> = rust
            .iter()
            .filter_map(|(path, ix)| Some((path.strip_suffix("/main")?.to_owned(), *ix)))
            .collect();
        for (path, ix) in binaries {
            if !rust.contains_key(&path) {
                rust.insert(path.clone(), ix);
                rust_of.insert(ix, path);
            }
        }
        Self {
            manifests,
            files: (0..)
                .zip(files)
                .map(|(ix, f)| (f.path.as_str(), ix))
                .collect(),
            by_name,
            packages: shared(packages),
            folders: shared(folders),
            rust,
            rust_of,
        }
    }

    /// Other files whose names are visible without an import.
    pub fn peers(&self, file: &FileRecord) -> Option<Arc<[u32]>> {
        let family = family(file.dialect);
        match family {
            Family::Odin => self.folders.get(folder_of(&file.path)).cloned(),
            Family::Kotlin | Family::CSharp => {
                let package = file.flow.package.clone().unwrap_or_default();
                self.packages.get(&(family, package)).cloned()
            }
            _ => None,
        }
    }

    /// The module, and the part of the written path that names something inside it.
    pub fn find(
        &self,
        ix: u32,
        file: &FileRecord,
        written: &str,
        nesting: u16,
    ) -> (Module, Vec<String>) {
        let family = family(file.dialect);
        if family == Family::Rust {
            return self.rust(ix, written, nesting);
        }
        let module = self.whole(file, written);
        // `import app.Store.Item`: the package is `app`, the rest is inside it.
        if module == Module::External && matches!(family, Family::Kotlin | Family::CSharp) {
            if let Some((outer, inner)) = written.rsplit_once('.') {
                let module = self.whole(file, outer);
                if module != Module::External {
                    return (module, vec![inner.to_owned()]);
                }
            }
        }
        (module, Vec::new())
    }

    fn whole(&self, file: &FileRecord, written: &str) -> Module {
        match family(file.dialect) {
            Family::Script => self.script(&file.path, written),
            Family::Python => self.python(&file.path, written),
            Family::Rust => Module::External,
            Family::Lua => {
                let path = written.replace('.', "/");
                self.unique_ending(&[format!("{path}.lua"), format!("{path}/init.lua")])
                    .map_or(Module::External, Module::File)
            }
            family @ (Family::Kotlin | Family::CSharp) => self
                .packages
                .get(&(family, written.to_owned()))
                .cloned()
                .map_or(Module::External, Module::Files),
            Family::Zig if written.ends_with(".zig") => join(folder_of(&file.path), written)
                .and_then(|path| self.file(&path))
                .map_or(Module::Missing, Module::File),
            Family::Zig => self
                .unique_ending(&[format!("{written}.zig"), format!("{written}/root.zig")])
                .map_or(Module::External, Module::File),
            Family::Odin => {
                let path = match written.split_once(':') {
                    Some((_, path)) => Some(path.to_owned()),
                    None => join(folder_of(&file.path), written),
                };
                path.and_then(|path| self.folders.get(&path).cloned())
                    .map_or(Module::External, Module::Files)
            }
            Family::C => join(folder_of(&file.path), written)
                .and_then(|path| self.file(&path))
                .or_else(|| self.unique_ending(&[written.to_owned()]))
                .map_or(Module::External, Module::File),
        }
    }

    /// A Rust child module or a Python submodule named inside another module.
    pub fn child(&self, parent: &Module, files: &[&FileRecord], name: &str) -> Option<Module> {
        match parent {
            Module::File(ix) => match family(files[*ix as usize].dialect) {
                Family::Rust => {
                    let path = format!("{}::{name}", self.rust_of.get(ix)?);
                    self.rust.get(&path).copied().map(Module::File)
                }
                Family::Python => {
                    let path = &files[*ix as usize].path;
                    path.ends_with("__init__.py")
                        .then(|| self.python_at(&joined(folder_of(path), name)))
                        .flatten()
                }
                _ => None,
            },
            Module::Folder(folder) => self.python_at(&joined(folder, name)),
            _ => None,
        }
    }

    fn file(&self, path: &str) -> Option<u32> {
        self.files.get(path).copied()
    }

    /// The only file whose path ends this way; the shortest when several do.
    fn unique_ending(&self, endings: &[String]) -> Option<u32> {
        endings.iter().find_map(|ending| {
            let ending = ending.trim_start_matches("./").trim_start_matches("../");
            let name = ending.rsplit('/').next()?;
            self.by_name
                .get(name)?
                .iter()
                .filter(|(_, path)| {
                    path.strip_suffix(ending)
                        .is_some_and(|before| before.is_empty() || before.ends_with('/'))
                })
                .min_by_key(|(_, path)| path.len())
                .map(|(ix, _)| *ix)
        })
    }

    fn script(&self, from: &str, written: &str) -> Module {
        let written = written.split(['?', '#']).next().unwrap_or(written);
        if written.starts_with('.') {
            return join(folder_of(from), written)
                .and_then(|path| self.script_file(&path))
                .map_or(Module::Missing, Module::File);
        }
        for (prefix, folder) in &self.manifests.aliases {
            if let Some(rest) = written.strip_prefix(prefix.as_str()) {
                if let Some(ix) = self.script_file(&joined(folder, rest.trim_start_matches('/'))) {
                    return Module::File(ix);
                }
            }
        }
        for (name, folder) in &self.manifests.npm {
            let Some(rest) = written.strip_prefix(name.as_str()) else {
                continue;
            };
            if !rest.is_empty() && !rest.starts_with('/') {
                continue;
            }
            let rest = rest.trim_start_matches('/');
            let found = [joined(folder, rest), joined(&joined(folder, "src"), rest)]
                .iter()
                .find_map(|path| self.script_file(path.trim_end_matches('/')));
            if let Some(ix) = found {
                return Module::File(ix);
            }
        }
        // Conventional roots, used by SvelteKit and most bundler templates.
        for (prefix, root) in [("$lib/", "src/lib/"), ("@/", "src/"), ("~/", "src/")] {
            if let Some(rest) = written.strip_prefix(prefix) {
                let endings: Vec<String> = stems(rest)
                    .flat_map(|stem| {
                        SCRIPT_ENDINGS
                            .iter()
                            .map(move |ending| format!("{root}{stem}{ending}"))
                    })
                    .collect();
                return self
                    .unique_ending(&endings)
                    .map_or(Module::Missing, Module::File);
            }
        }
        Module::External
    }

    fn script_file(&self, path: &str) -> Option<u32> {
        stems(path).find_map(|base| {
            SCRIPT_ENDINGS
                .iter()
                .find_map(|ending| self.file(&format!("{base}{ending}")))
        })
    }

    fn python(&self, from: &str, written: &str) -> Module {
        let dots = written.len() - written.trim_start_matches('.').len();
        let rest = written[dots..].replace('.', "/");
        if dots > 0 {
            let mut folder = folder_of(from);
            for _ in 1..dots {
                folder = folder_of(folder);
            }
            let path = joined(folder, &rest);
            return self
                .python_at(path.trim_end_matches('/'))
                .unwrap_or_else(|| Module::Folder(folder.into()));
        }
        self.python_at(&rest)
            .or_else(|| {
                self.unique_ending(&[format!("{rest}.py"), format!("{rest}/__init__.py")])
                    .map(Module::File)
            })
            .unwrap_or(Module::External)
    }

    fn python_at(&self, path: &str) -> Option<Module> {
        [".py", "/__init__.py", ".pyi"]
            .iter()
            .find_map(|ending| self.file(&format!("{path}{ending}")))
            .map(Module::File)
    }

    fn rust(&self, from: u32, written: &str, nesting: u16) -> (Module, Vec<String>) {
        let own = self.rust_of.get(&from).cloned().unwrap_or_default();
        let mut parts = written.split("::").filter(|p| !p.is_empty()).peekable();
        let mut nesting = nesting;
        let mut path = match parts.peek().copied() {
            Some("crate") => {
                parts.next();
                let root = own.split("::").next().unwrap_or_default();
                // A binary's modules are named like the library's.
                root.strip_suffix("/main").unwrap_or(root).to_owned()
            }
            Some("self") => {
                parts.next();
                own
            }
            Some("super") => {
                let mut path = own;
                while parts.peek() == Some(&"super") {
                    parts.next();
                    if nesting > 0 {
                        nesting -= 1;
                    } else {
                        path = path
                            .rsplit_once("::")
                            .map_or(String::new(), |(up, _)| up.to_owned());
                    }
                }
                path
            }
            Some(first) => {
                let named = first.replace('-', "_");
                if self.rust.contains_key(&format!("{own}::{first}")) {
                    own
                } else if self.manifests.cargo.iter().any(|(name, _)| *name == named) {
                    parts.next();
                    named
                } else {
                    return (Module::External, Vec::new());
                }
            }
            // `use foo;` names a crate.
            None => return (Module::External, Vec::new()),
        };
        // Walk as far as files go; the rest is inside the last one.
        let mut found = self.rust.get(&path).copied();
        while let Some(part) = parts.peek() {
            path = format!("{path}::{part}");
            let Some(ix) = self.rust.get(&path) else {
                break;
            };
            found = Some(*ix);
            parts.next();
        }
        let rest = parts.map(str::to_owned).collect();
        (found.map_or(Module::Missing, Module::File), rest)
    }
}

/// `./store.js` is how TypeScript spells `./store.ts`.
fn stems(path: &str) -> impl Iterator<Item = &str> {
    let stem = [".js", ".jsx", ".mjs"]
        .iter()
        .find_map(|ending| path.strip_suffix(ending));
    [Some(path), stem].into_iter().flatten()
}

/// `crate_name::folder::file` for a Rust source path.
fn rust_module(path: &str, manifests: &Manifests, starts: &HashSet<&str>) -> String {
    let known = manifests
        .cargo
        .iter()
        .filter(|(_, folder)| {
            folder.is_empty()
                || path
                    .strip_prefix(folder.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|(_, folder)| folder.len());
    let (target, rest) = if let Some((name, folder)) = known {
        let inside = path[folder.len()..].trim_start_matches('/');
        match inside.strip_prefix("src/") {
            Some(rest) => (name.to_owned(), rest),
            // Tests, examples and benches are crates of their own.
            None => (format!("{name}/{inside}"), "lib.rs"),
        }
    } else {
        let start = std::iter::successors(Some(folder_of(path)), |folder| {
            (!folder.is_empty()).then(|| folder_of(folder))
        })
        .find(|folder| starts.contains(folder))
        .unwrap_or_default();
        let rest = path[start.len()..].trim_start_matches('/');
        (joined(start, "crate"), rest)
    };
    let stem = rest.strip_suffix(".rs").unwrap_or(rest);
    let stem = stem.strip_suffix("/mod").unwrap_or(stem);
    if matches!(stem, "lib" | "mod") {
        return target;
    }
    if stem == "main" {
        // A library beside a binary keeps the plain name.
        return format!("{target}/main");
    }
    format!("{target}::{}", stem.replace('/', "::"))
}

fn shared<K: std::hash::Hash + Eq>(map: HashMap<K, Vec<u32>>) -> HashMap<K, Arc<[u32]>> {
    map.into_iter().map(|(key, v)| (key, v.into())).collect()
}

fn name_of(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

pub fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn joined(folder: &str, rest: &str) -> String {
    match (folder.is_empty(), rest.is_empty()) {
        (true, _) => rest.to_owned(),
        (_, true) => folder.to_owned(),
        _ => format!("{folder}/{rest}"),
    }
}

/// Resolves `.` and `..`; `None` when the path leaves the project.
fn join(folder: &str, written: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in written.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
