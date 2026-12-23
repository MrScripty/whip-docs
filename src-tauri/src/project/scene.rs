//! Turns a linked model into numbered nodes and edges, and finds what changed.

use foldhash::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::model::{EdgeKind, End, FileRecord, Kind, Model};
use crate::wire::{Change, Edge, EdgeId, Node, Patch, Reach, Scene};

/// Gives each key one number for the life of a project, so that the same part keeps
/// its place through edits and through time.
#[derive(Debug, Default)]
pub struct Numbers(HashMap<String, u32>);

impl Numbers {
    pub fn of(&mut self, key: &str) -> u32 {
        if let Some(id) = self.0.get(key) {
            return *id;
        }
        let id = self.0.len() as u32;
        self.0.insert(key.to_owned(), id);
        id
    }
}

/// Changes of every part compared with an earlier version of the files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub now: HashMap<String, Change>,
    pub removed: Vec<String>,
}

type Version = Option<Arc<FileRecord>>;

/// Compares files by the parts they contain. `None` stands for a missing file.
pub fn compare<'a>(pairs: impl IntoIterator<Item = (&'a str, Version, Version)>) -> Changes {
    let mut changes = Changes::default();
    for (path, before, after) in pairs {
        match (before, after) {
            (None, Some(after)) => {
                changes.now.insert(path.to_owned(), Change::Added);
                for symbol in &after.symbols {
                    changes
                        .now
                        .insert(format!("{path}#{}", symbol.key), Change::Added);
                }
            }
            (Some(_), None) => changes.removed.push(path.to_owned()),
            (Some(before), Some(after)) if before.digest != after.digest => {
                changes.now.insert(path.to_owned(), Change::Modified);
                // Without its parts nothing more can be said.
                if before.unread.is_some() || after.unread.is_some() {
                    continue;
                }
                let old: HashMap<&str, u64> = before
                    .symbols
                    .iter()
                    .map(|s| (s.key.as_str(), s.digest))
                    .collect();
                let mut kept = BTreeSet::new();
                for symbol in &after.symbols {
                    kept.insert(symbol.key.as_str());
                    let change = match old.get(symbol.key.as_str()) {
                        None => Change::Added,
                        Some(digest) if *digest != symbol.digest => Change::Modified,
                        Some(_) => continue,
                    };
                    changes.now.insert(format!("{path}#{}", symbol.key), change);
                }
                let gone = before
                    .symbols
                    .iter()
                    .filter(|s| !kept.contains(s.key.as_str()));
                changes
                    .removed
                    .extend(gone.map(|s| format!("{path}#{}", s.key)));
            }
            _ => {}
        }
    }
    changes.removed.sort();
    changes
}

pub type Edges = BTreeMap<(u32, u32, EdgeKind), (u32, bool)>;

#[derive(Debug, Clone, Default)]
pub struct Drawn {
    pub nodes: BTreeMap<u32, Node>,
    pub edges: Edges,
    pub removed: Vec<String>,
    pub reach: Reach,
}

impl Drawn {
    pub fn new(name: &str, model: &Model, changes: &Changes, numbers: &mut Numbers) -> Self {
        let root = numbers.of("");
        let mut folders = Folders {
            nodes: vec![folder(root, "", None, name)],
            open: vec![(0, root)],
            path: String::new(),
        };
        let mut nodes = Vec::new();
        let mut files = Vec::with_capacity(model.files.len());
        // In the order in which the model numbers them.
        let mut symbols = Vec::new();
        for file in &model.files {
            let parent = folders.around(&file.path, numbers);
            let id = numbers.of(&file.path);
            files.push(id);
            nodes.push(file_node(id, parent, file, changes));
            let first = symbols.len();
            let keys: Vec<String> = file
                .symbols
                .iter()
                .map(|symbol| format!("{}#{}", file.path, symbol.key))
                .collect();
            symbols.extend(keys.iter().map(|key| numbers.of(key)));
            for ((symbol, key), at) in file.symbols.iter().zip(keys).zip(first..) {
                nodes.push(Node {
                    id: symbols[at],
                    parent: Some(symbol.parent.map_or(id, |p| symbols[first + p as usize])),
                    kind: symbol.kind,
                    role: Some(symbol.role),
                    name: symbol.name.clone(),
                    line: symbol.line,
                    end_line: symbol.end_line,
                    lines: symbol.end_line.saturating_sub(symbol.line) + 1,
                    language: None,
                    partial: false,
                    unread: None,
                    change: changes.now.get(&key).copied(),
                    key,
                });
            }
        }
        nodes.append(&mut folders.nodes);
        let id = |end: &End| match end {
            End::File(ix) => files[*ix as usize],
            End::Symbol(at) => symbols[*at as usize],
        };
        let edges = model
            .edges
            .iter()
            .map(|((from, to, kind), weight)| {
                ((id(from), id(to), *kind), (weight.count, weight.exact))
            })
            .collect();
        let nodes = nodes.into_iter().map(|node| (node.id, node)).collect();
        Self {
            nodes,
            edges,
            removed: changes.removed.clone(),
            reach: Reach {
                exact: model.reach.exact,
                inferred: model.reach.inferred,
                outside: model.reach.outside,
                unknown: model.reach.unknown,
            },
        }
    }

