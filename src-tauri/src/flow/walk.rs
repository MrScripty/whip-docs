use foldhash::{HashMap, HashMapExt, HashSet};
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::thread::{Scope, ScopedJoinHandle};

use tree_sitter::{Node, Parser, Tree};

use super::shape::*;
use super::*;
use crate::syntax::{parse_bounded, DeclarationKind, Dialect, FileAnalysis};

const MAX_DEPTH: usize = 400;
const MAX_VISITS: usize = 400_000;

/// Enough for `MAX_DEPTH` nested expressions in an unoptimised build.
const STACK: usize = 32 << 20;

thread_local! {
    /// Whether this thread was started with `STACK`.
    static DEEP: Cell<bool> = const { Cell::new(false) };
}

/// Starts a thread on which `read` runs directly. One for many files is much faster
/// than one for each.
pub fn deep_thread<'scope, T: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    work: impl FnOnce() -> T + Send + 'scope,
) -> std::io::Result<ScopedJoinHandle<'scope, T>> {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn_scoped(scope, || {
            DEEP.set(true);
            work()
        })
}

/// Reads value flow for one analysed file. `source` is the text it was analysed from
/// and `tree` what it was parsed into, if it could be.
///
/// Expressions nest, so reading recurses. It runs on a stack of known size instead of
/// trusting whatever the caller has left.
pub fn read(source: &str, analysis: &FileAnalysis, tree: Option<&Tree>) -> FileFlow {
    let walk = || {
        let mut reader = Reader::new(source, analysis);
        if analysis.identity.dialect == Dialect::Svelte5 {
            reader.component(source, tree?);
        } else {
            reader.visit(tree?.root_node());
        }
        reader.out.settle();
        Some(reader.out)
    };
    let flow = if DEEP.get() {
        catch_unwind(AssertUnwindSafe(walk)).ok()
    } else {
        std::thread::scope(|scope| deep_thread(scope, walk).ok()?.join().ok())
    };
    flow.flatten().unwrap_or(FileFlow {
        truncated: true,
        ..FileFlow::default()
    })
}

pub(super) struct Reader<'s> {
    pub(super) source: &'s str,
    pub(super) dialect: Dialect,
    pub(super) offset: usize,
    pub(super) out: FileFlow,
    line_starts: Vec<usize>,
    by_name: HashMap<usize, Ix>,
    callable: HashMap<(usize, usize), Ix>,
    methods: Vec<bool>,
    names: RefCell<HashSet<Name>>,
    scopes: Vec<HashMap<String, Path>>,
    owner: Option<Ix>,
    function: Option<usize>,
    closures: usize,
    pub(super) modules: u16,
    /// What an inline callback is fed: `items` in `items.map(item => ...)`.
    feed: Option<Path>,
    /// Every type declaration by its first byte.
    types: HashMap<usize, Ix>,
    depth: usize,
    visits: usize,
}

impl<'s> Reader<'s> {
    fn new(source: &'s str, analysis: &FileAnalysis) -> Self {
        let callable_kind = |kind: &DeclarationKind| {
            matches!(
                kind,
                DeclarationKind::Function | DeclarationKind::Method | DeclarationKind::Snippet
            )
        };
        let declarations = &analysis.declarations;
        Self {
            source,
            dialect: analysis.identity.dialect,
            offset: 0,
            out: FileFlow::default(),
            line_starts: std::iter::once(0)
                .chain(source.match_indices('\n').map(|(at, _)| at + 1))
                .collect(),
            by_name: (0..)
                .zip(declarations)
                .map(|(ix, d)| (d.name_range.start_byte, ix))
                .collect(),
            callable: (0..)
                .zip(declarations)
                .filter(|(_, d)| callable_kind(&d.kind))
                .map(|(ix, d)| ((d.range.start_byte, d.range.end_byte), ix))
                .collect(),
            methods: declarations
                .iter()
                .map(|d| {
                    d.kind == DeclarationKind::Method
                        || d.parent_id.as_ref().is_some_and(|parent| {
                            declarations
                                .iter()
                                .any(|p| p.id == *parent && is_type_kind(&p.kind))
                        })
                })
                .collect(),
            names: RefCell::default(),
            scopes: vec![HashMap::new()],
            owner: None,
            function: None,
            closures: 0,
            modules: 0,
            feed: None,
            types: (0..)
                .zip(declarations)
                .filter(|(_, d)| is_type_kind(&d.kind))
                .map(|(ix, d)| (d.range.start_byte, ix))
                .collect(),
            depth: 0,
            visits: 0,
        }
    }

    fn region(&mut self, source: &'s str, dialect: Dialect, offset: usize) -> Vec<Path> {
        let mut parser = Parser::new();
        if parser.set_language(&dialect.language()).is_err() {
            return Vec::new();
        }
        let Some(tree) = parse_bounded(&mut parser, source) else {
            self.out.truncated = true;
            return Vec::new();
        };
        let outer = (self.source, self.dialect, self.offset);
        (self.source, self.dialect, self.offset) = (source, dialect, offset);
        let paths = self.visit(tree.root_node());
        (self.source, self.dialect, self.offset) = outer;
        paths
    }

    /// A Svelte component: scripts first, because the template uses their names.
    fn component(&mut self, source: &'s str, tree: &Tree) {
        let (mut scripts, mut template) = (Vec::new(), Vec::new());
        let mut script_dialect = Dialect::JavaScript;
        let mut pending = vec![tree.root_node()];
        while let Some(node) = pending.pop() {
            match node.kind() {
                "script_element" => {
                    if child(node, &["start_tag"])
                        .is_some_and(|tag| text(tag, source).contains("ts"))
                    {
                        script_dialect = Dialect::TypeScript;
                    }
                    scripts.extend(child(node, &["raw_text"]));
                    continue;
                }
                "start_tag" | "self_closing_tag" | "expression" => {
                    template.push(node);
                    continue;
                }
                _ => {}
            }
            pending.extend(children(node).into_iter().rev());
        }
        scripts.sort_by_key(Node::start_byte);
        for script in scripts {
            self.region(text(script, source), script_dialect, script.start_byte());
        }
        for node in template {
            if node.kind() == "expression" {
                self.template_value(node, script_dialect);
            } else {
                self.component_tag(node, script_dialect);
            }
        }
    }

    fn template_value(&mut self, node: Node<'_>, dialect: Dialect) -> Vec<Path> {
        match child(node, &["svelte_raw_text"]) {
            Some(raw) => {
                let source = self.source;
                self.region(text(raw, source), dialect, raw.start_byte())
            }
            None => Vec::new(),
        }
    }

