//! Reads how values move through written code: who calls what, with which
//! arguments, where a name got its value and what a function returns.
//!
//! Everything here is syntax. A [`Path`] says what was written; only the linker in
//! [`crate::model`] decides which declaration it means.

mod imports;
mod shape;
mod walk;

#[cfg(test)]
mod tests;

use std::sync::Arc;

pub use walk::{deep_thread, read};

/// A name as written. A file keeps each of its names once, however often it is used.
pub type Name = Arc<str>;

/// Index into one file's declarations, slots or calls.
pub type Ix = u32;

/// Where a written value starts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Root {
    /// A parameter or variable of this file.
    Slot(Ix),
    /// The receiver: `self` or `this`.
    This,
    /// A name with no local binding in scope.
    Name(Name),
    /// The result of a call.
    Call(Ix),
}

/// A written reference such as `self.store.save`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Path {
    pub root: Root,
    pub rest: Vec<Name>,
}

impl Path {
    pub fn of(root: Root) -> Self {
        Self {
            root,
            rest: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotKind {
    Parameter,
    Local,
}

/// A named place that holds a value.
#[derive(Debug, Clone)]
pub struct Slot {
    pub kind: SlotKind,
    pub name: String,
    /// The callable that contains it, or `None` at file or type level.
    pub owner: Option<Ix>,
    /// The declaration that introduced it, when the inventory has one.
    pub declaration: Option<Ix>,
    /// Position among the arguments a caller writes.
    pub position: Option<u16>,
    pub type_name: Option<String>,
    pub sources: Vec<Path>,
    pub line: u32,
    /// Belongs to an unnamed function, so it is not a part of the file's structure.
    pub nested: bool,
    /// The initial value as written, shortened.
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Argument {
    pub name: Option<String>,
    pub sources: Vec<Path>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Call {
    pub owner: Option<Ix>,
    pub callee: Path,
    pub constructs: bool,
    /// Hands on the value it is given: `.clone()`, `Some(..)`.
    pub passes: bool,
    pub arguments: Vec<Argument>,
    pub line: u32,
}

/// A read or write of something outside the function's own variables.
#[derive(Debug, Clone)]
pub struct Access {
    pub owner: Option<Ix>,
    pub path: Path,
    pub line: u32,
}

#[derive(Debug, Clone)]
pub struct Write {
    pub access: Access,
    pub sources: Vec<Path>,
    pub text: String,
}

/// The value side of one callable declaration.
#[derive(Debug, Clone, Default)]
pub struct Function {
    pub declaration: Ix,
    pub parameters: Vec<Ix>,
    pub returns: Vec<Path>,
    pub return_type: Option<String>,
    /// `Store` in `int Store::save()` or `function Store:save()`.
    pub qualifier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedName {
    pub original: String,
    pub local: String,
}

/// One written dependency on another file, package or namespace.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Import {
    pub module: String,
    pub names: Vec<ImportedName>,
    /// The name that stands for the whole module.
    pub alias: Option<String>,
    pub wildcard: bool,
    /// Passed on to importers of this file.
    pub reexport: bool,
    /// How many inline modules surround it; Rust's `super` counts them.
    pub nesting: u16,
    pub line: u32,
}

/// A type that builds on another: a base class, an interface, a trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub owner: Ix,
    pub name: String,
    pub line: u32,
}

#[derive(Debug, Clone, Default)]
pub struct FileFlow {
    pub package: Option<String>,
    pub imports: Vec<Import>,
    pub default_export: Option<String>,
    pub bases: Vec<Base>,
    pub functions: Vec<Function>,
    pub slots: Vec<Slot>,
    pub calls: Vec<Call>,
    pub reads: Vec<Access>,
    pub writes: Vec<Write>,
    /// The bounded reader stopped before the end of the file.
    pub truncated: bool,
}

impl FileFlow {
    /// Gives back the room that lists were given to grow. A project keeps a great many.
    fn settle(&mut self) {
        fn paths(paths: &mut Vec<Path>) {
            paths.shrink_to_fit();
            for path in paths {
                path.rest.shrink_to_fit();
            }
        }
        self.functions.shrink_to_fit();
        for function in &mut self.functions {
            paths(&mut function.returns);
        }
        self.slots.shrink_to_fit();
        for slot in &mut self.slots {
            paths(&mut slot.sources);
        }
        self.calls.shrink_to_fit();
        for call in &mut self.calls {
            call.callee.rest.shrink_to_fit();
            call.arguments.shrink_to_fit();
            for argument in &mut call.arguments {
                paths(&mut argument.sources);
            }
        }
        self.reads.shrink_to_fit();
        for read in &mut self.reads {
            read.path.rest.shrink_to_fit();
        }
    }
}
