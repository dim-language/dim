//! Compare modeled wire shapes, keeping conjunctions and alternatives distinct.
use super::{Check, resolve};
use dim::model::{CodeForm, Element, Field, TypeRef};
use serde_json::Value;
use std::collections::BTreeSet;

type Branch<'a> = Vec<&'a Value>;

// Cross-product is bounded to keep nested combinations and cyclic references finite.
fn conjunction<'a>(left: Vec<Branch<'a>>, right: &[Branch<'a>]) -> Option<Vec<Branch<'a>>> {
    if left.len().checked_mul(right.len())? > 64 {
        return None;
    }
    let mut result = Vec::new();
    for a in left {
        for b in right {
            if a.len() + b.len() > 128 {
                return None;
            }
            result.push(a.iter().chain(b).copied().collect());
        }
    }
    Some(result)
}

fn expand<'a>(doc: &'a Value, node: &'a Value, depth: usize, budget: &mut usize) -> Option<Vec<Branch<'a>>> {
    if depth >= 32 || *budget == 0 || !node.is_object() {
        return None;
    }
    *budget -= 1;
    if [
        "not",
        "if",
        "dependentSchemas",
        "patternProperties",
        "unevaluatedProperties",
        "$dynamicRef",
    ]
    .iter()
    .any(|k| node.get(k).is_some())
    {
        return None;
    }
    let mut branches = vec![vec![node]];
    if let Some(target) = node.get("$ref") {
        let pointer = target.as_str()?.strip_prefix('#')?;
        if !pointer.starts_with('/') || pointer.contains('%') {
            return None;
        }
        let referenced = expand(doc, doc.pointer(pointer)?, depth + 1, budget)?;
        if doc["openapi"].as_str()?.starts_with("3.0.") {
            return Some(referenced);
        }
        branches = conjunction(branches, &referenced)?;
    }
    for name in ["allOf", "oneOf", "anyOf"] {
        let Some(items) = node.get(name) else { continue };
        let items = items.as_array()?;
        if items.is_empty() {
            return None;
        }
        let mut alternatives = Vec::new();
        for child in items {
            let parts = expand(doc, child, depth + 1, budget)?;
            if name == "allOf" {
                branches = conjunction(branches, &parts)?;
            } else {
                alternatives.extend(parts);
                if alternatives.len() > 64 {
                    return None;
                }
            }
        }
        if name != "allOf" {
            branches = conjunction(branches, &alternatives)?
        }
    }
    Some(branches)
}

fn types<'a>(parts: &[&'a Value]) -> Option<BTreeSet<&'a str>> {
    let mut result: Option<BTreeSet<&str>> = None;
    for part in parts {
        let mut ts = match &part["type"] {
            Value::String(t) => BTreeSet::from([t.as_str()]),
            Value::Array(a) => a.iter().map(Value::as_str).collect::<Option<_>>()?,
            Value::Null if part.get("const") == Some(&Value::Null) => BTreeSet::from(["null"]),
            Value::Null
                if part["enum"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty() && v.iter().all(Value::is_string)) =>
            {
                BTreeSet::from(["string"])
            }
            Value::Null if part["properties"].is_object() => BTreeSet::from(["object"]),
            Value::Null if part.get("items").is_some() => BTreeSet::from(["array"]),
            Value::Null => continue,
            _ => return None,
        };
        if part["nullable"] == true {
            ts.insert("null");
        }
        result = Some(match result {
            None => ts,
            Some(prev) => prev.intersection(&ts).copied().collect(),
        });
    }
    result.filter(|ts| !ts.is_empty())
}

fn primitive_format(name: &str) -> &'static [&'static str] {
    match name {
        "uuid" => &["uuid"],
        "url" => &["uri", "url"],
        "date" => &["date"],
        "datetime" => &["date-time"],
        "duration" => &["duration"],
        "bytes" => &["byte", "binary", "base64"],
        _ => &[],
    }
}