    /// `<Panel title={name} />` calls a component with named arguments.
    fn component_tag(&mut self, tag: Node<'_>, dialect: Dialect) {
        let mut arguments = Vec::new();
        for attribute in children(tag) {
            if attribute.kind() != "attribute" {
                continue;
            }
            let name = child(attribute, &["attribute_name"]);
            let mut sources = Vec::new();
            let mut values = Vec::new();
            let mut pending = children(attribute);
            while let Some(part) = pending.pop() {
                if child(part, &["svelte_raw_text"]).is_some() {
                    values.push(part);
                } else {
                    pending.extend(children(part));
                }
            }
            for value in &values {
                sources.extend(self.template_value(*value, dialect));
            }
            let written = values.first().copied().unwrap_or(attribute);
            // `{name}` passes a value under its own name.
            let name = name.unwrap_or(written);
            arguments.push(Argument {
                name: Some(self.text(name).trim_matches(['{', '}']).to_owned()),
                sources: dedupe(sources),
                text: unbraced(snippet(written, self.source)),
            });
        }
        let Some(name) = child(tag, &["tag_name"]).map(|n| self.text(n)) else {
            return;
        };
        if name.starts_with(char::is_uppercase) {
            let callee = self.dotted(name);
            self.push_call(tag, callee, true, arguments);
        }
    }

    pub(super) fn line(&self, node: Node<'_>) -> u32 {
        let byte = self.offset + node.start_byte();
        self.line_starts.partition_point(|start| *start <= byte) as u32
    }

