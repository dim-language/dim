//! Read only direct children of the program and of named types. Never search function bodies.
use super::symbols::{Fields, File, Shape, Signature, Ty};
use tree_sitter::{Node, Parser};

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk())
        .filter(|c| !c.is_extra())
        .collect()
}

fn has(node: Node<'_>, kind: &str) -> bool {
    node.children(&mut node.walk()).any(|child| child.kind() == kind)
}

struct Source<'a>(&'a str);

impl Source<'_> {
    fn text(&self, node: Node<'_>) -> &str {
        &self.0[node.byte_range()]
    }

    fn argument<'t>(&self, node: Node<'t>, expected: &str) -> Option<Node<'t>> {
        if node.kind() != "generic_type" || self.text(node.child_by_field_name("name")?) != expected {
            return None;
        }
        let args = children(node.child_by_field_name("type_arguments")?);
        if let [arg] = args.as_slice() { Some(*arg) } else { None }
    }

    fn annotation(&self, node: Node<'_>) -> Ty {
        node.child_by_field_name("type").map_or(Ty::Unknown, |n| self.ty(n, 0))
    }

    fn ty(&self, node: Node<'_>, depth: usize) -> Ty {
        if depth > 64 {
            return Ty::Unknown;
        }
        let inner = |child| self.ty(child, depth + 1);
        match node.kind() {
            "type_annotation" | "parenthesized_type" | "readonly_type" => {
                children(node).first().copied().map_or(Ty::Unknown, inner)
            }
            "predefined_type" => match self.text(node) {
                "number" => Ty::Number,
                "boolean" => Ty::Primitive("bool"),
                "string" => Ty::Primitive("string"),
                "void" => Ty::Void,
                _ => Ty::Unknown,
            },
            "type_identifier" => Ty::Named(self.text(node).into()),
            "array_type" => children(node)
                .first()
                .map_or(Ty::Unknown, |n| Ty::List(Box::new(inner(*n)))),
            "generic_type"
                if node
                    .child_by_field_name("name")
                    .is_some_and(|n| self.text(n) == "Record") =>
            {
                let Some(args) = node.child_by_field_name("type_arguments") else {
                    return Ty::Unknown;
                };
                match children(args).as_slice() {
                    [key, value] => Ty::Map(Box::new(inner(*key)), Box::new(inner(*value))),
                    _ => Ty::Unknown,
                }
            }
            "generic_type" => self
                .argument(node, "Array")
                .or_else(|| self.argument(node, "ReadonlyArray"))
                .map_or(Ty::Unknown, |n| Ty::List(Box::new(inner(n)))),
            "union_type" => {
                let parts = children(node);
                let [a, b] = parts.as_slice() else { return Ty::Unknown };
                let nullish = |n| matches!(self.text(n), "null" | "undefined");
                if nullish(*a) {
                    inner(*b).optional()
                } else if nullish(*b) {
                    inner(*a).optional()
                } else {
                    Ty::Unknown
                }
            }
            _ => Ty::Unknown,
        }
    }

    fn function(&self, node: Node<'_>) -> Shape {
        let Some(args) = node.child_by_field_name("parameters") else {
            return Shape::Unknown;
        };
        if node.child_by_field_name("type_parameters").is_some()
            || has(node, "*")
            || has(node, "?")
            || has(node, "get")
            || has(node, "set")
        {
            return Shape::Unknown;
        }
        let mut params = Vec::new();
        for arg in children(args) {
            if let Some(p) = arg.child_by_field_name("pattern") {
                if p.kind() == "rest_pattern" {
                    return Shape::Unknown;
                }
                if self.text(p) == "this" {
                    continue;
                }
            }
            let t = self.annotation(arg);
            params.push(if arg.kind() == "optional_parameter" {
                t.optional()
            } else {
                t
            });
        }
        let result = node
            .child_by_field_name("return_type")
            .and_then(|n| children(n).first().copied());
        let promise = result.and_then(|n| self.argument(n, "Promise"));
        // Interface and ambient signatures cannot contain an async keyword.
        let is_async = has(node, "async") || (node.child_by_field_name("body").is_none() && promise.is_some());
        let returns = if is_async { promise } else { result }.map_or(Ty::Unknown, |n| self.ty(n, 0));
        Shape::Call(Signature {
            params,
            returns,
            is_async,
            is_static: has(node, "static"),
        })
    }

    fn members(&self, file: &mut File, owner: &str, node: Node<'_>, body: Node<'_>) -> Fields {
        let mut fields = Fields::default();
        for clause in children(node) {
            match clause.kind() {
                "extends_type_clause" => fields.incomplete = true,
                "class_heritage" => {
                    for part in children(clause) {
                        if part.kind() == "implements_clause" {
                            for ty in children(part) {
                                if ty.kind() == "type_identifier" {
                                    file.implementations
                                        .entry(owner.into())
                                        .or_default()
                                        .insert(self.text(ty).into());
                                }
                            }
                        } else {
                            fields.incomplete = true;
                        }
                    }
                }
                _ => {}
            }
        }
        for member in children(body) {
            let Some(id) = member.child_by_field_name("name") else {
                continue;
            };
            if !matches!(id.kind(), "property_identifier" | "string") {
                fields.incomplete = true;
                continue;
            }
            let key = self.text(id).trim_matches(['\'', '"']);
            let line = id.start_position().row + 1;
            match member.kind() {
                "method_definition" | "method_signature" | "abstract_method_signature" => {
                    if key == "constructor" {
                        if let Some(args) = member.child_by_field_name("parameters") {
                            for arg in children(args) {
                                if (has(arg, "accessibility_modifier") || has(arg, "readonly"))
                                    && let Some(p) = arg.child_by_field_name("pattern")
                                {
                                    fields.insert(self.text(p).into(), self.property(arg));
                                }
                            }
                        }
                    } else {
                        file.add(format!("{owner}.{key}"), line, self.function(member));
                    }
                }
                "public_field_definition" | "property_signature" => {
                    if !has(member, "static") {
                        fields.insert(key.into(), self.property(member));
                    }
                    if let Some(arrow) = member
                        .child_by_field_name("value")
                        .filter(|v| v.kind() == "arrow_function")
                    {
                        let mut shape = self.function(arrow);
                        if let Shape::Call(sig) = &mut shape {
                            sig.is_static = has(member, "static");
                        }
                        file.add(format!("{owner}.{key}"), line, shape);
                    }
                }
                _ => {}
            }
        }
        if fields.incomplete {
            file.incomplete_owners.insert(owner.into());
        }
        fields
    }

    fn property(&self, node: Node<'_>) -> Ty {
        let t = self.annotation(node);
        if has(node, "?") || node.kind() == "optional_parameter" {
            t.optional()
        } else {
            t
        }
    }

    fn declaration(&self, file: &mut File, node: Node<'_>) {
        match node.kind() {
            "export_statement" => {
                if let Some(decl) = node.child_by_field_name("declaration") {
                    self.declaration(file, decl);
                } else if node.child_by_field_name("source").is_some() || has(node, "export_clause") {
                    file.incomplete = true;
                }
                return;
            }
            "internal_module" | "module" => {
                file.incomplete = true;
                return;
            }
            "expression_statement" if has(node, "internal_module") => {
                file.incomplete = true;
                return;
            }
            "ambient_declaration" | "lexical_declaration" | "variable_declaration" => {
                for decl in children(node) {
                    self.declaration(file, decl);
                }
                return;
            }
            _ => {}
        }
        let Some(id) = node.child_by_field_name("name") else {
            return;
        };
        let name = self.text(id);
        let shape = match node.kind() {
            "function_declaration" | "function_signature" => self.function(node),
            "variable_declarator" => node
                .child_by_field_name("value")
                .filter(|n| matches!(n.kind(), "arrow_function" | "function_expression"))
                .map_or(Shape::Unknown, |n| self.function(n)),
            "interface_declaration" | "class_declaration" | "abstract_class_declaration" | "type_alias_declaration" => {
                let body = node
                    .child_by_field_name("body")
                    .or_else(|| node.child_by_field_name("value"));
                match body {
                    Some(b) if node.child_by_field_name("type_parameters").is_none() => match b.kind() {
                        "object_type" => Shape::Object(self.members(file, name, node, b)),
                        "interface_body" => Shape::Interface(self.members(file, name, node, b)),
                        "class_body" => Shape::Class(self.members(file, name, node, b)),
                        _ => Shape::Unknown,
                    },
                    _ => Shape::Unknown,
                }
            }
            "generator_function_declaration" => Shape::Unknown,
            _ => return,
        };
        file.add(name.into(), id.start_position().row + 1, shape);
    }
}

pub(super) fn parse(text: &str, tsx: bool) -> Result<File, &'static str> {
    let mut parser = Parser::new();
    let language = if tsx {
        tree_sitter_typescript::LANGUAGE_TSX
    } else {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT
    };
    parser
        .set_language(&language.into())
        .map_err(|_| "could not load TypeScript grammar")?;
    let tree = parser
        .parse(text, None)
        .filter(|t| !t.root_node().has_error())
        .ok_or("could not parse TypeScript source")?;
    let mut file = File::default();
    let source = Source(text);
    for node in children(tree.root_node()) {
        source.declaration(&mut file, node);
    }
    Ok(file)
}