    pub fn scene(&self, name: &str, root: &str, commit: Option<String>, truncated: bool) -> Scene {
        Scene {
            name: name.to_owned(),
            root: root.to_owned(),
            commit,
            nodes: self.nodes.values().cloned().collect(),
            edges: self.edges.iter().map(edge).collect(),
            removed: self.removed.clone(),
            reach: self.reach,
            truncated,
        }
    }

    /// What turns `self` into `next`. `None` when nothing visible differs.
    pub fn patch(&self, next: &Self, touched: Vec<u32>) -> Option<Patch> {
        let (nodes, gone) = differences(&self.nodes, &next.nodes);
        let (edges, cut) = differences(&self.edges, &next.edges);
        let patch = Patch {
            nodes: nodes.into_iter().map(|(_, node)| node.clone()).collect(),
            gone: gone.into_iter().copied().collect(),
            edges: edges.into_iter().map(edge).collect(),
            cut: cut
                .into_iter()
                .map(|(from, to, kind)| EdgeId {
                    from: *from,
                    to: *to,
                    kind: *kind,
                })
                .collect(),
            touched,
        };
        (patch != Patch::default()).then_some(patch)
    }
}

/// What is new or different in `after`, and what only `before` has. Walks both side by
/// side, because nearly everything is the same.
#[allow(clippy::type_complexity)]
fn differences<'a, K: Ord, V: PartialEq>(
    before: &'a BTreeMap<K, V>,
    after: &'a BTreeMap<K, V>,
) -> (Vec<(&'a K, &'a V)>, Vec<&'a K>) {
    let (mut changed, mut gone) = (Vec::new(), Vec::new());
    let mut old = before.iter().peekable();
    for (key, value) in after {
        while let Some((left, _)) = old.next_if(|(old, _)| *old < key) {
            gone.push(left);
        }
        let same = old.next_if(|(old, _)| *old == key);
        if same.map(|(_, old)| old) != Some(value) {
            changed.push((key, value));
        }
    }
    gone.extend(old.map(|(left, _)| left));
    (changed, gone)
}

fn edge(((from, to, kind), (count, exact)): (&(u32, u32, EdgeKind), &(u32, bool))) -> Edge {
    Edge {
        from: *from,
        to: *to,
        kind: *kind,
        count: *count,
        exact: *exact,
    }
}

fn folder(id: u32, key: &str, parent: Option<u32>, name: &str) -> Node {
    Node {
        id,
        key: key.to_owned(),
        parent,
        kind: Kind::Directory,
        role: None,
        name: name.to_owned(),
        line: 0,
        end_line: 0,
        lines: 0,
        language: None,
        partial: false,
        unread: None,
        change: None,
    }
}

/// Makes the folders around files. Files that come in order mostly share the folder of
/// the one before.
struct Folders {
    nodes: Vec<Node>,
    path: String,
    /// The folders `path` lies in: where the path of each ends, and its number.
    open: Vec<(usize, u32)>,
}

impl Folders {
    fn around(&mut self, path: &str, numbers: &mut Numbers) -> u32 {
        let shared = self
            .open
            .iter()
            .take_while(|(end, _)| {
                *end == 0
                    || path.as_bytes().get(*end) == Some(&b'/')
                        && path.get(..*end) == self.path.get(..*end)
            })
            .count();
        self.open.truncate(shared);
        let (known, mut parent) = *self.open.last().expect("the project's own folder");
        for (end, _) in path.match_indices('/').filter(|(end, _)| *end > known) {
            let key = &path[..end];
            let id = numbers.of(key);
            let name = key.rsplit('/').next().unwrap_or(key);
            self.nodes.push(folder(id, key, Some(parent), name));
            self.open.push((end, id));
            parent = id;
        }
        path.clone_into(&mut self.path);
        parent
    }
}

fn file_node(id: u32, parent: u32, file: &Arc<FileRecord>, changes: &Changes) -> Node {
    Node {
        id,
        key: file.path.clone(),
        parent: Some(parent),
        kind: Kind::File,
        role: None,
        name: file
            .path
            .rsplit('/')
            .next()
            .unwrap_or(&file.path)
            .to_owned(),
        line: 1,
        end_line: file.lines,
        lines: file.lines,
        language: Some(file.dialect),
        partial: file.partial,
        unread: file.unread,
        change: changes.now.get(&file.path).copied(),
    }
}