    pub(super) fn text(&self, node: Node<'_>) -> &'s str {
        text(node, self.source)
    }

    /// The one copy of a name.
    fn name(&self, written: &str) -> Name {
        let mut names = self.names.borrow_mut();
        if let Some(known) = names.get(written) {
            return known.clone();
        }
        let name = Name::from(written);
        names.insert(name.clone());
        name
    }

    fn lookup(&self, name: &str) -> Path {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .cloned()
            .unwrap_or_else(|| Path::of(Root::Name(self.name(name))))
    }

    /// The reference a dotted type name spells.
    fn dotted(&self, name: &str) -> Path {
        let mut parts = name.split('.');
        let mut path = self.lookup(parts.next().unwrap_or(name));
        path.rest.extend(parts.map(|part| self.name(part)));
        path
    }

    /// Records that a local name stands for something other than a slot.
    pub(super) fn hide(&mut self, name: &str) {
        let path = Path::of(Root::Name(self.name(name)));
        self.scopes
            .last_mut()
            .expect("file scope")
            .insert(name.to_owned(), path);
    }

    /// Visits a node for its effects and returns the values its result is formed from.
    pub(super) fn visit(&mut self, node: Node<'_>) -> Vec<Path> {
        self.visits += 1;
        if self.visits > MAX_VISITS || self.depth >= MAX_DEPTH {
            self.out.truncated = true;
            return Vec::new();
        }
        self.depth += 1;
        let paths = self.visit_kind(node);
        self.depth -= 1;
        dedupe(paths)
    }

    /// Visits an initial value. Outside functions, what it does belongs to the name it
    /// is given.
    fn initial(&mut self, name: Option<Node<'_>>, value: Option<Node<'_>>) -> Vec<Path> {
        let Some(value) = value else {
            return Vec::new();
        };
        let owner = self.owner;
        let container = value.kind().ends_with("_declaration") || value.kind() == "class";
        if owner.is_none() && self.closures == 0 && !container {
            self.owner = name
                .and_then(|name| self.by_name.get(&(self.offset + name.start_byte())))
                .copied();
        }
        let sources = self.visit(value);
        self.owner = owner;
        sources
    }

    fn visit_children(&mut self, node: Node<'_>) -> Vec<Path> {
        let mut paths = Vec::new();
        for child in children(node) {
            paths.extend(self.visit(child));
        }
        paths
    }

    fn scoped<T>(&mut self, body: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(HashMap::new());
        let result = body(self);
        self.scopes.pop();
        result
    }

    fn visit_kind(&mut self, node: Node<'_>) -> Vec<Path> {
        let kind = node.kind();
        let range = (
            self.offset + node.start_byte(),
            self.offset + node.end_byte(),
        );
        if let Some(&ix) = self.callable.get(&range) {
            // `Store z(a);` inside a function looks like a prototype but constructs.
            let constructs = kind == "declaration" && self.owner.is_some();
            // A wrapper can span exactly the declaration it holds; the inner node is it.
            let wraps = children(node)
                .first()
                .is_some_and(|only| only.byte_range() == node.byte_range());
            if self.owner != Some(ix) && !constructs && !wraps {
                self.callable_declaration(node, ix);
                return Vec::new();
            }
        }
        if is_type(kind) || is_literal(kind) || self.import(node) {
            return Vec::new();
        }
        if is_receiver(kind) {
            return vec![Path::of(receiver(kind))];
        }
        if is_identifier(kind) {
            let path = self.lookup(self.text(node));
            self.note_read(&path, node);
            return vec![path];
        }
        if is_call(kind) {
            return self.call(node);
        }
        if is_member(kind) {
            return self.member(node);
        }
        if is_closure(kind) {
            return self.closure(node);
        }
        if is_block(kind) {
            return self.scoped(|reader| reader.block(node));
        }
        match kind {
            "let_declaration" => {
                let value = field(node, &["value"]);
                let sources = value.map(|v| self.visit(v)).unwrap_or_default();
                self.bind(
                    field(node, &["pattern"]),
                    &sources,
                    field(node, &["type"]),
                    value,
                );
                if let Some(otherwise) = field(node, &["alternative"]) {
                    self.visit(otherwise);
                }
            }
            "let_condition" => {
                let value = field(node, &["value"]);
                let sources = value.map(|v| self.visit(v)).unwrap_or_default();
                self.bind(field(node, &["pattern"]), &sources, None, value);
            }
            "variable_declarator" => {
                let name = field(node, &["name"]);
                let value = field(node, &["value"]).or_else(|| {
                    children(node)
                        .into_iter()
                        .rev()
                        .find(|child| Some(child.id()) != name.map(|n| n.id()))
                        .filter(|child| !is_type(child.kind()))
                });
                if self.import_binding(name, value) {
                    return Vec::new();
                }
                let sources = self.initial(name, value);
                let typed = field(node, &["type"])
                    .or_else(|| node.parent().and_then(|p| field(p, &["type"])));
                self.bind(name, &sources, typed, value);
            }
            "init_declarator" => {
                let name = field(node, &["declarator"]);
                let value = field(node, &["value"]);
                let sources = self.initial(name, value);
                let typed = node.parent().and_then(|p| field(p, &["type"]));
                self.bind(name, &sources, typed, value);
            }
            "const_item" | "static_item" => {
                let name = field(node, &["name"]);
                let value = field(node, &["value"]);
                let sources = self.initial(name, value);
                self.bind(name, &sources, field(node, &["type"]), value);
            }
            "declaration" if matches!(self.dialect, Dialect::C | Dialect::Cpp) => {
                self.c_declaration(node);
            }
            "variable_declaration" if self.dialect == Dialect::Zig => self.zig_declaration(node),
            "assignment_statement" if matches!(self.dialect, Dialect::Lua | Dialect::Odin) => {
                return self.split_assignment(node);
            }
            "var_declaration" | "const_declaration" if self.dialect == Dialect::Odin => {
                return self.split_assignment(node);
            }
            "property_declaration" if self.dialect == Dialect::Kotlin => {
                let target = child(
                    node,
                    &["variable_declaration", "multi_variable_declaration"],
                );
                let value = children(node).into_iter().rev().find(|c| {
                    Some(c.id()) != target.map(|t| t.id())
                        && !matches!(c.kind(), "getter" | "setter" | "property_delegate")
                        && !is_type(c.kind())
                        && c.start_byte() > target.map_or(0, |t| t.start_byte())
                });
                let sources = self.initial(target, value);
                let typed =
                    target.and_then(|t| children(t).into_iter().find(|c| is_type(c.kind())));
                self.bind(target, &sources, typed, value);
                for accessor in children(node) {
                    if matches!(accessor.kind(), "getter" | "setter" | "property_delegate") {
                        self.visit_children(accessor);
                    }
                }
            }
            "public_field_definition"
            | "field_definition"
            | "container_field"
            | "field_declaration"
            | "property_declaration"
            | "property_signature" => self.member_declaration(node),
            "assignment" if self.dialect == Dialect::Python && in_type_body(node) => {
                self.member_declaration(node);
            }
            "assignment"
            | "assignment_expression"
            | "augmented_assignment"
            | "augmented_assignment_expression"
            | "compound_assignment_expr"
            | "update_statement"
            | "named_expression" => return self.assignment(node),
            "update_expression" | "postfix_unary_expression" | "prefix_unary_expression"
                if has_token(node, "++") || has_token(node, "--") =>
            {
                if let Some(target) = children(node).first() {
                    self.assign(*target, &[], None);
                }
            }
            "return_statement" | "return_expression" => {
                let mut sources = self.visit_children(node);
                self.give_back(&mut sources);
            }
            "for_in_statement" | "for_statement" | "for_expression" | "foreach_statement"
            | "for_range_loop" | "for_numeric_clause" | "for_generic_clause" => {
                return self.scoped(|reader| {
                    reader.loop_head(node);
                    Vec::new()
                });
            }
            "for_in_clause" => self.loop_head(node),
            "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression" => {
                return self.scoped(|reader| {
                    let (clauses, body): (Vec<_>, Vec<_>) = children(node)
                        .into_iter()
                        .partition(|c| matches!(c.kind(), "for_in_clause" | "if_clause"));
                    for clause in clauses {
                        reader.visit(clause);
                    }
                    let mut paths = Vec::new();
                    for part in body {
                        paths.extend(reader.visit(part));
                    }
                    paths
                });
            }
            "match_expression" | "switch_expression" | "when_expression" => {
                let subject = field(node, &["value"]).or_else(|| children(node).first().copied());
                let sources = subject.map(|s| self.visit(s)).unwrap_or_default();
                let mut paths = Vec::new();
                for part in children(node) {
                    if Some(part.id()) == subject.map(|s| s.id()) {
                        continue;
                    }
                    let direct = matches!(part.kind(), "when_entry" | "switch_case");
                    let arms = if direct { vec![part] } else { children(part) };
                    for arm in arms {
                        paths.extend(self.scoped(|reader| {
                            let pattern =
                                child(arm, &["payload"]).or_else(|| field(arm, &["pattern"]));
                            reader.bind(pattern, &sources, None, None);
                            let value = field(arm, &["value", "body"])
                                .or_else(|| children(arm).last().copied());
                            value.map(|v| reader.visit(v)).unwrap_or_default()
                        }));
                    }
                }
                return paths;
            }
            "conditional_expression" if self.dialect == Dialect::Python => {
                let mut paths = Vec::new();
                for (at, part) in children(node).into_iter().enumerate() {
                    let values = self.visit(part);
                    if at != 1 {
                        paths.extend(values);
                    }
                }
                return paths;
            }
            "catch_clause" | "except_clause" => {
                return self.scoped(|reader| {
                    let caught =
                        field(node, &["parameter"]).or_else(|| child(node, &["catch_declaration"]));
                    reader.bind(caught, &[], None, None);
                    for part in children(node) {
                        if Some(part.id()) != caught.map(|c| c.id()) {
                            reader.visit(part);
                        }
                    }
                    Vec::new()
                });
            }
            "as_pattern" => {
                let parts = children(node);
                let sources = parts.first().map(|p| self.visit(*p)).unwrap_or_default();
                self.bind(
                    field(node, &["alias"]),
                    &sources,
                    None,
                    parts.first().copied(),
                );
            }
            "pair" | "field_initializer" | "keyword_argument" => {
                return field(node, &["value"])
                    .map(|v| self.visit(v))
                    .unwrap_or_default();
            }
            "struct_expression" | "struct_initializer" => return self.construction(node),
            "token_tree" => return self.token_tree(node),
            "mod_item" => {
                self.modules += 1;
                self.scoped(|reader| {
                    if let Some(body) = field(node, &["body"]) {
                        reader.visit_children(body);
                    }
                });
                self.modules -= 1;
            }
            "jsx_closing_element" => {}
            "jsx_self_closing_element" | "jsx_opening_element" => return self.element(node),
            "package_header" | "package_declaration" | "file_scoped_namespace_declaration" => {
                self.out.package = children(node).first().map(|n| self.text(*n).to_owned());
            }
            "class_declaration"
            | "class_definition"
            | "class_specifier"
            | "class"
            | "abstract_class_declaration"
            | "struct_specifier"
            | "struct_item"
            | "enum_item"
            | "interface_declaration"
            | "object_declaration"
            | "companion_object"
            | "impl_item"
            | "trait_item"
            | "record_declaration"
            | "struct_declaration"
            | "union_declaration"
            | "enum_declaration" => {
                self.bases(node);
                self.scoped(|reader| {
                    for part in children(node) {
                        if part.kind() == "primary_constructor" {
                            if let Some(list) = child(part, &["class_parameters"]) {
                                reader.parameters(list, false);
                            }
                        } else if part.kind().ends_with("body")
                            || part.kind().ends_with("_list")
                                && !matches!(part.kind(), "argument_list" | "base_list")
                            || matches!(
                                part.kind(),
                                "block"
                                    | "container_field"
                                    | "function_declaration"
                                    | "variable_declaration"
                            )
                        {
                            for member in children(part) {
                                // Zig members sit directly in the container.
                                if self_contained(part.kind()) {
                                    reader.visit(part);
                                    break;
                                }
                                reader.visit(member);
                            }
                        }
                    }
                });
            }
            _ => return self.conditional(node),
        }
        Vec::new()
    }

    fn bases(&mut self, node: Node<'_>) {
        let start = self.offset + node.start_byte();
        let Some(&owner) = self.types.get(&start) else {
            return;
        };
        let mut written = Vec::new();
        written.extend(field(node, &["trait"]));
        let superclasses = field(node, &["superclasses"]);
        written.extend(superclasses.map(children).unwrap_or_default());
        for part in children(node) {
            match part.kind() {
                "base_list" | "base_class_clause" | "trait_bounds" => {
                    written.extend(children(part));
                }
                "class_heritage" | "delegation_specifiers" | "extends_type_clause" => {
                    for clause in children(part) {
                        match clause.kind() {
                            "extends_clause" | "implements_clause" | "delegation_specifier" => {
                                written.extend(children(clause));
                            }
                            _ => written.push(clause),
                        }
                    }
                }
                _ => {}
            }
        }
        for base in written {
            if matches!(
                base.kind(),
                "access_specifier" | "keyword_argument" | "type_arguments" | "lifetime"
            ) {
                continue;
            }
            let base = child(base, &["user_type"]).unwrap_or(base);
            if let Some(name) = type_name(base, self.source) {
                let line = self.line(base);
                self.out.bases.push(Base { owner, name, line });
            }
        }
    }

    /// Anything else forms its value from its parts, except the condition that only
    /// chooses between them.
    fn conditional(&mut self, node: Node<'_>) -> Vec<Path> {
        let conditions: Vec<usize> = ["condition", "guard"]
            .iter()
            .filter_map(|name| node.child_by_field_name(name))
            .map(|n| n.id())
            .collect();
        if conditions.is_empty() {
            return self.visit_children(node);
        }
        self.scoped(|reader| {
            let mut paths = Vec::new();
            let mut tested = Vec::new();
            for part in children(node) {
                if part.kind() == "payload" {
                    // Zig: `if (maybe) |value|`
                    reader.bind(Some(part), &tested, None, None);
                    continue;
                }
                let values = reader.visit(part);
                if conditions.contains(&part.id()) {
                    tested = values;
                } else {
                    paths.extend(values);
                }
            }
            paths
        })
    }

    fn block(&mut self, node: Node<'_>) -> Vec<Path> {
        let parts = children(node);
        let mut last = Vec::new();
        for part in &parts {
            last = self.visit(*part);
        }
        let has_value = match self.dialect {
            Dialect::Rust => parts.last().is_some_and(|tail| {
                !tail.kind().ends_with("_item")
                    && tail.kind() != "let_declaration"
                    && (tail.kind() != "expression_statement" || !has_token(*tail, ";"))
            }),
            // `fun f() = value`
            Dialect::Kotlin => node.kind() == "function_body" && has_token(node, "="),
            _ => false,
        };
        if has_value {
            last
        } else {
            Vec::new()
        }
    }

    fn give_back(&mut self, sources: &mut Vec<Path>) {
        if self.closures == 0 {
            if let Some(function) = self.function {
                let returns = &mut self.out.functions[function].returns;
                returns.append(sources);
                *returns = dedupe(std::mem::take(returns));
            }
        }
    }

    fn callable_declaration(&mut self, node: Node<'_>, ix: Ix) {
        let outer = (self.owner, self.function, self.closures);
        self.owner = Some(ix);
        self.closures = 0;
        self.function = Some(self.out.functions.len());
        let node = match node.kind() {
            "variable_declarator" => field(node, &["value"]).unwrap_or(node),
            "procedure_declaration" => child(node, &["procedure"]).unwrap_or(node),
            _ => node,
        };
        let list = parameter_list(node);
        let returned = field(node, &["return_type", "returns"])
            .or_else(|| match self.dialect {
                Dialect::Zig | Dialect::C | Dialect::Cpp => field(node, &["type"]),
                Dialect::Kotlin | Dialect::Odin => children(node).into_iter().find(|c| {
                    is_type(c.kind()) && list.is_some_and(|l| c.start_byte() > l.start_byte())
                }),
                _ => None,
            })
            .and_then(|typed| type_name(typed, self.source));
        let qualifier = self.qualifier(node);
        self.out.functions.push(Function {
            declaration: ix,
            return_type: returned,
            qualifier,
            ..Function::default()
        });
        self.scoped(|reader| {
            if let Some(list) = list {
                let before = reader.out.slots.len();
                reader.parameters(list, reader.methods[ix as usize]);
                let parameters = (before as Ix..reader.out.slots.len() as Ix).collect();
                let function = reader.function.expect("inside a function");
                reader.out.functions[function].parameters = parameters;
            } else if let Some(single) = field(node, &["parameter"]) {
                // `x => ...`
                reader.parameter(single, &mut 0);
                let function = reader.function.expect("inside a function");
                reader.out.functions[function].parameters = vec![reader.out.slots.len() as Ix - 1];
            }
            if let Some(initializers) = child(node, &["field_initializer_list"]) {
                for initializer in children(initializers) {
                    let parts = children(initializer);
                    if let [name, value, ..] = parts[..] {
                        let sources = reader.visit(value);
                        let path = Path {
                            root: Root::This,
                            rest: vec![reader.name(reader.text(name))],
                        };
                        reader.write(path, sources, value, name);
                    }
                }
            }
            if let Some(body) = body(node) {
                let mut sources = reader.visit(body);
                if is_block(body.kind())
                    && !matches!(reader.dialect, Dialect::Rust | Dialect::Kotlin)
                {
                    sources.clear();
                }
                reader.give_back(&mut sources);
            }
        });
        (self.owner, self.function, self.closures) = outer;
    }

    fn qualifier(&self, node: Node<'_>) -> Option<String> {
        let name = match self.dialect {
            Dialect::Lua => field(node, &["name"])?,
            Dialect::Cpp => {
                let mut current = field(node, &["declarator"])?;
                while !matches!(current.kind(), "qualified_identifier") {
                    current = field(current, &["declarator"]).or_else(|| {
                        child(current, &["function_declarator", "qualified_identifier"])
                    })?;
                }
                current
            }
            _ => return None,
        };
        if !is_member(name.kind()) {
            return None;
        }
        // The innermost qualifier owns the member: `B` in `a::B::c`.
        let mut current = name;
        loop {
            let (object, property) = member_parts(current)?;
            if property.kind() == "qualified_identifier" {
                current = property;
                continue;
            }
            return object.and_then(|object| {
                type_name(object, self.source).or_else(|| Some(self.text(object).to_owned()))
            });
        }
    }

    fn parameters(&mut self, list: Node<'_>, method: bool) {
        let mut position = 0;
        for (at, node) in children(list).into_iter().enumerate() {
            let receiver = node.kind() == "self_parameter"
                || at == 0
                    && method
                    && self.dialect == Dialect::Python
                    && matches!(self.text(node), "self" | "cls");
            if receiver {
                let name = if node.kind() == "self_parameter" {
                    "self"
                } else {
                    self.text(node)
                };
                self.scopes
                    .last_mut()
                    .expect("function scope")
                    .insert(name.to_owned(), Path::of(Root::This));
            } else {
                self.parameter(node, &mut position);
            }
        }
    }

    fn parameter(&mut self, node: Node<'_>, position: &mut u16) {
        if is_type(node.kind()) {
            return;
        }
        let typed = field(node, &["type"])
            .or_else(|| children(node).into_iter().find(|c| is_type(c.kind())));
        let names: Vec<Node<'_>> = if is_identifier(node.kind()) {
            vec![node]
        } else if let Some(pattern) = field(node, &["pattern", "name", "declarator"]) {
            vec![pattern]
        } else {
            // `x, y: int`, `value: String`
            children(node)
                .into_iter()
                .take_while(|c| !is_type(c.kind()))
                .filter(|c| is_identifier(c.kind()) || c.kind().ends_with("pattern"))
                .collect()
        };
        let default = field(node, &["value", "default_value"]);
        if let Some(default) = default {
            self.visit(default);
        }
        for name in names {
            self.slots(
                name,
                &[],
                typed,
                default,
                SlotKind::Parameter,
                Some(*position),
            );
            *position += 1;
        }
    }

