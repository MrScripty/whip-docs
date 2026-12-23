//! Reads what a file depends on, in each language's own spelling.

use tree_sitter::Node;

use super::shape::*;
use super::walk::Reader;
use super::{Import, ImportedName};
use crate::syntax::Dialect;

impl Reader<'_> {
    /// Records an import statement. Returns false when the node is something else.
    pub(super) fn import(&mut self, node: Node<'_>) -> bool {
        let line = self.line(node);
        let mut import = Import {
            line,
            nesting: self.modules,
            ..Import::default()
        };
        match node.kind() {
            "import_statement" | "export_statement" if self.is_script() => {
                let Some(from) = field(node, &["source"]) else {
                    if has_token(node, "default") {
                        self.out.default_export = field(node, &["declaration", "value"])
                            .map(|exported| field(exported, &["name"]).unwrap_or(exported))
                            .filter(|name| is_identifier(name.kind()))
                            .map(|name| self.text(name).to_owned());
                    }
                    return false;
                };
                import.module = self.unquoted(from);
                import.reexport = node.kind() == "export_statement";
                import.wildcard = import.reexport && has_token(node, "*");
                self.script_names(node, &mut import);
            }
            "import_statement" if self.dialect == Dialect::Python => {
                for name in children(node) {
                    let (module, alias) = self.aliased(name);
                    // `import a.b` is used as `a.b.name`; the last part stands for the module.
                    let alias = alias.or_else(|| module.rsplit('.').next().map(str::to_owned));
                    self.out.imports.push(Import {
                        module,
                        alias,
                        line,
                        ..Import::default()
                    });
                }
                return true;
            }
            "import_from_statement" => {
                let Some(module) = field(node, &["module_name"]) else {
                    return true;
                };
                import.module = self.text(module).to_owned();
                import.wildcard = child(node, &["wildcard_import"]).is_some();
                for name in children(node) {
                    if name.id() != module.id() && name.kind() != "wildcard_import" {
                        let (original, local) = self.aliased(name);
                        import.names.push(ImportedName {
                            local: local.unwrap_or_else(|| original.clone()),
                            original,
                        });
                    }
                }
            }
            "use_declaration" => {
                if let Some(argument) = field(node, &["argument"]) {
                    let reexport = child(node, &["visibility_modifier"]).is_some();
                    self.use_tree(argument, Vec::new(), reexport, line, 0);
                }
                return true;
            }
            "import" if self.dialect == Dialect::Kotlin => {
                let parts = children(node);
                let written = parts
                    .first()
                    .map(|n| self.text(*n).to_owned())
                    .unwrap_or_default();
                if has_token(node, "*") || self.text(node).trim_end().ends_with('*') {
                    import.module = written;
                    import.wildcard = true;
                } else {
                    let (module, name) = written.rsplit_once('.').unwrap_or(("", &written));
                    let local = parts.get(1).map_or(name, |n| self.text(*n));
                    import.names.push(ImportedName {
                        original: name.to_owned(),
                        local: local.to_owned(),
                    });
                    import.module = module.to_owned();
                }
            }
            "import_declaration" if self.dialect == Dialect::Odin => {
                let Some(path) = child(node, &["string"]) else {
                    return true;
                };
                import.module = self.unquoted(path);
                import.alias = field(node, &["alias"])
                    .map(|n| self.text(n).to_owned())
                    .or_else(|| import.module.rsplit(['/', ':']).next().map(str::to_owned));
            }
            "using_directive" => {
                let parts = children(node);
                let written = parts.last().map(|n| self.text(*n)).unwrap_or_default();
                match field(node, &["name"]) {
                    Some(alias) => {
                        let (module, name) = written.rsplit_once('.').unwrap_or(("", written));
                        import.module = module.to_owned();
                        import.names.push(ImportedName {
                            original: name.to_owned(),
                            local: self.text(alias).to_owned(),
                        });
                    }
                    None => {
                        import.module = written.to_owned();
                        import.wildcard = true;
                    }
                }
            }
            "preproc_include" => {
                let Some(path) = field(node, &["path"]) else {
                    return true;
                };
                import.module = self.text(path).trim_matches(['"', '<', '>']).to_owned();
                import.wildcard = true;
                import.reexport = true;
            }
            _ => return false,
        }
        self.out.imports.push(import);
        true
    }

    /// `const store = require("store")`, `const Store = @import("store.zig").Store`.
    pub(super) fn import_binding(
        &mut self,
        name: Option<Node<'_>>,
        value: Option<Node<'_>>,
    ) -> bool {
        let (Some(name), Some(value)) = (name, value) else {
            return false;
        };
        let mut call = value;
        let mut members = Vec::new();
        while is_member(call.kind()) {
            let Some((Some(object), property)) = member_parts(call) else {
                return false;
            };
            members.push(self.text(property).to_owned());
            call = object;
        }
        if !matches!(
            call.kind(),
            "call_expression" | "function_call" | "builtin_function"
        ) {
            return false;
        }
        let callee = children(call).first().map(|n| self.text(*n));
        if !matches!(callee, Some("require" | "@import")) {
            return false;
        }
        let argument = child(call, &["arguments"]).and_then(|a| children(a).into_iter().next());
        let Some(argument) = argument.filter(|a| a.kind() == "string") else {
            return false;
        };
        let mut import = Import {
            module: self.unquoted(argument),
            line: self.line(value),
            ..Import::default()
        };
        if is_identifier(name.kind()) {
            let local = self.text(name).to_owned();
            self.hide(&local);
            match members.pop() {
                Some(original) => import.names.push(ImportedName { original, local }),
                None => import.alias = Some(local),
            }
        } else {
            for part in children(name) {
                let original = field(part, &["key", "left"]).unwrap_or(part);
                let local = field(part, &["value"]).unwrap_or(original);
                let local = self.text(local).to_owned();
                self.hide(&local);
                import.names.push(ImportedName {
                    original: self.text(original).to_owned(),
                    local,
                });
            }
        }
        self.out.imports.push(import);
        true
    }

    fn is_script(&self) -> bool {
        matches!(
            self.dialect,
            Dialect::TypeScript | Dialect::Tsx | Dialect::JavaScript | Dialect::Jsx
        )
    }

    fn unquoted(&self, node: Node<'_>) -> String {
        self.text(node).trim_matches(['"', '\'', '`']).to_owned()
    }

    fn aliased(&self, node: Node<'_>) -> (String, Option<String>) {
        match field(node, &["alias"]) {
            Some(alias) => {
                let name = field(node, &["name"]).unwrap_or(node);
                (
                    self.text(name).to_owned(),
                    Some(self.text(alias).to_owned()),
                )
            }
            None => (self.text(node).to_owned(), None),
        }
    }

    fn script_names(&self, node: Node<'_>, import: &mut Import) {
        let mut pending = children(node);
        while let Some(part) = pending.pop() {
            match part.kind() {
                "import_specifier" | "export_specifier" => {
                    let (original, local) = self.aliased(part);
                    import.names.push(ImportedName {
                        local: local.unwrap_or_else(|| original.clone()),
                        original,
                    });
                }
                "namespace_import" | "namespace_export" => {
                    import.alias = children(part).first().map(|n| self.text(*n).to_owned());
                }
                // The default export has no name of its own.
                "identifier" => import.names.push(ImportedName {
                    original: "default".to_owned(),
                    local: self.text(part).to_owned(),
                }),
                "import_clause" | "named_imports" | "export_clause" => {
                    pending.extend(children(part));
                }
                _ => {}
            }
        }
    }

    fn use_tree(
        &mut self,
        node: Node<'_>,
        prefix: Vec<String>,
        reexport: bool,
        line: u32,
        depth: usize,
    ) {
        if depth > 32 {
            return;
        }
        let segments = |reader: &Self, node: Node<'_>| -> Vec<String> {
            reader
                .text(node)
                .split("::")
                .map(|part| part.trim().to_owned())
                .filter(|part| !part.is_empty())
                .collect()
        };
        let joined = |mut path: Vec<String>, more: Vec<String>| {
            path.extend(more);
            path
        };
        let single = |reader: &mut Self, mut path: Vec<String>, alias: Option<String>| {
            // `use a::b::{self}` names b.
            if path.last().is_some_and(|last| last == "self") && path.len() > 1 {
                path.pop();
            }
            let Some(name) = path.pop() else { return };
            reader.out.imports.push(Import {
                module: path.join("::"),
                names: vec![ImportedName {
                    local: alias.unwrap_or_else(|| name.clone()),
                    original: name,
                }],
                reexport,
                nesting: reader.modules,
                line,
                ..Import::default()
            });
        };
        match node.kind() {
            "scoped_use_list" => {
                let base = field(node, &["path"]).map_or_else(Vec::new, |p| segments(self, p));
                let base = joined(prefix, base);
                if let Some(list) = field(node, &["list"]) {
                    self.use_tree(list, base, reexport, line, depth + 1);
                }
            }
            "use_list" => {
                for item in children(node) {
                    self.use_tree(item, prefix.clone(), reexport, line, depth + 1);
                }
            }
            "use_as_clause" => {
                let path = field(node, &["path"]).map_or_else(Vec::new, |p| segments(self, p));
                let alias = field(node, &["alias"]).map(|a| self.text(a).to_owned());
                single(self, joined(prefix, path), alias);
            }
            "use_wildcard" => {
                let path = children(node)
                    .first()
                    .map_or_else(Vec::new, |p| segments(self, *p));
                self.out.imports.push(Import {
                    module: joined(prefix, path).join("::"),
                    wildcard: true,
                    reexport,
                    nesting: self.modules,
                    line,
                    ..Import::default()
                });
            }
            _ => {
                let path = segments(self, node);
                single(self, joined(prefix, path), None);
            }
        }
    }
}
