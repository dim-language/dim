//! File-local declarations shared by the Rust and TypeScript readers.
use super::{report, rust, typescript};
use dim::model::{CodeForm, Element, Field, Model, ModelIndex, Param, Returns, TypeRef};
use std::{
    collections::{HashMap, HashSet},
    fmt, fs,
    path::{Path, PathBuf},
};

pub(super) enum Ty {
    Unknown,
    Void,
    Primitive(&'static str),
    Number,
    Named(String),
    Optional(Box<Ty>),
    List(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::Void => f.write_str("void"),
            Ty::Unknown => f.write_str("unknown"),
            Ty::Number => f.write_str("number"),
            Ty::Primitive(s) => f.write_str(s),
            Ty::Named(s) => f.write_str(s),
            Ty::Optional(inner) => write!(f, "{inner}?"),
            Ty::List(inner) => write!(f, "{inner}[]"),
            Ty::Map(k, v) => write!(f, "map<{k}, {v}>"),
        }
    }
}

impl Ty {
    fn modeled(index: &ModelIndex<'_>, ty: &TypeRef) -> Self {
        match ty {
            TypeRef::Primitive(p) if matches!(p.as_str(), "int" | "float" | "string" | "bool") => {
                Self::Primitive(p.as_str())
            }
            TypeRef::Ref(id) => index
                .node(id)
                .map_or(Self::Unknown, |e| Self::Named(name(e).to_owned())),
            TypeRef::Map(m) => Self::Map(
                Box::new(Self::modeled(index, &m.key)),
                Box::new(Self::modeled(index, &m.value)),
            ),
            TypeRef::List(inner) => Self::List(Box::new(Self::modeled(index, inner))),
            TypeRef::Optional(inner) => Self::Optional(Box::new(Self::modeled(index, inner))),
            _ => Self::Unknown,
        }
    }

    fn compatible(&self, actual: &Self) -> Option<bool> {
        use Ty::*;
        match (self, actual) {
            (Unknown, _) | (_, Unknown) => None,
            (List(a), List(b)) | (Optional(a), Optional(b)) => a.compatible(b),
            (Map(k, v), Map(a, b)) => match (k.compatible(a), v.compatible(b)) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            },
            (Named(a), Named(b)) => Some(a == b),
            (Primitive(_), Named(_)) => None, // Could be an alias.
            (Primitive(a), Primitive(b)) => Some(a == b),
            (Primitive(a), Number) => Some(matches!(*a, "int" | "float")),
            (Void, Void) => Some(true),
            _ => Some(false),
        }
    }

    pub fn optional(self) -> Self {
        if matches!(self, Self::Optional(_)) {
            self
        } else {
            Self::Optional(Box::new(self))
        }
    }
}

pub(super) struct Signature {
    pub params: Vec<Ty>,
    pub returns: Ty,
    pub is_async: bool,
    pub is_static: bool,
}

#[derive(Default)]
pub(super) struct Fields {
    pub types: HashMap<String, Ty>,
    pub incomplete: bool,
}

impl Fields {
    pub fn insert(&mut self, name: String, ty: Ty) {
        self.types.entry(name).and_modify(|t| *t = Ty::Unknown).or_insert(ty);
    }
}

pub(super) enum Shape {
    Call(Signature),
    Struct(Fields),
    Class(Fields),
    Trait,
    Interface(Fields),
    Object(Fields),
    Unknown,
}

pub(super) struct Declaration {
    pub line: usize,
    pub shape: Shape,
}

#[derive(Default)]
pub(super) struct File {
    // Method keys include the owner. Keep duplicates to detect overloads and cfg alternatives.
    declarations: HashMap<String, Vec<Declaration>>,
    pub incomplete: bool,
    pub implementations: HashMap<String, HashSet<String>>,
    pub incomplete_owners: HashSet<String>,
}