    /// Introduces every name in a pattern as a variable formed from `sources`.
    fn bind(
        &mut self,
        pattern: Option<Node<'_>>,
        sources: &[Path],
        typed: Option<Node<'_>>,
        value: Option<Node<'_>>,
    ) {
        if let Some(pattern) = pattern {
            // A Svelte component receives its arguments through `$props()`.
            let props =
                value.is_some_and(|v| is_call(v.kind()) && self.text(v).starts_with("$props("));
            let kind = if props {
                SlotKind::Parameter
            } else {
                SlotKind::Local
            };
            self.slots(pattern, sources, typed, value, kind, None);
        }
    }

    fn slots(
        &mut self,
        pattern: Node<'_>,
        sources: &[Path],
        typed: Option<Node<'_>>,
        value: Option<Node<'_>>,
        kind: SlotKind,
        position: Option<u16>,
    ) {
        let mut names = Vec::new();
        pattern_names(pattern, self.dialect, self.source, 0, &mut names);
        let single = names.len() == 1;
        for name in names {
            let written = self.text(name).to_owned();
            if written.is_empty() || written == "_" {
                continue;
            }
            let slot = Slot {
                kind,
                owner: self.owner,
                declaration: self
                    .by_name
                    .get(&(self.offset + name.start_byte()))
                    .copied(),
                position,
                type_name: typed
                    .filter(|_| single)
                    .and_then(|t| type_name(t, self.source)),
                sources: sources.to_vec(),
                line: self.line(name),
                nested: self.closures > 0,
                text: value.map(|v| snippet(v, self.source)).unwrap_or_default(),
                name: written.clone(),
            };
            let ix = self.out.slots.len() as Ix;
            self.out.slots.push(slot);
            self.scopes
                .last_mut()
                .expect("scope")
                .insert(written, Path::of(Root::Slot(ix)));
        }
    }

