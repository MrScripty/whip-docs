//! Follows values: inside one function, and across calls through the project.

use foldhash::{HashMap, HashMapExt};
use std::collections::VecDeque;

use serde::Serialize;

use super::link::Linker;
use super::record::FileRecord;
use super::{End, Model, Resolution};
use crate::flow::{Argument, Ix, Path, Root, SlotKind};

const MAX_STEPS: usize = 160;
const MAX_HOPS: u32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Parameter,
    Local,
    /// A call, standing for the value it gives back.
    Call,
    Return,
    /// Data that outlives the function.
    Memory,
    /// An expression written in place.
    Value,
}

/// Something in the code that holds a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Slot(u32, Ix),
    Call(u32, Ix),
    Return(u32),
    Memory(u32),
    /// An argument expression: file, call, position.
    Argument(u32, Ix, u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Back to where the value was formed.
    Origin,
    /// Onwards to everything it reaches.
    Use,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub place: Place,
    pub kind: StepKind,
    pub name: String,
    /// The code that forms it.
    pub text: String,
    /// The part of the project it is written in.
    pub within: End,
    pub line: u32,
    /// What it refers to: the function called, or the data stored.
    pub target: Option<End>,
    pub exact: bool,
    pub hops: u32,
}

/// Steps with links between them, by position in `steps`.
#[derive(Debug, Clone, Default)]
pub struct Trace {
    pub steps: Vec<Step>,
    pub links: Vec<(u32, u32)>,
    pub truncated: bool,
}

/// One function opened up.
pub type Inside = Trace;

impl Trace {
    fn link(&mut self, from: u32, to: u32) {
        if from != to && !self.links.contains(&(from, to)) {
            self.links.push((from, to));
        }
    }
}

/// Calls, as file and index, that a value came back through, outermost first.
type Through = Vec<(u32, Ix)>;

struct Tracer<'m> {
    model: &'m Model,
    linker: Linker<'m>,
    trace: Trace,
    known: HashMap<Place, u32>,
}

impl Model {
    /// Parameters, variables, calls, stored data and results of one part, and how
    /// values move between them.
    pub fn inside(&self, end: End) -> Inside {
        self.with_tracer(|tracer| tracer.inside(end))
    }

    /// Follows one value until it leaves the project or the bounds are reached.
    pub fn trace(&self, from: Place, way: Way) -> Option<Trace> {
        self.contains(from)
            .then(|| self.with_tracer(|tracer| tracer.follow(from, way)))
    }

    fn with_tracer(&self, work: impl FnOnce(&mut Tracer<'_>)) -> Trace {
        let records: Vec<&FileRecord> = self.files.iter().map(AsRef::as_ref).collect();
        let mut tracer = Tracer {
            model: self,
            linker: Linker::new(&records, &self.offsets, &self.manifests)
                .with_types(self.types.clone()),
            trace: Trace::default(),
            known: HashMap::new(),
        };
        work(&mut tracer);
        tracer.trace
    }

    fn contains(&self, place: Place) -> bool {
        let flow = |file: u32| self.files.get(file as usize).map(|f| &f.flow);
        match place {
            Place::Slot(file, slot) => flow(file).is_some_and(|f| f.slots.len() > slot as usize),
            Place::Call(file, call) => flow(file).is_some_and(|f| f.calls.len() > call as usize),
            Place::Argument(file, call, at) => flow(file)
                .and_then(|f| f.calls.get(call as usize))
                .is_some_and(|call| call.arguments.len() > at as usize),
            Place::Return(symbol) | Place::Memory(symbol) => self
                .files
                .iter()
                .map(|f| f.symbols.len())
                .sum::<usize>()
                .gt(&(symbol as usize)),
        }
    }
}

impl<'m> Tracer<'m> {
    fn record(&self, file: u32) -> &'m FileRecord {
        &self.model.files[file as usize]
    }

