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

/// Keyword pembuka statement selain jenis elemen (SPEC §3.5).
pub const STATEMENT_KEYWORDS: &[&str] = &["import", "amends", "extend", "remove", "flow"];
/// Keyword yang dicadangkan untuk versi berikutnya.
pub const FUTURE_KEYWORDS: &[&str] = &["this"];

pub fn is_reserved(s: &str) -> bool {
    Kind::from_keyword(s).is_some() || STATEMENT_KEYWORDS.contains(&s) || FUTURE_KEYWORDS.contains(&s)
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
pub struct IntLit {
    pub value: u32,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(StrLit),
    Ident(Ident),
    Int(IntLit),
}

impl Value {
    pub fn span(&self) -> Span {
        match self {
            Value::Str(s) => s.span,
            Value::Ident(i) => i.span,
            Value::Int(n) => n.span,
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

/// `import "<path>"` atau `amends "<path>"` (SPEC §11).
#[derive(Debug, Clone, PartialEq)]
pub struct FileRef {
    pub path: StrLit,
    pub span: Span,
}

/// `extend <path> { … }`: membuka kembali elemen yang sudah dideklarasikan.
#[derive(Debug, Clone, PartialEq)]
pub struct Extend {
    pub target: Path,
    pub body: Vec<Stmt>,
    pub span: Span,
}

/// `remove <path>`: menghapus elemen, relasi, atau flow (hanya di file `amends`).
#[derive(Debug, Clone, PartialEq)]
pub struct Remove {
    pub target: Path,
    pub span: Span,
}

/// `flow <id> ["nama"] { step …; }` (SPEC §12).
#[derive(Debug, Clone, PartialEq)]
pub struct Flow {
    pub id: Ident,
    pub name: Option<StrLit>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Element(Element),
    Relation(Relation),
    Attribute(Attribute),
    Import(FileRef),
    Amends(FileRef),
    Extend(Extend),
    Remove(Remove),
    Flow(Flow),
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Element(e) => e.span,
            Stmt::Relation(r) => r.span,
            Stmt::Attribute(a) => a.span,
            Stmt::Import(f) | Stmt::Amends(f) => f.span,
            Stmt::Extend(x) => x.span,
            Stmt::Remove(x) => x.span,
            Stmt::Flow(f) => f.span,
        }
    }
}