    /// A field of a type. It is reached through the receiver, not by its bare name.
    fn member_declaration(&mut self, node: Node<'_>) {
        let name = field(node, &["name", "property", "left", "declarator"]);
        let value = field(node, &["value", "right", "default_value"]);
        let sources = self.initial(name, value);
        for part in children(node) {
            if matches!(
                part.kind(),
                "accessor_list" | "arrow_expression_clause" | "variable_declaration"
            ) {
                self.visit(part);
            }
        }
        // C#, C++, Zig and Kotlin members are also visible by bare name.
        let bare = matches!(self.dialect, Dialect::CSharp | Dialect::Cpp | Dialect::Zig);
        let Some(name) = name.filter(|n| n.kind() != "function_declarator") else {
            return;
        };
        if !bare {
            self.scopes.push(HashMap::new());
        }
        self.bind(Some(name), &sources, field(node, &["type"]), value);
        if !bare {
            self.scopes.pop();
        }
    }

    fn c_declaration(&mut self, node: Node<'_>) {
        let typed = field(node, &["type"]);
        let mut cursor = node.walk();
        let declarators: Vec<_> = node
            .children_by_field_name("declarator", &mut cursor)
            .collect();
        for declarator in declarators {
            match declarator.kind() {
                "init_declarator" => {
                    self.visit(declarator);
                }
                // `Store z(a);` parses as a prototype. Inside a function it constructs.
                "function_declarator" if self.owner.is_some() => {
                    let (Some(name), Some(list), Some(typed)) = (
                        field(declarator, &["declarator"]),
                        field(declarator, &["parameters"]),
                        typed,
                    ) else {
                        continue;
                    };
                    let arguments: Vec<_> = children(list)
                        .into_iter()
                        .map(|p| field(p, &["type"]).unwrap_or(p))
                        .collect();
                    let callee = type_name(typed, self.source)
                        .map_or_else(|| Path::of(Root::This), |name| self.dotted(&name));
                    let call = self.record_call(node, callee, true, &arguments);
                    self.bind(Some(name), &[call], Some(typed), None);
                }
                _ => self.bind(Some(declarator), &[], typed, None),
            }
        }
    }

    fn zig_declaration(&mut self, node: Node<'_>) {
        let parts = children(node);
        if !has_token(node, "const") && !has_token(node, "var") {
            if let [target, .., value] = parts[..] {
                let sources = self.visit(value);
                self.assign(target, &sources, Some(value));
            }
            return;
        }
        let typed = field(node, &["type"]);
        let Some(name) = parts.first().copied() else {
            return;
        };
        let value = parts
            .last()
            .copied()
            .filter(|v| v.id() != name.id() && Some(v.id()) != typed.map(|t| t.id()));
        if self.import_binding(Some(name), value) {
            return;
        }
        let sources = self.initial(Some(name), value);
        self.bind(Some(name), &sources, typed, value);
    }

    /// `a, b = f(), g()` for the grammars that keep both sides in one node.
    fn split_assignment(&mut self, node: Node<'_>) -> Vec<Path> {
        let mut cursor = node.walk();
        let operator = node
            .children(&mut cursor)
            .find(|c| !c.is_named() && matches!(c.kind(), "=" | ":=" | "::" | ":"));
        let Some(operator) = operator else {
            return Vec::new();
        };
        let declares = operator.kind() != "="
            || node
                .parent()
                .is_some_and(|p| p.kind() == "variable_declaration");
        let flat =
            |node: Node<'_>| -> bool { matches!(node.kind(), "variable_list" | "expression_list") };
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut typed = None;
        for part in children(node) {
            if is_type(part.kind()) {
                typed = Some(part);
            } else if part.start_byte() < operator.start_byte() {
                if flat(part) {
                    left.extend(children(part))
                } else {
                    left.push(part)
                }
            } else if flat(part) {
                right.extend(children(part));
            } else {
                right.push(part);
            }
        }
        if let ([name], [value]) = (&left[..], &right[..]) {
            if declares && self.import_binding(Some(*name), Some(*value)) {
                return Vec::new();
            }
        }
        let sources: Vec<Vec<Path>> = right.iter().map(|value| self.visit(*value)).collect();
        for (at, target) in left.iter().enumerate() {
            // One call can fill several names.
            let from = if right.len() == left.len() { at } else { 0 };
            let sources = sources.get(from).cloned().unwrap_or_default();
            let value = right.get(from).copied();
            if declares {
                self.bind(Some(*target), &sources, typed, value);
            } else {
                self.assign(*target, &sources, value);
            }
        }
        sources.concat()
    }

    fn assignment(&mut self, node: Node<'_>) -> Vec<Path> {
        let parts = children(node);
        let Some(left) = field(node, &["left", "name"]).or_else(|| parts.first().copied()) else {
            return Vec::new();
        };
        let right = field(node, &["right", "value"])
            .or_else(|| parts.last().copied().filter(|r| r.id() != left.id()));
        let sources = self.initial(Some(left), right);
        let mut targets = vec![left];
        while let Some(target) = targets.pop() {
            if matches!(
                target.kind(),
                "pattern_list"
                    | "tuple_pattern"
                    | "list_pattern"
                    | "tuple_expression"
                    | "array_pattern"
            ) {
                targets.extend(children(target));
                continue;
            }
            let new_name = self.dialect == Dialect::Python
                && is_identifier(target.kind())
                && matches!(self.lookup(self.text(target)).root, Root::Name(_));
            if new_name {
                self.bind(Some(target), &sources, field(node, &["type"]), right);
            } else {
                self.assign(target, &sources, right);
            }
        }
        sources
    }