impl File {
    pub fn add(&mut self, name: String, line: usize, shape: Shape) {
        self.declarations
            .entry(name)
            .or_default()
            .push(Declaration { line, shape });
    }
}

fn name(element: &Element) -> &str {
    let label = match element {
        Element::Code(c) if matches!(c.form, CodeForm::Function(_) | CodeForm::Method(_)) => {
            element.name().strip_suffix("()")
        }
        _ => Some(element.name()),
    };
    label
        .filter(|s| {
            let mut chars = s.chars();
            chars
                .next()
                .is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '$'))
                && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
        })
        .unwrap_or_else(|| element.id().rsplit('.').next().unwrap())
}

pub struct Symbols<'a> {
    model: &'a Model,
    index: ModelIndex<'a>,
    files: HashMap<PathBuf, Result<File, &'static str>>,
}

fn parse(path: &Path) -> Result<File, &'static str> {
    let ext = path.extension().and_then(|s| s.to_str());
    if !matches!(ext, Some("rs" | "ts" | "tsx" | "mts" | "cts")) {
        return Err("expected a Rust or TypeScript source file");
    }
    let text = fs::read_to_string(path).map_err(|_| "unreadable source")?;
    if ext == Some("rs") {
        rust::parse(&text)
    } else {
        typescript::parse(&text, ext == Some("tsx"))
    }
}

impl<'a> Symbols<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            index: ModelIndex::new(model),
            files: HashMap::new(),
        }
    }

    pub fn check(&mut self, element: &Element, path: &Path, line: Option<u32>, errors: &mut super::Report) {
        let Element::Code(code) = element else { return };
        let mut key = name(element).to_owned();
        let mut owner = None;
        let kind = match &code.form {
            CodeForm::Function(_) => "top-level fn",
            CodeForm::Method(_) => {
                let Some(parent) = element.parent().and_then(|id| self.index.node(id)) else {
                    return;
                };
                owner = Some(name(parent));
                key = format!("{}.{key}", name(parent));
                "method"
            }
            CodeForm::Class(_) | CodeForm::Record(_) | CodeForm::Interface(_) => code.form.as_str(),
            _ => {
                return report(
                    self.model,
                    element,
                    &path.display().to_string(),
                    "unknown: unsupported code declaration",
                    errors,
                );
            }
        };
        let at = path.display().to_string();
        let mut issue = |msg: &str| report(self.model, element, &at, msg, errors);
        let file = match self.files.entry(path.to_owned()).or_insert_with(|| parse(path)) {
            Ok(file) => file,
            Err(reason) => return issue(&format!("unknown: {reason}")),
        };
        if owner.is_some_and(|o| {
            file.declarations
                .get(o)
                .is_some_and(|d| d.len() != 1 || matches!(d[0].shape, Shape::Unknown))
        }) {
            return issue("unknown: ambiguous or unsupported method owner");
        }
        let decl = match file.declarations.get(&key).map(Vec::as_slice) {
            Some([decl]) if !matches!(decl.shape, Shape::Unknown) => decl,
            Some([_]) => return issue(&format!("unknown: conditional or unsupported declaration for {key}")),
            Some(_) => return issue("unknown: multiple matching declarations"),
            None if file.incomplete || owner.is_some_and(|o| file.incomplete_owners.contains(o)) => {
                return issue(&format!("unknown: cannot resolve {kind} {key}"));
            }
            None => return issue(&format!("missing {kind} {key}")),
        };
        let at = format!("{at}:{}", decl.line);
        let mut issue = |msg: &str| report(self.model, element, &at, msg, errors);
        if let Some(n) = line.filter(|n| *n as usize != decl.line) {
            issue(&format!("{kind} {key} moved from line {n}"));
        }
        let (expected, actual) = match (&code.form, &decl.shape) {
            (CodeForm::Function(f), Shape::Call(actual)) => (
                Contract {
                    params: &f.params,
                    returns: f.returns.as_ref(),
                    is_async: f.is_async,
                    is_static: false,
                    throws: !f.throws.is_empty(),
                },
                actual,
            ),
            (CodeForm::Method(m), Shape::Call(actual)) => (
                Contract {
                    params: &m.params,
                    returns: m.returns.as_ref(),
                    is_async: m.is_async,
                    is_static: m.is_static,
                    throws: !m.throws.is_empty(),
                },
                actual,
            ),
            (CodeForm::Record(r), Shape::Struct(fields) | Shape::Object(fields) | Shape::Interface(fields)) => {
                return check_fields(&self.index, &r.fields, fields, issue);
            }
            (CodeForm::Class(c), Shape::Struct(fields) | Shape::Class(fields)) => {
                for relation in &self.model.relations {
                    if relation.op == dim::model::Op::Implements
                        && relation.from == element.id()
                        && let Some(target) = self.index.node(&relation.to)
                        && !file
                            .implementations
                            .get(&key)
                            .is_some_and(|set| set.contains(name(target)))
                    {
                        issue(&format!(
                            "unknown: no explicit implementation of {} for {key} in this file",
                            name(target)
                        ));
                    }
                }
                return check_fields(&self.index, &c.fields, fields, issue);
            }
            (CodeForm::Interface(_), Shape::Trait | Shape::Interface(_)) => return,
            _ => return issue(&format!("incompatible declaration for {kind} {key}")),
        };
        expected.check(&self.index, actual, &format!("{kind} {key}"), issue);
    }
}