    fn owner(&self, file: u32, declaration: Option<Ix>) -> Option<u32> {
        self.record(file)
            .owner(declaration)
            .map(|local| self.model.at(file, local))
    }

    fn step(&mut self, place: Place, hops: u32) -> Option<u32> {
        if let Some(known) = self.known.get(&place) {
            return Some(*known);
        }
        if self.trace.steps.len() >= MAX_STEPS {
            self.trace.truncated = true;
            return None;
        }
        let within = |tracer: &Self, file: u32, owner: Option<Ix>| {
            tracer
                .owner(file, owner)
                .map_or(End::File(file), End::Symbol)
        };
        let step = match place {
            Place::Slot(file, at) => {
                let slot = &self.record(file).flow.slots[at as usize];
                Step {
                    place,
                    kind: match slot.kind {
                        SlotKind::Parameter => StepKind::Parameter,
                        SlotKind::Local => StepKind::Local,
                    },
                    name: slot.name.clone(),
                    text: slot.text.clone(),
                    within: within(self, file, slot.owner),
                    line: slot.line,
                    target: None,
                    exact: true,
                    hops,
                }
            }
            Place::Call(file, at) => {
                let call = &self.record(file).flow.calls[at as usize];
                let (target, exact) = match self.model.calls[file as usize][at as usize] {
                    Resolution::Link(link) => (Some(link.end), link.exact),
                    _ => (None, true),
                };
                Step {
                    place,
                    kind: StepKind::Call,
                    name: spelled(self.record(file), &call.callee),
                    text: call
                        .arguments
                        .iter()
                        .map(|a| a.text.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    within: within(self, file, call.owner),
                    line: call.line,
                    target,
                    exact,
                    hops,
                }
            }
            Place::Argument(file, call, at) => {
                let call = &self.record(file).flow.calls[call as usize];
                let argument = &call.arguments[at as usize];
                Step {
                    place,
                    kind: StepKind::Value,
                    name: argument.text.clone(),
                    text: String::new(),
                    within: within(self, file, call.owner),
                    line: call.line,
                    target: None,
                    exact: true,
                    hops,
                }
            }
            Place::Return(symbol) => {
                let (_, part) = self.model.part(symbol);
                Step {
                    place,
                    kind: StepKind::Return,
                    name: part.name.clone(),
                    text: String::new(),
                    within: End::Symbol(symbol),
                    line: part.end_line,
                    target: None,
                    exact: true,
                    hops,
                }
            }
            Place::Memory(symbol) => {
                let (file, part) = self.model.part(symbol);
                let owner = part.parent.map(|p| End::Symbol(self.model.at(file, p)));
                Step {
                    place,
                    kind: StepKind::Memory,
                    name: part.name.clone(),
                    text: part
                        .slot
                        .map(|s| self.record(file).flow.slots[s as usize].text.clone())
                        .unwrap_or_default(),
                    within: owner.unwrap_or(End::File(file)),
                    line: part.line,
                    target: Some(End::Symbol(symbol)),
                    exact: true,
                    hops,
                }
            }
        };
        let ix = self.trace.steps.len() as u32;
        self.trace.steps.push(step);
        self.known.insert(place, ix);
        Some(ix)
    }

    /// The place a written source reads from.
    fn source(&self, file: u32, owner: Option<Ix>, path: &Path) -> Option<Place> {
        if let Root::Call(call) = path.root {
            return Some(Place::Call(file, call));
        }
        if let Root::Slot(slot) = path.root {
            let declared = &self.record(file).flow.slots[slot as usize];
            if declared.owner.is_some() || declared.kind == SlotKind::Parameter {
                return Some(Place::Slot(file, slot));
            }
        }
        self.linker
            .memory(file, self.owner(file, owner), path)
            .map(Place::Memory)
    }

    fn sources(&self, file: u32, owner: Option<Ix>, paths: &[Path]) -> Vec<Place> {
        let mut places: Vec<Place> = Vec::new();
        for path in paths {
            if let Some(place) = self.source(file, owner, path) {
                if !places.contains(&place) {
                    places.push(place);
                }
            }
        }
        places
    }

    fn inside(&mut self, end: End) {
        let (file, own) = match end {
            End::File(file) => (file, None),
            End::Symbol(symbol) => (self.model.part(symbol).0, Some(symbol)),
        };
        let record = self.record(file);
        let mine = |tracer: &Self, owner: Option<Ix>| tracer.owner(file, owner) == own;
        for (at, slot) in (0..).zip(&record.flow.slots) {
            let shown = slot.owner.is_some() || slot.kind == SlotKind::Parameter;
            if shown && mine(self, slot.owner) {
                self.step(Place::Slot(file, at), 0);
            }
        }
        for (at, call) in (0..).zip(&record.flow.calls) {
            if mine(self, call.owner) && !call.passes {
                self.step(Place::Call(file, at), 0);
            }
        }
        let mut wanted = Vec::new();
        for step in &self.trace.steps {
            match step.place {
                Place::Slot(_, at) => {
                    let slot = &record.flow.slots[at as usize];
                    for from in self.sources(file, slot.owner, &slot.sources) {
                        wanted.push((from, step.place));
                    }
                }
                Place::Call(_, at) => {
                    let call = &record.flow.calls[at as usize];
                    for argument in &call.arguments {
                        for from in self.sources(file, call.owner, &argument.sources) {
                            wanted.push((from, step.place));
                        }
                    }
                    // The object a method is called on goes in as well.
                    if !call.callee.rest.is_empty() {
                        let mut receiver = call.callee.clone();
                        receiver.rest.pop();
                        if let Some(from) = self.source(file, call.owner, &receiver) {
                            wanted.push((from, step.place));
                        }
                    }
                }
                _ => {}
            }
        }
        for write in &record.flow.writes {
            if !mine(self, write.access.owner) {
                continue;
            }
            let owner = self.owner(file, write.access.owner);
            if let Some(symbol) = self.linker.memory(file, owner, &write.access.path) {
                self.step(Place::Memory(symbol), 0);
                for from in self.sources(file, write.access.owner, &write.sources) {
                    wanted.push((from, Place::Memory(symbol)));
                }
            }
        }
        if let Some(symbol) = own {
            if let Some(function) = self.model.part(symbol).1.function {
                let function = &record.flow.functions[function as usize];
                for from in self.sources(file, Some(function.declaration), &function.returns) {
                    wanted.push((from, Place::Return(symbol)));
                }
            }
        }
        for (from, to) in wanted {
            if let (Some(from), Some(to)) = (self.step(from, 0), self.step(to, 0)) {
                self.trace.link(from, to);
            }
        }
    }

    fn follow(&mut self, start: Place, way: Way) {
        self.step(start, 0);
        // A call that a value came back through; its arguments are the only ones
        // that matter further back.
        let mut queue: VecDeque<(Place, u32, Through)> = VecDeque::new();
        queue.push_back((start, 0, Vec::new()));
        while let Some((place, hops, through)) = queue.pop_front() {
            if hops >= MAX_HOPS {
                self.trace.truncated = true;
                continue;
            }
            let next = match way {
                Way::Origin => self.origins(place, &through),
                Way::Use => self.uses(place),
            };
            for (other, through) in next {
                let seen = self.known.contains_key(&other);
                let (Some(here), Some(there)) =
                    (self.step(place, hops), self.step(other, hops + 1))
                else {
                    return;
                };
                match way {
                    Way::Origin => self.trace.link(there, here),
                    Way::Use => self.trace.link(here, there),
                }
                if !seen {
                    queue.push_back((other, hops + 1, through));
                }
            }
        }
    }

    fn origins(&self, place: Place, through: &[(u32, Ix)]) -> Vec<(Place, Through)> {
        let keep = |places: Vec<Place>| -> Vec<_> {
            places.into_iter().map(|p| (p, through.to_vec())).collect()
        };
        match place {
            Place::Slot(file, at) => {
                let slot = &self.record(file).flow.slots[at as usize];
                if slot.kind == SlotKind::Local {
                    return keep(self.sources(file, slot.owner, &slot.sources));
                }
                let Some((calls, outer)) = self.calls_filling(file, slot.owner, through) else {
                    return Vec::new();
                };
                calls
                    .into_iter()
                    .filter_map(|(from, call)| {
                        let position = self.argument_for(from, call, place)?;
                        let written = &self.record(from).flow.calls[call as usize];
                        let argument = &written.arguments[position as usize];
                        Some((
                            self.argument_place(from, call, position, argument),
                            outer.clone(),
                        ))
                    })
                    .collect()
            }
            Place::Argument(file, call, at) => {
                let call = &self.record(file).flow.calls[call as usize];
                keep(self.sources(file, call.owner, &call.arguments[at as usize].sources))
            }
            Place::Call(file, at) => {
                let call = &self.record(file).flow.calls[at as usize];
                if let Resolution::Link(link) = self.model.calls[file as usize][at as usize] {
                    if let End::Symbol(symbol) = link.end {
                        if let Some(function) = self.model.part(symbol).1.function {
                            let home = self.model.part(symbol).0;
                            let function = &self.record(home).flow.functions[function as usize];
                            let returned =
                                self.sources(home, Some(function.declaration), &function.returns);
                            if !returned.is_empty() {
                                let mut through = through.to_vec();
                                through.push((file, at));
                                return returned
                                    .into_iter()
                                    .map(|p| (p, through.clone()))
                                    .collect();
                            }
                        }
                    }
                }
                let mut paths: Vec<Path> = call
                    .arguments
                    .iter()
                    .flat_map(|a| a.sources.iter().cloned())
                    .collect();
                if !call.callee.rest.is_empty() {
                    let mut receiver = call.callee.clone();
                    receiver.rest.pop();
                    paths.push(receiver);
                }
                keep(self.sources(file, call.owner, &paths))
            }
            Place::Memory(symbol) => {
                let (home, part) = self.model.part(symbol);
                let mut found = Vec::new();
                if let Some(slot) = part.slot {
                    let slot = &self.record(home).flow.slots[slot as usize];
                    found.extend(self.sources(home, slot.owner, &slot.sources));
                }
                for (file, write) in self.writes_to(symbol) {
                    let write = &self.record(file).flow.writes[write];
                    for place in self.sources(file, write.access.owner, &write.sources) {
                        if !found.contains(&place) {
                            found.push(place);
                        }
                    }
                }
                if let Some(parent) = part.parent {
                    let of = End::Symbol(self.model.at(home, parent));
                    for (from, call) in self.model.callers.get(&of).into_iter().flatten() {
                        if let Some(position) = self.argument_for(*from, *call, place) {
                            let written = &self.record(*from).flow.calls[*call as usize];
                            let argument = &written.arguments[position as usize];
                            let place = self.argument_place(*from, *call, position, argument);
                            if !found.contains(&place) {
                                found.push(place);
                            }
                        }
                    }
                }
                // What is stored came from many calls, not only the one just left.
                found.into_iter().map(|p| (p, Vec::new())).collect()
            }
            Place::Return(symbol) => {
                let (file, part) = self.model.part(symbol);
                let Some(function) = part.function else {
                    return Vec::new();
                };
                let function = &self.record(file).flow.functions[function as usize];
                keep(self.sources(file, Some(function.declaration), &function.returns))
            }
        }
    }

    /// The calls that give a function's parameters their values, and the calls still
    /// to be left after that.
    fn calls_filling(
        &self,
        file: u32,
        owner: Option<Ix>,
        through: &[(u32, Ix)],
    ) -> Option<(Vec<(u32, u32)>, Through)> {
        let mut ends = vec![match self.owner(file, owner) {
            Some(symbol) => End::Symbol(symbol),
            None => End::File(file),
        }];
        if let End::Symbol(symbol) = ends[0] {
            // Constructing a type runs its constructor.
            if let Some(parent) = self.model.part(symbol).1.parent {
                let of = End::Symbol(self.model.at(file, parent));
                let runs = self.linker.parameters(of);
                let own = self.linker.parameters(ends[0]);
                if runs.is_some() && runs == own {
                    ends.push(of);
                }
            }
        }
        let calls: Vec<(u32, u32)> = ends
            .iter()
            .filter_map(|end| self.model.callers.get(end))
            .flatten()
            .copied()
            .collect();
        if let Some((last, outer)) = through.split_last() {
            if calls.contains(last) {
                return Some((vec![*last], outer.to_vec()));
            }
        }
        Some((calls, Vec::new()))
    }

    /// A plain name is that variable; anything longer is worth showing as written.
    fn argument_place(&self, file: u32, call: Ix, at: u32, argument: &Argument) -> Place {
        if let [path] = &argument.sources[..] {
            let owner = self.record(file).flow.calls[call as usize].owner;
            if spelled(self.record(file), path) == argument.text
                || matches!(path.root, Root::Call(_)) && path.rest.is_empty()
            {
                if let Some(place) = self.source(file, owner, path) {
                    return place;
                }
            }
        }
        Place::Argument(file, call, at)
    }

    /// Which argument of a call fills a parameter.
    fn argument_for(&self, file: u32, call: Ix, parameter: Place) -> Option<u32> {
        let arguments = &self.record(file).flow.calls[call as usize].arguments;
        (0..arguments.len() as u32)
            .find(|at| self.parameters_for(file, call, *at).contains(&parameter))
    }

    /// A field written by name in a construction is stored data, not a parameter.
    fn filled(&self, file: u32, slot: Ix) -> Place {
        let record = self.record(file);
        let field = record
            .owner(record.flow.slots[slot as usize].declaration)
            .filter(|local| record.symbols[*local as usize].slot == Some(slot))
            .filter(|_| record.flow.slots[slot as usize].kind == SlotKind::Local);
        match field {
            Some(local) => Place::Memory(self.model.at(file, local)),
            None => Place::Slot(file, slot),
        }
    }

    /// Which parameters an argument fills. A pattern can take one argument apart.
    fn parameters_for(&self, file: u32, call: Ix, at: u32) -> Vec<Place> {
        let Resolution::Link(link) = self.model.calls[file as usize][call as usize] else {
            return Vec::new();
        };
        let Some((home, parameters)) = self.linker.parameters(link.end) else {
            return Vec::new();
        };
        let written = &self.record(file).flow.calls[call as usize];
        let argument = &written.arguments[at as usize];
        let slots = &self.record(home).flow.slots;
        if let Some(name) = &argument.name {
            let named = parameters
                .iter()
                .filter(|p| slots[**p as usize].name == *name);
            return named.map(|p| self.filled(home, *p)).collect();
        }
        let receiver = match link.end {
            End::Symbol(symbol) => self.linker.passes_receiver(file, call, symbol),
            End::File(_) => false,
        };
        let position = at + u32::from(receiver);
        let last = parameters
            .iter()
            .filter_map(|p| slots[*p as usize].position)
            .max();
        parameters
            .iter()
            .filter(|p| {
                let filled = slots[**p as usize].position.map(u32::from);
                // Extra arguments go to a trailing rest parameter.
                filled == Some(position.min(last.map_or(position, u32::from)))
            })
            .map(|p| self.filled(home, *p))
            .collect()
    }

    fn writes_to(&self, symbol: u32) -> Vec<(u32, usize)> {
        let mut found = Vec::new();
        let mut writers: Vec<End> = self
            .model
            .edges
            .keys()
            .filter(|(_, to, kind)| *to == End::Symbol(symbol) && *kind == super::EdgeKind::Write)
            .map(|(from, _, _)| *from)
            .collect();
        writers.sort_unstable();
        for writer in writers {
            let (file, own) = match writer {
                End::File(file) => (file, None),
                End::Symbol(symbol) => (self.model.part(symbol).0, Some(symbol)),
            };
            for (at, write) in self.record(file).flow.writes.iter().enumerate() {
                let owner = self.owner(file, write.access.owner);
                if owner == own
                    && self.linker.memory(file, owner, &write.access.path) == Some(symbol)
                {
                    found.push((file, at));
                }
            }
        }
        found
    }

    fn uses(&self, place: Place) -> Vec<(Place, Through)> {
        let (file, root) = match place {
            Place::Slot(file, slot) => (file, Root::Slot(slot)),
            Place::Call(file, call) => (file, Root::Call(call)),
            Place::Return(symbol) => {
                let calls = self.model.callers.get(&End::Symbol(symbol));
                let calls = calls.into_iter().flatten();
                return calls
                    .map(|(file, call)| (Place::Call(*file, *call), Vec::new()))
                    .collect();
            }
            // Data can be read from anywhere; following every reader would show the
            // whole project instead of this value.
            Place::Memory(_) | Place::Argument(..) => return Vec::new(),
        };
        let flow = &self.record(file).flow;
        let mentions = |paths: &[Path]| paths.iter().any(|p| p.root == root);
        let mut found = Vec::new();
        for (at, slot) in (0..).zip(&flow.slots) {
            if slot.owner.is_some() && mentions(&slot.sources) {
                found.push(Place::Slot(file, at));
            }
        }
        for (at, call) in (0..).zip(&flow.calls) {
            let mut leaves = call.callee.root == root && !call.callee.rest.is_empty();
            for (position, argument) in (0..).zip(&call.arguments) {
                if !mentions(&argument.sources) {
                    continue;
                }
                let filled = self.parameters_for(file, at, position);
                leaves |= filled.is_empty();
                found.extend(filled);
            }
            if leaves {
                found.push(Place::Call(file, at));
            }
        }
        for write in &flow.writes {
            if mentions(&write.sources) {
                let owner = self.owner(file, write.access.owner);
                let stored = self.linker.memory(file, owner, &write.access.path);
                found.extend(stored.map(Place::Memory));
            }
        }
        for function in &flow.functions {
            if mentions(&function.returns) {
                if let Some(symbol) = self.owner(file, Some(function.declaration)) {
                    found.push(Place::Return(symbol));
                }
            }
        }
        found.into_iter().map(|p| (p, Vec::new())).collect()
    }
}

/// A path the way the code spells it.
fn spelled(record: &FileRecord, path: &Path) -> String {
    let root = match &path.root {
        Root::Slot(slot) => record.flow.slots[*slot as usize].name.clone(),
        Root::This => match record.dialect {
            crate::syntax::Dialect::Rust | crate::syntax::Dialect::Python => "self".to_owned(),
            _ => "this".to_owned(),
        },
        Root::Name(name) => name.to_string(),
        Root::Call(call) => {
            let callee = &record.flow.calls[*call as usize].callee;
            let depth = matches!(callee.root, Root::Call(_));
            // Long method chains read best by their last step.
            let name = callee.rest.last().cloned();
            match name {
                Some(name) if depth => format!("…{name}()"),
                Some(name) => format!("{name}()"),
                None => match &callee.root {
                    Root::Name(name) => format!("{name}()"),
                    _ => "()".to_owned(),
                },
            }
        }
    };
    std::iter::once(root)
        .chain(path.rest.iter().map(|part| part.to_string()))
        .collect::<Vec<_>>()
        .join(".")
}