    fn assign(&mut self, target: Node<'_>, sources: &[Path], value: Option<Node<'_>>) {
        if let Some(index) = field(target, &["index", "subscript"]) {
            self.visit(index);
        }
        let Some(path) = self.path(target) else {
            self.visit(target);
            return;
        };
        match (&path.root, path.rest.is_empty()) {
            (Root::Slot(ix), true) => {
                let slot = &mut self.out.slots[*ix as usize];
                slot.sources.extend_from_slice(sources);
                let kept = dedupe(std::mem::take(&mut slot.sources));
                self.out.slots[*ix as usize].sources = kept;
                // Changing a file's variable from inside a function is an effect.
                if self.owner.is_some() && self.out.slots[*ix as usize].owner.is_none() {
                    self.write(path, sources.to_vec(), value.unwrap_or(target), target);
                }
            }
            _ => self.write(path, sources.to_vec(), value.unwrap_or(target), target),
        }
    }

    fn write(&mut self, path: Path, sources: Vec<Path>, value: Node<'_>, at: Node<'_>) {
        self.out.writes.push(Write {
            access: Access {
                owner: self.owner,
                path,
                line: self.line(at),
            },
            sources,
            text: snippet(value, self.source),
        });
    }

    fn note_read(&mut self, path: &Path, node: Node<'_>) {
        if matches!(path.root, Root::Slot(_) | Root::Call(_)) && path.rest.is_empty() {
            // Closing over a file-level value is still a read of it.
            let outside = matches!(path.root, Root::Slot(ix)
                if self.owner.is_some() && self.out.slots[ix as usize].owner.is_none());
            if !outside {
                return;
            }
        }
        let line = self.line(node);
        self.out.reads.push(Access {
            owner: self.owner,
            path: path.clone(),
            line,
        });
    }

    fn loop_head(&mut self, node: Node<'_>) {
        let parts = children(node);
        let clause = child(node, &["for_generic_clause", "for_numeric_clause"]);
        if let Some(clause) = clause {
            // Lua keeps the head in a clause; it must bind in this scope.
            self.loop_head(clause);
        }
        let payload = child(node, &["payload"]);
        if self.dialect == Dialect::Odin && field(node, &["initializer", "condition"]).is_none() {
            // `for value, index in items`
            let body = field(node, &["consequence"]);
            let mut head: Vec<_> = parts
                .iter()
                .copied()
                .filter(|p| Some(p.id()) != body.map(|b| b.id()))
                .collect();
            if let Some(iterated) = head.pop() {
                let sources = self.visit(iterated);
                for name in head {
                    self.bind(Some(name), &sources, None, Some(iterated));
                }
            }
            if let Some(body) = body {
                self.visit(body);
            }
            return;
        }
        let pattern = child(
            node,
            &[
                "variable_list",
                "variable_declaration",
                "multi_variable_declaration",
            ],
        )
        .or_else(|| field(node, &["left", "pattern", "declarator", "name"]))
        .or(payload);
        let body = field(node, &["body"]);
        if clause.is_none() {
            if let Some(pattern) = pattern {
                let iterated = field(node, &["right", "value", "start"]).or_else(|| {
                    parts.iter().copied().find(|p| {
                        p.id() != pattern.id()
                            && Some(p.id()) != body.map(|b| b.id())
                            && !is_type(p.kind())
                    })
                });
                let sources = iterated.map(|i| self.visit(i)).unwrap_or_default();
                self.bind(Some(pattern), &sources, None, iterated);
                for part in parts {
                    if part.id() != pattern.id() && Some(part.id()) != iterated.map(|i| i.id()) {
                        self.visit(part);
                    }
                }
                return;
            }
        }
        for part in parts {
            if Some(part.id()) != clause.map(|c| c.id()) {
                self.visit(part);
            }
        }
    }

    fn closure(&mut self, node: Node<'_>) -> Vec<Path> {
        self.closures += 1;
        let feed: Vec<Path> = self.feed.take().into_iter().collect();
        let paths = self.scoped(|reader| {
            let list = parameter_list(node).or_else(|| child(node, &["lambda_parameters"]));
            if let Some(list) = list {
                if is_identifier(list.kind()) || children(list).is_empty() {
                    reader.closure_parameter(list, &feed);
                }
                for parameter in children(list) {
                    reader.closure_parameter(parameter, &feed);
                }
            } else if let Some(single) = field(node, &["parameters", "parameter"]) {
                reader.closure_parameter(single, &feed);
            }
            let is_list = |n: &Node<'_>| Some(n.id()) != list.map(|l| l.id());
            match body(node) {
                Some(body) => reader.visit(body),
                None => {
                    let mut last = Vec::new();
                    for part in children(node).into_iter().filter(is_list) {
                        last = reader.visit(part);
                    }
                    last
                }
            }
        });
        self.closures -= 1;
        paths
    }

    fn closure_parameter(&mut self, node: Node<'_>, feed: &[Path]) {
        if is_type(node.kind()) {
            return;
        }
        let name = if is_identifier(node.kind()) || node.kind() == "implicit_parameter" {
            node
        } else {
            field(node, &["pattern", "name", "declarator"])
                .or_else(|| children(node).into_iter().find(|c| is_identifier(c.kind())))
                .unwrap_or(node)
        };
        self.bind(Some(name), feed, field(node, &["type"]), None);
    }

    fn member(&mut self, node: Node<'_>) -> Vec<Path> {
        // Odin reads `store.save(x)` as a member whose property is the call.
        if self.dialect == Dialect::Odin {
            if let [object, call] = children(node)[..] {
                if call.kind() == "call_expression" {
                    if let (Some(mut callee), Some(name)) =
                        (self.path(object), field(call, &["function"]))
                    {
                        callee.rest.push(self.name(self.text(name)));
                        let arguments = argument_nodes(call, self.dialect);
                        return vec![self.record_call(call, callee, false, &arguments)];
                    }
                }
            }
        }
        match self.path(node) {
            Some(path) => {
                self.note_read(&path, node);
                vec![path]
            }
            None => self.visit_children(node),
        }
    }

    /// The reference a node spells, visiting calls inside it on the way.
    fn path(&mut self, node: Node<'_>) -> Option<Path> {
        if self.depth >= MAX_DEPTH {
            self.out.truncated = true;
            return None;
        }
        self.depth += 1;
        let path = self.path_kind(node);
        self.depth -= 1;
        path
    }