struct Contract<'a> {
    params: &'a [Param],
    returns: Option<&'a Returns>,
    is_async: bool,
    is_static: bool,
    throws: bool,
}

impl Contract<'_> {
    fn check(&self, index: &ModelIndex<'_>, actual: &Signature, label: &str, mut issue: impl FnMut(&str)) {
        let mut differences = Vec::new();
        let mut unknown = self.throws;
        if self.is_static != actual.is_static {
            differences.push("static modifier".into());
        }
        if self.is_async != actual.is_async {
            differences.push("async modifier".into());
        }
        if self.params.len() != actual.params.len() {
            differences.push(format!(
                "parameter count (expected {}, got {})",
                self.params.len(),
                actual.params.len()
            ));
        }
        for (i, (param, got)) in self.params.iter().zip(&actual.params).enumerate() {
            let expected = Ty::modeled(index, &param.ty);
            match expected.compatible(got) {
                Some(false) => differences.push(format!(
                    "parameter {} ({}): expected {expected}, got {got}",
                    i + 1,
                    param.id
                )),
                None => unknown = true,
                _ => {}
            }
        }
        let expected = match self.returns {
            Some(ret) => Ty::modeled(index, &ret.ty),
            None if self.throws => Ty::Unknown,
            None => Ty::Void,
        };
        match expected.compatible(&actual.returns) {
            Some(false) => differences.push(format!("return type: expected {expected}, got {}", actual.returns)),
            None => unknown = true,
            _ => {}
        }
        if !differences.is_empty() {
            issue(&format!(
                "incompatible signature for {label}: {}",
                differences.join(", ")
            ));
        } else if unknown {
            issue("unknown: unsupported signature types or throws");
        }
    }
}

fn check_fields(index: &ModelIndex<'_>, expected: &[Field], actual: &Fields, mut issue: impl FnMut(&str)) {
    for field in expected {
        let id = &field.id;
        let Some(got) = actual.types.get(id) else {
            if actual.incomplete {
                issue(&format!("unknown: cannot resolve field {id}"));
            } else {
                issue(&format!("missing field {id}"));
            }
            continue;
        };
        let expected = Ty::modeled(index, &field.ty);
        match expected.compatible(got) {
            Some(false) => issue(&format!("incompatible field {id}: expected {expected}, got {got}")),
            None => issue(&format!("unknown: type of field {id}")),
            _ => {}
        }
    }
}
