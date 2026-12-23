//! The project as connected parts: what contains what, and what uses what.

mod link;
mod modules;
mod record;
mod trace;

#[cfg(test)]
mod tests;

use foldhash::HashMap;
use std::sync::Arc;

use serde::Serialize;

use crate::flow::deep_thread;

pub use modules::Manifests;
pub use record::{FileRecord, Kind, Symbol, Unread};
pub use trace::{Inside, Place, Step, StepKind, Trace, Way};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Call,
    Read,
    Write,
    Type,
    Inherit,
    Import,
}

/// A whole file or one part of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum End {
    File(u32),
    Symbol(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    pub end: End,
    /// Scope, imports or a declared type lead here; otherwise it is the only candidate.
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Link(Link),
    /// The language or a dependency provides it.
    Outside,
    Unknown,
}

impl Resolution {
    fn exact(end: End) -> Self {
        Self::Link(Link { end, exact: true })
    }
}

/// Before merging: one written reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    pub from: End,
    pub to: End,
    pub kind: EdgeKind,
    pub exact: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Weight {
    pub count: u32,
    pub exact: bool,
}

/// How much of what is written could be followed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reach {
    pub exact: u32,
    pub inferred: u32,
    pub outside: u32,
    pub unknown: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub files: Vec<Arc<FileRecord>>,
    offsets: Vec<u32>,
    calls: Vec<Vec<Resolution>>,
    /// Calls that reach each end, as file and call.
    callers: HashMap<End, Vec<(u32, u32)>>,
    pub edges: HashMap<(End, End, EdgeKind), Weight>,
    pub reach: Reach,
    manifests: Manifests,
    types: Arc<link::Types>,
}

impl Model {
    /// Links every file. They must come sorted by path.
    pub fn build(files: Vec<Arc<FileRecord>>, manifests: Manifests) -> Self {
        let mut offsets = Vec::with_capacity(files.len());
        let mut total = 0;
        for file in &files {
            offsets.push(total);
            total += file.symbols.len() as u32;
        }
        let records: Vec<&FileRecord> = files.iter().map(Arc::as_ref).collect();
        let types;
        let linked = {
            let mut linker = link::Linker::new(&records, &offsets, &manifests);
            types = linker.settle_types();
            in_parallel(files.len(), |ix| linker.file(ix as u32))
        };
        let mut model = Self {
            calls: Vec::with_capacity(files.len()),
            ..Self::default()
        };
        for (file, (calls, edges)) in (0..).zip(linked) {
            for (call, resolution) in (0..).zip(&calls) {
                match resolution {
                    Resolution::Link(link) => {
                        if link.exact {
                            model.reach.exact += 1;
                        } else {
                            model.reach.inferred += 1;
                        }
                        model
                            .callers
                            .entry(link.end)
                            .or_default()
                            .push((file, call));
                    }
                    Resolution::Outside => model.reach.outside += 1,
                    Resolution::Unknown => model.reach.unknown += 1,
                }
            }
            model.calls.push(calls);
            for edge in edges {
                let weight = model
                    .edges
                    .entry((edge.from, edge.to, edge.kind))
                    .or_default();
                weight.count += 1;
                weight.exact |= edge.exact;
            }
        }
        model.files = files;
        model.offsets = offsets;
        model.manifests = manifests;
        model.types = types;
        model
    }

    pub fn end(&self, key: &str) -> Option<End> {
        let file = |path: &str| {
            let found = self.files.binary_search_by(|file| (*file.path).cmp(path));
            found.ok().map(|ix| ix as u32)
        };
        if let Some(ix) = file(key) {
            return Some(End::File(ix));
        }
        // Paths may hold a `#` as well as names.
        key.match_indices('#').find_map(|(at, _)| {
            let ix = file(&key[..at])?;
            let symbols = &self.files[ix as usize].symbols;
            let local = symbols.iter().position(|s| s.key == key[at + 1..])?;
            Some(End::Symbol(self.at(ix, local as u32)))
        })
    }

    pub fn key(&self, end: End) -> String {
        match end {
            End::File(ix) => self.files[ix as usize].path.clone(),
            End::Symbol(at) => {
                let (file, symbol) = self.part(at);
                format!("{}#{}", self.files[file as usize].path, symbol.key)
            }
        }
    }

    /// Calls that could not be followed, as file and line, for judging the linker.
    pub fn unknown_calls(&self) -> impl Iterator<Item = (&str, u32, &crate::flow::Call)> {
        self.files
            .iter()
            .zip(&self.calls)
            .flat_map(|(file, calls)| {
                let written = file.flow.calls.iter().zip(calls);
                written
                    .filter(|(_, resolution)| **resolution == Resolution::Unknown)
                    .map(|(call, _)| (file.path.as_str(), call.line, call))
            })
    }

    pub fn part(&self, symbol: u32) -> (u32, &Symbol) {
        let file = self.offsets.partition_point(|first| *first <= symbol) - 1;
        let symbol = &self.files[file].symbols[(symbol - self.offsets[file]) as usize];
        (file as u32, symbol)
    }

    /// The global number of a file's own symbol.
    pub fn at(&self, file: u32, local: u32) -> u32 {
        self.offsets[file as usize] + local
    }
}

/// Runs `work` for each index on all cores and keeps the order.
pub(crate) fn in_parallel<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(count.div_ceil(4))
        .max(1);
    let next = AtomicUsize::new(0);
    let mut results: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                deep_thread(scope, || {
                    let mut done = Vec::new();
                    loop {
                        let ix = next.fetch_add(1, Ordering::Relaxed);
                        if ix >= count {
                            return done;
                        }
                        done.push((ix, work(ix)));
                    }
                })
                .expect("a thread can be started")
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker does not panic"))
            .collect()
    });
    results.sort_unstable_by_key(|(ix, _)| *ix);
    results.into_iter().map(|(_, result)| result).collect()
}