    fn path_kind(&mut self, node: Node<'_>) -> Option<Path> {
        let kind = node.kind();
        if is_receiver(kind) {
            return Some(Path::of(receiver(kind)));
        }
        if is_identifier(kind) || matches!(kind, "crate" | "builtin_identifier" | "relative_import")
        {
            return Some(self.lookup(self.text(node)));
        }
        if is_member(kind) {
            let (object, property) = member_parts(node)?;
            let mut path = match object {
                Some(object) => self.path(object)?,
                // `this.x` in C#, `.x` in Zig initialisers
                None => Path::of(Root::This),
            };
            if is_member(property.kind()) {
                let inner = self.path(property)?;
                if let Root::Name(name) = inner.root {
                    path.rest.push(name);
                }
                path.rest.extend(inner.rest);
            } else if property.kind() == "template_type" || property.kind() == "generic_name" {
                path.rest
                    .push(self.name(&type_name(property, self.source)?));
            } else {
                path.rest.push(self.name(self.text(property)));
            }
            return (path.rest.len() <= 8).then_some(path);
        }
        if is_call(kind) {
            return self.call(node).into_iter().next();
        }
        match kind {
            "generic_function"
            | "template_function"
            | "generic_name"
            | "parenthesized_expression"
            | "reference_expression"
            | "pointer_expression"
            | "unary_expression"
            | "await_expression"
            | "try_expression"
            | "non_null_expression"
            | "as_expression"
            | "satisfies_expression"
            | "subscript"
            | "subscript_expression"
            | "index_expression"
            | "element_access_expression"
            | "bracket_index_expression"
            | "indexing_expression"
            | "postfix_expression"
            | "navigation_suffix"
            | "type_cast_expression"
            | "cast_expression"
            | "generic_type" => {
                let inner = field(
                    node,
                    &[
                        "function",
                        "value",
                        "argument",
                        "object",
                        "expression",
                        "table",
                        "type",
                        "name",
                    ],
                )
                .filter(|n| kind == "generic_type" || !is_type(n.kind()))
                .or_else(|| children(node).into_iter().find(|n| !is_type(n.kind())))?;
                self.path(inner)
            }
            _ => None,
        }
    }

    fn call(&mut self, node: Node<'_>) -> Vec<Path> {
        let constructs = matches!(
            node.kind(),
            "new_expression" | "object_creation_expression" | "constructor_invocation"
        );
        let callee_node = field(node, &["function", "constructor", "macro", "name", "type"])
            .or_else(|| children(node).into_iter().next());
        let Some(callee_node) = callee_node else {
            return Vec::new();
        };
        // Kotlin `f(x) { ... }`: the lambda is the last argument of `f`.
        if self.dialect == Dialect::Kotlin && callee_node.kind() == "call_expression" {
            let result = self.call(callee_node);
            for lambda in children(node).into_iter().skip(1) {
                let argument = self.argument(lambda);
                if let Some(Path {
                    root: Root::Call(ix),
                    ..
                }) = result.first()
                {
                    self.out.calls[*ix as usize].arguments.push(argument);
                }
            }
            return result;
        }
        let callee = if constructs && !is_member(callee_node.kind()) {
            type_name(callee_node, self.source).map(|name| self.dotted(&name))
        } else {
            self.path(callee_node)
        };
        let callee = callee.unwrap_or_else(|| {
            // An immediately called closure or computed callee: keep its effects.
            let sources = self.visit(callee_node);
            sources
                .into_iter()
                .next()
                .unwrap_or_else(|| Path::of(Root::Name("".into())))
        });
        let arguments = argument_nodes(node, self.dialect);
        let passed = self.passed_on(&callee);
        let result = self.record_call(node, callee, constructs, &arguments);
        let Root::Call(ix) = result.root else {
            return vec![result];
        };
        let call = &mut self.out.calls[ix as usize];
        match passed {
            Some(Passed::Receiver(receiver)) if call.arguments.is_empty() => {
                call.passes = true;
                vec![receiver]
            }
            Some(Passed::Argument) if call.arguments.len() == 1 => {
                call.passes = true;
                call.arguments[0].sources.clone()
            }
            _ => vec![result],
        }
    }

    /// Wrappers that change how a Rust value is held, not what it is.
    fn passed_on(&self, callee: &Path) -> Option<Passed> {
        if self.dialect != Dialect::Rust {
            return None;
        }
        match (&callee.root, &callee.rest[..]) {
            (Root::Name(name), []) if matches!(&**name, "Some" | "Ok" | "Err") => {
                Some(Passed::Argument)
            }
            (Root::Name(name), [new])
                if &**new == "new" && matches!(&**name, "Box" | "Arc" | "Rc") =>
            {
                Some(Passed::Argument)
            }
            (_, [before @ .., last]) if RUST_PASSING.contains(&&**last) => {
                Some(Passed::Receiver(Path {
                    root: callee.root.clone(),
                    rest: before.to_vec(),
                }))
            }
            _ => None,
        }
    }

    fn record_call(
        &mut self,
        node: Node<'_>,
        callee: Path,
        constructs: bool,
        arguments: &[Node<'_>],
    ) -> Path {
        let feed = (!constructs && !callee.rest.is_empty()).then(|| {
            let mut receiver = callee.clone();
            receiver.rest.pop();
            receiver
        });
        let arguments = arguments
            .iter()
            .map(|argument| {
                self.feed = feed.clone();
                self.argument(*argument)
            })
            .collect();
        self.feed = None;
        self.push_call(node, callee, constructs, arguments)
    }

    fn push_call(
        &mut self,
        node: Node<'_>,
        callee: Path,
        constructs: bool,
        arguments: Vec<Argument>,
    ) -> Path {
        let ix = self.out.calls.len() as Ix;
        let line = self.line(node);
        self.out.calls.push(Call {
            owner: self.owner,
            callee,
            constructs,
            passes: false,
            arguments,
            line,
        });
        Path::of(Root::Call(ix))
    }

    fn argument(&mut self, node: Node<'_>) -> Argument {
        let mut name = None;
        let mut value = node;
        match node.kind() {
            "keyword_argument" => {
                name = field(node, &["name"]).map(|n| self.text(n).to_owned());
                value = field(node, &["value"]).unwrap_or(node);
            }
            "argument" | "value_argument" => {
                let parts = children(node);
                if parts.len() > 1 && (has_token(node, "=") || field(node, &["name"]).is_some()) {
                    name = parts.first().map(|n| self.text(*n).to_owned());
                }
                value = parts.last().copied().unwrap_or(node);
            }
            _ => {}
        }
        if value.kind() == "token_tree" {
            return Argument {
                name,
                sources: self.token_tree(value),
                text: snippet(value, self.source),
            };
        }
        Argument {
            name,
            sources: self.visit(value),
            text: snippet(value, self.source),
        }
    }

    /// `Store { path, open: true }`: a construction with named arguments.
    fn construction(&mut self, node: Node<'_>) -> Vec<Path> {
        let named = field(node, &["name"]).or_else(|| children(node).first().copied());
        let callee = named
            .and_then(|n| {
                self.path(n)
                    .or_else(|| type_name(n, self.source).map(|t| self.dotted(&t)))
            })
            .unwrap_or_else(|| Path::of(Root::This));
        let list = field(node, &["body"]).or_else(|| child(node, &["initializer_list"]));
        let mut arguments = Vec::new();
        for entry in list.map(children).unwrap_or_default() {
            let parts = children(entry);
            let value = field(entry, &["value", "right"]).or_else(|| parts.last().copied());
            let Some(value) = value else { continue };
            let label = field(entry, &["field", "left"]).unwrap_or(value);
            arguments.push(Argument {
                name: Some(self.text(label).trim_start_matches('.').to_owned()),
                sources: self.visit(value),
                text: snippet(value, self.source),
            });
        }
        vec![self.push_call(node, callee, true, arguments)]
    }

    /// `<Panel title={name} />` calls a component with named arguments.
    fn element(&mut self, node: Node<'_>) -> Vec<Path> {
        let mut arguments = Vec::new();
        for attribute in children(node) {
            let parts = children(attribute);
            if attribute.kind() != "jsx_attribute" {
                if attribute.kind() == "jsx_expression" {
                    self.visit(attribute);
                }
                continue;
            }
            let (Some(name), Some(value)) = (parts.first(), parts.get(1)) else {
                continue;
            };
            arguments.push(Argument {
                name: Some(self.text(*name).to_owned()),
                sources: self.visit(*value),
                text: unbraced(snippet(*value, self.source)),
            });
        }
        let component = field(node, &["name"]).filter(|name| {
            is_member(name.kind()) || self.text(*name).starts_with(char::is_uppercase)
        });
        match component.and_then(|name| self.path(name)) {
            Some(callee) => vec![self.push_call(node, callee, true, arguments)],
            // A plain element still carries the values shown in it.
            None => dedupe(arguments.into_iter().flat_map(|a| a.sources).collect()),
        }
    }

    /// Rust macro input is tokens, not expressions. Names and call shapes are still
    /// readable, and most logging and assertion code lives there.
    fn token_tree(&mut self, node: Node<'_>) -> Vec<Path> {
        let mut cursor = node.walk();
        let tokens: Vec<_> = node.children(&mut cursor).collect();
        let mut paths = Vec::new();
        let mut at = 0;
        while at < tokens.len() {
            let token = tokens[at];
            at += 1;
            if token.kind() == "token_tree" {
                paths.extend(self.token_tree(token));
                continue;
            }
            if !(is_identifier(token.kind()) || is_receiver(token.kind())) {
                continue;
            }
            let Some(mut path) = self.path(token) else {
                continue;
            };
            while at + 1 < tokens.len()
                && matches!(tokens[at].kind(), "." | "::")
                && is_identifier(tokens[at + 1].kind())
                && path.rest.len() < 8
            {
                path.rest.push(self.name(self.text(tokens[at + 1])));
                at += 2;
            }
            let called = tokens.get(at).is_some_and(|next| {
                next.kind() == "token_tree" && self.text(*next).starts_with('(')
            });
            if called {
                let written = tokens[at];
                at += 1;
                let sources = self.token_tree(written);
                let arguments = if children(written).is_empty() {
                    Vec::new()
                } else {
                    vec![Argument {
                        name: None,
                        sources,
                        text: unbraced(snippet(written, self.source)),
                    }]
                };
                paths.push(self.push_call(token, path, false, arguments));
            } else if !matches!(path.root, Root::Name(_)) || !path.rest.is_empty() {
                self.note_read(&path, token);
                paths.push(path);
            }
        }
        paths
    }
}

enum Passed {
    Receiver(Path),
    Argument,
}

const RUST_PASSING: &[&str] = &[
    "as_deref",
    "as_mut",
    "as_ref",
    "as_slice",
    "as_str",
    "borrow",
    "borrow_mut",
    "clone",
    "cloned",
    "collect",
    "copied",
    "into",
    "into_iter",
    "iter",
    "iter_mut",
    "rev",
    "to_owned",
    "to_string",
    "to_vec",
    "unwrap",
    "unwrap_or_default",
];

/// `{name}` in a template is the value `name`.
fn unbraced(text: String) -> String {
    match text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
        Some(inner) => inner.trim().to_owned(),
        None => text,
    }
}

