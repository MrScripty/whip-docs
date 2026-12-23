//! Small questions about syntax nodes, answered the same way for every dialect.

use tree_sitter::Node;

pub fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| !child.is_extra())
        .collect()
}

pub fn child<'a>(node: Node<'a>, kinds: &[&str]) -> Option<Node<'a>> {
    children(node)
        .into_iter()
        .find(|child| kinds.contains(&child.kind()))
}

pub fn field<'a>(node: Node<'a>, names: &[&str]) -> Option<Node<'a>> {
    names
        .iter()
        .find_map(|name| node.child_by_field_name(name))
        .filter(|child| child.is_named())
}

pub fn has_token(node: Node<'_>, token: &str) -> bool {
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .any(|child| child.kind() == token);
    found
}

pub fn text<'a>(node: Node<'_>, source: &'a str) -> &'a str {
    source.get(node.byte_range()).unwrap_or_default()
}

/// One readable line, bounded; used only on screen and never persisted.
pub fn snippet(node: Node<'_>, source: &str) -> String {
    const MAX: usize = 72;
    let written = text(node, source);
    let mut out = String::new();
    for word in written.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > MAX {
            return out.chars().take(MAX - 1).chain(['…']).collect();
        }
    }
    out
}

pub fn is_identifier(kind: &str) -> bool {
    matches!(
        kind,
        "identifier"
            | "simple_identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
            | "field_identifier"
            | "property_identifier"
            | "type_identifier"
            | "namespace_identifier"
    )
}

pub fn is_receiver(kind: &str) -> bool {
    matches!(
        kind,
        "self" | "this" | "this_expression" | "super" | "super_expression" | "base_expression"
    )
}

pub fn is_member(kind: &str) -> bool {
    matches!(
        kind,
        "member_expression"
            | "field_expression"
            | "attribute"
            | "dot_index_expression"
            | "method_index_expression"
            | "navigation_expression"
            | "member_access_expression"
            | "scoped_identifier"
            | "qualified_identifier"
            | "qualified_name"
            | "scoped_type_identifier"
    )
}

/// The object and property of a member expression.
pub fn member_parts<'a>(node: Node<'a>) -> Option<(Option<Node<'a>>, Node<'a>)> {
    let named = children(node);
    let property = field(
        node,
        &["property", "field", "attribute", "method", "member", "name"],
    )
    .or_else(|| named.last().copied())?;
    let object = field(
        node,
        &[
            "object",
            "value",
            "table",
            "argument",
            "expression",
            "path",
            "scope",
            "qualifier",
        ],
    )
    .or_else(|| {
        named
            .first()
            .copied()
            .filter(|first| first.id() != property.id())
    });
    Some((object, property))
}

pub fn is_call(kind: &str) -> bool {
    matches!(
        kind,
        "call"
            | "call_expression"
            | "function_call"
            | "invocation_expression"
            | "macro_invocation"
            | "new_expression"
            | "object_creation_expression"
            | "constructor_invocation"
    )
}

pub fn is_closure(kind: &str) -> bool {
    matches!(
        kind,
        "arrow_function"
            | "function_expression"
            | "generator_function"
            | "closure_expression"
            | "lambda"
            | "lambda_expression"
            | "lambda_literal"
            | "function_definition"
            | "anonymous_function"
            | "anonymous_method_expression"
            | "procedure"
    )
}

pub fn is_block(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "statement_block"
            | "compound_statement"
            | "function_body"
            | "block_expression"
            | "control_structure_body"
            | "unsafe_block"
            | "async_block"
    )
}

/// Type syntax names types, not values. The syntax inventory already records it.
pub fn is_type(kind: &str) -> bool {
    kind.ends_with("_type")
        || matches!(
            kind,
            "type"
                | "type_annotation"
                | "type_arguments"
                | "type_parameters"
                | "type_descriptor"
                | "type_specifier"
                | "placeholder_type_specifier"
                | "template_argument_list"
                | "type_argument_list"
                | "type_constraint"
                | "where_clause"
                | "modifier"
                | "modifiers"
                | "accessibility_modifier"
                | "attribute_item"
                | "attribute_list"
                | "decorator"
                | "visibility_modifier"
                | "lifetime"
                | "extern_modifier"
        )
}

