use crate::diag::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Person,
    System,
    Container,
    Component,
    Code,
}

impl Kind {
    pub fn from_keyword(s: &str) -> Option<Kind> {
        Some(match s {
            "person" => Kind::Person,
            "system" => Kind::System,
            "container" => Kind::Container,
            "component" => Kind::Component,
            "code" => Kind::Code,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Person => "person",
            Kind::System => "system",
            Kind::Container => "container",
            Kind::Component => "component",
            Kind::Code => "code",
        }
    }
}

/// Keyword yang dicadangkan untuk versi berikutnya (SPEC §3.5).
pub const FUTURE_KEYWORDS: &[&str] = &["import", "extend", "amends", "remove", "flow", "this"];

pub fn is_reserved(s: &str) -> bool {
    Kind::from_keyword(s).is_some() || FUTURE_KEYWORDS.contains(&s)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub absolute: bool,
    pub segments: Vec<Ident>,
    pub span: Span,
}

impl Path {
    /// Path seperti ditulis di sumber, mis. `::shop.db`.
    pub fn display(&self) -> String {
        let joined = self
            .segments
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        if self.absolute { format!("::{joined}") } else { joined }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrLit {
    pub value: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(StrLit),
    Ident(Ident),
}

impl Value {
    pub fn span(&self) -> Span {
        match self {
            Value::Str(s) => s.span,
            Value::Ident(i) => i.span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub key: Ident,
    pub values: Vec<Value>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    pub kind: Kind,
    pub id: Ident,
    pub name: Option<StrLit>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub id: Option<Ident>,
    pub from: Path,
    pub to: Path,
    pub label: Option<StrLit>,
    /// Isi blok relasi. Parser menerima statement apa pun; validasi menolak selain atribut (E034).
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Element(Element),
    Relation(Relation),
    Attribute(Attribute),
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Element(e) => e.span,
            Stmt::Relation(r) => r.span,
            Stmt::Attribute(a) => a.span,
        }
    }
}