fn is_type_kind(kind: &DeclarationKind) -> bool {
    matches!(
        kind,
        DeclarationKind::Class
            | DeclarationKind::Struct
            | DeclarationKind::Enum
            | DeclarationKind::Interface
            | DeclarationKind::Trait
            | DeclarationKind::Implementation
    )
}

/// `super` is a name the linker resolves through the declared base types.
fn receiver(kind: &str) -> Root {
    match kind {
        "super" | "super_expression" | "base_expression" => Root::Name("super".into()),
        _ => Root::This,
    }
}

fn self_contained(kind: &str) -> bool {
    matches!(
        kind,
        "container_field" | "function_declaration" | "variable_declaration"
    )
}

fn in_type_body(node: Node<'_>) -> bool {
    node.parent()
        .and_then(|p| {
            if p.kind() == "expression_statement" {
                p.parent()
            } else {
                Some(p)
            }
        })
        .and_then(|p| p.parent())
        .is_some_and(|p| p.kind() == "class_definition")
}

fn body(node: Node<'_>) -> Option<Node<'_>> {
    field(node, &["body"]).or_else(|| {
        child(
            node,
            &[
                "function_body",
                "block",
                "compound_statement",
                "arrow_expression_clause",
            ],
        )
    })
}

fn argument_nodes<'a>(call: Node<'a>, dialect: Dialect) -> Vec<Node<'a>> {
    if dialect == Dialect::Odin {
        let mut cursor = call.walk();
        return call
            .children_by_field_name("argument", &mut cursor)
            .filter(|n| n.is_named())
            .collect();
    }
    if dialect == Dialect::Zig {
        return children(call).into_iter().skip(1).collect();
    }
    let list = field(call, &["arguments"]).or_else(|| {
        child(
            call,
            &[
                "value_arguments",
                "argument_list",
                "arguments",
                "token_tree",
            ],
        )
    });
    match list {
        Some(list) if list.kind() == "token_tree" => vec![list],
        Some(list) => {
            let mut arguments = children(list);
            arguments.extend(child(call, &["annotated_lambda"]));
            arguments
        }
        // Kotlin `f { ... }`, Lua `f "x"`
        None => children(call).into_iter().skip(1).collect(),
    }
}

/// Names a pattern introduces, leaving out types, keys and default values.
fn pattern_names<'a>(
    node: Node<'a>,
    dialect: Dialect,
    source: &str,
    depth: usize,
    out: &mut Vec<Node<'a>>,
) {
    if depth > 24 || out.len() > 64 || is_literal(node.kind()) {
        return;
    }
    let kind = node.kind();
    if is_identifier(kind) || kind == "implicit_parameter" {
        // A capitalised lone name in a Rust pattern is a variant or constant.
        if dialect != Dialect::Rust || !text(node, source).starts_with(char::is_uppercase) {
            out.push(node);
        }
        return;
    }
    if is_type(kind) || is_member(kind) || is_call(kind) {
        return;
    }
    if let Some(inner) = match kind {
        "pair_pattern" | "keyword_pattern" => field(node, &["value"]),
        "assignment_pattern" | "object_assignment_pattern" => field(node, &["left"]),
        "init_declarator" | "pointer_declarator" | "array_declarator" => {
            field(node, &["declarator"])
        }
        "field_pattern" => field(node, &["pattern"]).or_else(|| field(node, &["name"])),
        _ => None,
    } {
        return pattern_names(inner, dialect, source, depth + 1, out);
    }
    let skipped = [
        node.child_by_field_name("type").map(|n| n.id()),
        node.child_by_field_name("condition").map(|n| n.id()),
    ];
    for part in children(node) {
        if !skipped.contains(&Some(part.id())) {
            pattern_names(part, dialect, source, depth + 1, out);
        }
    }
}

fn dedupe(paths: Vec<Path>) -> Vec<Path> {
    const MAX: usize = 32;
    let mut kept: Vec<Path> = Vec::with_capacity(paths.len().min(MAX));
    for path in paths {
        if kept.len() < MAX && !kept.contains(&path) {
            kept.push(path);
        }
    }
    kept
}