pub fn is_literal(kind: &str) -> bool {
    matches!(
        kind,
        "number"
            | "integer"
            | "float"
            | "true"
            | "false"
            | "null"
            | "none"
            | "nil"
            | "undefined"
            | "boolean"
            | "regex"
            | "raw_string_literal"
    ) || (kind.ends_with("_literal")
        && !matches!(
            kind,
            "string_literal"
                | "lambda_literal"
                | "interpolated_string_literal"
                | "compound_literal"
                | "object_literal"
                | "composite_literal"
        ))
}

pub const PARAMETER_LISTS: &[&str] = &[
    "parameters",
    "formal_parameters",
    "parameter_list",
    "function_value_parameters",
    "closure_parameters",
    "lambda_parameters",
];

/// The parameter list of a callable, found without entering its body.
pub fn parameter_list(node: Node<'_>) -> Option<Node<'_>> {
    let mut level = vec![node];
    for _ in 0..7 {
        let mut next = Vec::new();
        for node in level {
            for child in children(node) {
                if PARAMETER_LISTS.contains(&child.kind()) {
                    return Some(child);
                }
                if !is_block(child.kind()) && !is_type(child.kind()) && child.kind() != "arguments"
                {
                    next.push(child);
                }
            }
        }
        level = next;
    }
    None
}

/// The type a written type names, with its path joined by dots: `store.Store` for
/// `&mut store::Store<T>`. Wrappers that behave like their content are looked through.
pub fn type_name(node: Node<'_>, source: &str) -> Option<String> {
    let mut current = node;
    for _ in 0..12 {
        if matches!(current.kind(), "tuple_type" | "function_type") {
            return None;
        }
        if matches!(
            current.kind(),
            "primitive_type" | "predefined_type" | "builtin_type" | "sized_type_specifier"
        ) {
            return Some(text(current, source).to_owned());
        }
        if is_identifier(current.kind()) {
            let name = text(current, source);
            return (!name.is_empty()).then(|| name.to_owned());
        }
        if matches!(
            current.kind(),
            "scoped_type_identifier" | "qualified_identifier" | "qualified_name" | "attribute"
        ) {
            let parts: Vec<&str> = text(current, source)
                .split('<')
                .next()?
                .split(['.', ':'])
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
            let plain = |part: &&str| part.chars().all(|c| c.is_alphanumeric() || c == '_');
            return (!parts.is_empty() && parts.iter().all(plain)).then(|| parts.join("."));
        }
        if matches!(current.kind(), "generic_type" | "generic_name") {
            let base = field(current, &["type", "name"])
                .or_else(|| children(current).into_iter().next())?;
            // Smart pointers and optionals behave like the value they hold.
            let transparent = matches!(
                text(base, source),
                "Arc"
                    | "Rc"
                    | "Box"
                    | "Option"
                    | "Mutex"
                    | "RwLock"
                    | "Promise"
                    | "Optional"
                    | "Readonly"
                    | "Partial"
            );
            let inner = transparent
                .then(|| {
                    field(current, &["type_arguments"])
                        .or_else(|| child(current, &["type_arguments", "type_argument_list"]))
                })
                .flatten()
                .and_then(|arguments| children(arguments).into_iter().next());
            current = inner.unwrap_or(base);
            continue;
        }
        current = field(current, &["type", "ok", "name"]).or_else(|| {
            children(current).into_iter().find(|child| {
                !matches!(
                    child.kind(),
                    "lifetime" | "mutable_specifier" | "type_qualifier" | "reference_modifier"
                )
            })
        })?;
    }
    None
}
