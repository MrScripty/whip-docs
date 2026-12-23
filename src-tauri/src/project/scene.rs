//! Turns a linked model into numbered nodes and edges, and finds what changed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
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
        let mut nodes = BTreeMap::new();
        let root = numbers.of("");
        nodes.insert(root, folder(root, "", None, name));
        let mut ends: HashMap<End, u32> = HashMap::new();
        for (ix, file) in (0..).zip(&model.files) {
            let parent = folders(&file.path, numbers, &mut nodes);
            let id = numbers.of(&file.path);
            ends.insert(End::File(ix), id);
            nodes.insert(id, file_node(id, parent, file, changes));
            let ids: Vec<u32> = file
                .symbols
                .iter()
                .map(|s| numbers.of(&format!("{}#{}", file.path, s.key)))
                .collect();
            for (local, symbol) in (0..).zip(&file.symbols) {
                let own = ids[local as usize];
                let key = format!("{}#{}", file.path, symbol.key);
                ends.insert(End::Symbol(model.at(ix, local)), own);
                let role = serde_json::to_value(&symbol.role).ok();
                nodes.insert(
                    own,
                    Node {
                        id: own,
                        parent: Some(symbol.parent.map_or(id, |p| ids[p as usize])),
                        kind: symbol.kind,
                        role: role.and_then(|r| r.as_str().map(str::to_owned)),
                        name: symbol.name.clone(),
                        line: symbol.line,
                        end_line: symbol.end_line,
                        lines: symbol.end_line.saturating_sub(symbol.line) + 1,
                        language: None,
                        partial: false,
                        unread: None,
                        change: changes.now.get(&key).copied(),
                        key,
                    },
                );
            }
        }
        let edges = model
            .edges
            .iter()
            .filter_map(|((from, to, kind), weight)| {
                let ends = (*ends.get(from)?, *ends.get(to)?, *kind);
                Some((ends, (weight.count, weight.exact)))
            })
            .collect();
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
        let patch = Patch {
            nodes: next
                .nodes
                .iter()
                .filter(|(id, node)| self.nodes.get(id) != Some(node))
                .map(|(_, node)| node.clone())
                .collect(),
            gone: self
                .nodes
                .keys()
                .filter(|id| !next.nodes.contains_key(id))
                .copied()
                .collect(),
            edges: next
                .edges
                .iter()
                .filter(|(id, weight)| self.edges.get(id) != Some(weight))
                .map(edge)
                .collect(),
            cut: self
                .edges
                .keys()
                .filter(|id| !next.edges.contains_key(id))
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

/// Makes the folders above a file and returns the nearest one.
fn folders(path: &str, numbers: &mut Numbers, nodes: &mut BTreeMap<u32, Node>) -> u32 {
    let mut parent = numbers.of("");
    for (at, _) in path.match_indices('/') {
        let key = &path[..at];
        let id = numbers.of(key);
        let name = key.rsplit('/').next().unwrap_or(key);
        nodes
            .entry(id)
            .or_insert_with(|| folder(id, key, Some(parent), name));
        parent = id;
    }
    parent
}

fn file_node(id: u32, parent: u32, file: &Arc<FileRecord>, changes: &Changes) -> Node {
    let language = serde_json::to_value(file.dialect).ok();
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
        language: language.and_then(|l| l.as_str().map(str::to_owned)),
        partial: file.partial,
        unread: file.unread,
        change: changes.now.get(&file.path).copied(),
    }
}