impl<'a> Check<'a> {
    fn form(&self, id: &str) -> Option<&'a CodeForm> {
        let Element::Code(code) = self.model.element(id)? else {
            return None;
        };
        Some(&code.form)
    }

    // Flatten aliases, Dim unions and repeated throws for the same HTTP status.
    fn choices<'t>(&self, ty: &'t TypeRef, depth: usize, out: &mut Vec<&'t TypeRef>, optional: &mut bool) -> Option<()>
    where
        'a: 't,
    {
        if depth >= 32 || out.len() >= 64 {
            return None;
        }
        match ty {
            TypeRef::Optional(inner) => {
                *optional = true;
                self.choices(inner, depth + 1, out, optional)?;
            }
            TypeRef::Ref(id) => match self.form(id)? {
                CodeForm::Alias(alias) => self.choices(&alias.ty, depth + 1, out, optional)?,
                CodeForm::Union(union) => {
                    for variant in &union.variants {
                        self.choices(variant.ty.as_ref()?, depth + 1, out, optional)?;
                    }
                }
                _ => out.push(ty),
            },
            _ => out.push(ty),
        }
        Some(())
    }

    pub(super) fn schema(&mut self, label: &str, expected: &[&TypeRef], schema: &Value, required: bool, depth: usize) {
        if depth >= 32 {
            return self.unknown(label);
        }
        let mut choices = Vec::new();
        let mut optional = false;
        for ty in expected {
            if self.choices(ty, 0, &mut choices, &mut optional).is_none() {
                return self.unknown(label);
            }
        }
        let Some(branches) = expand(self.doc, schema, 0, &mut self.remaining) else {
            return self.unknown(label);
        };
        let mut nullable = false;
        let mut matched = vec![false; choices.len()];
        let mut uncertain = false;
        for branch in &branches {
            let Some(mut actual) = types(branch) else {
                return self.unknown(label);
            };
            nullable |= actual.remove("null");
            for kind in actual {
                // Every wire alternative needs a model match and vice versa.
                let start = self.problems.len();
                let mut best = None;
                let mut found = false;
                for (index, ty) in choices.iter().enumerate() {
                    if self.remaining == 0 {
                        return self.unknown(label);
                    }
                    self.remaining -= 1;
                    self.branch(label, ty, kind, branch, depth);
                    let differences = self.problems.split_off(start);
                    if differences.is_empty() {
                        found = true;
                        matched[index] = true;
                    } else if best.is_none() || differences.iter().all(|s| s.starts_with("unknown:")) {
                        best = Some(differences);
                    }
                }
                if !found {
                    uncertain = true;
                    self.problems
                        .extend(best.unwrap_or_else(|| vec![format!("unknown: schema of {label}")]));
                }
            }
        }
        if !uncertain && matched.contains(&false) {
            self.problems.push(format!("missing modeled alternative for {label}"));
        }
        if !optional && nullable {
            self.problems
                .push(format!("incompatible {label}: unexpectedly nullable"));
        }
        if !optional && !required {
            self.problems
                .push(format!("incompatible {label}: expected required, got optional"));
        } else if optional && required && !nullable {
            self.problems.push(format!(
                "incompatible {label}: expected optional or nullable, got required"
            ));
        }
    }

    fn branch(&mut self, label: &str, ty: &TypeRef, actual: &str, parts: &[&Value], depth: usize) {
        let want = match ty {
            TypeRef::Primitive(p) => match p.as_str() {
                "int" => "integer",
                "float" | "decimal" => "number",
                "bool" => "boolean",
                _ => "string",
            },
            TypeRef::List(_) => "array",
            TypeRef::Map(_) => "object",
            TypeRef::Ref(id) => match self.form(id) {
                Some(CodeForm::Enum(_)) => "string",
                Some(CodeForm::Class(_) | CodeForm::Record(_)) => "object",
                _ => return self.unknown(label),
            },
            _ => return self.unknown(label),
        };
        if want != actual {
            self.problems
                .push(format!("incompatible {label}: expected {want}, got {actual}"));
            return;
        }
        match ty {
            TypeRef::Primitive(p) => {
                let formats = primitive_format(p.as_str());
                if !formats.is_empty() {
                    let Some(format) = parts.iter().find_map(|s| s["format"].as_str()) else {
                        return self.unknown(&format!("{label} format ({})", p.as_str()));
                    };
                    if !formats.contains(&format) {
                        self.problems.push(format!(
                            "incompatible {label} format: expected {}, got {format}",
                            formats[0]
                        ));
                    }
                }
            }
            TypeRef::Ref(id) => match self.form(id) {
                Some(CodeForm::Record(r)) => self.fields(label, &r.fields, parts, depth),
                Some(CodeForm::Class(c)) => self.fields(label, &c.fields, parts, depth),
                Some(CodeForm::Enum(e)) => {
                    let Some(values) = parts.iter().find_map(|s| s["enum"].as_array()) else {
                        return self.unknown(label);
                    };
                    let names: BTreeSet<_> = e.variants.iter().map(|v| v.id.as_str()).collect();
                    let got: BTreeSet<_> = values.iter().filter_map(Value::as_str).collect();
                    if names != got {
                        self.problems
                            .push(format!("incompatible {label}: enum variants differ"));
                    }
                }
                _ => self.unknown(label),
            },
            TypeRef::List(inner) => self.nested(
                &format!("{label}[]"),
                inner,
                parts.iter().filter_map(|s| s.get("items")),
                depth,
            ),
            TypeRef::Map(map) => {
                if !matches!(&map.key,TypeRef::Primitive(k) if k.as_str()=="string") {
                    self.unknown(&format!("{label} key"));
                }
                self.nested(
                    &format!("{label} value"),
                    &map.value,
                    parts.iter().filter_map(|s| s.get("additionalProperties")),
                    depth,
                );
            }
            _ => self.unknown(label),
        }
    }

    fn nested<'b>(&mut self, label: &str, ty: &TypeRef, mut schemas: impl Iterator<Item = &'b Value>, depth: usize) {
        let Some(schema) = schemas.next() else {
            return self.unknown(label);
        };
        if schemas.any(|s| s != schema) {
            return self.unknown(label);
        }
        self.schema(label, &[ty], schema, true, depth + 1);
    }

    fn fields(&mut self, label: &str, fields: &[Field], parts: &[&Value], depth: usize) {
        let required: BTreeSet<_> = parts
            .iter()
            .filter_map(|s| s["required"].as_array())
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let properties = |id: &str| parts.iter().filter_map(|s| s["properties"].get(id)).collect::<Vec<_>>();
        let ignored = if self.request { "readOnly" } else { "writeOnly" };
        if self.request {
            for name in &required {
                if fields.iter().any(|f| f.id == *name) {
                    continue;
                }
                let props = properties(name);
                if props.iter().any(|p| resolve(self.doc, p).is_none()) {
                    self.unknown(&format!("{label}.{name}"));
                } else if !props
                    .iter()
                    .any(|p| resolve(self.doc, p).is_some_and(|s| s[ignored] == true))
                {
                    self.problems.push(format!("unexpected required {label}.{name}"));
                }
            }
        }
        for field in fields {
            if self.remaining == 0 {
                return self.unknown(label);
            }
            let at = format!("{label}.{}", field.id);
            let props = properties(&field.id);
            let Some(schema) = props.first() else {
                self.problems.push(format!("missing {at}"));
                continue;
            };
            if props
                .iter()
                .any(|p| resolve(self.doc, p).is_some_and(|s| s[ignored] == true))
            {
                continue;
            }
            let present = required.contains(field.id.as_str());
            if props.len() == 1 {
                self.schema(&at, &[&field.ty], schema, present, depth + 1);
            } else {
                self.schema(
                    &at,
                    &[&field.ty],
                    &serde_json::json!({"allOf":props}),
                    present,
                    depth + 1,
                );
            }
        }
    }
}
