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

    /// Aturan nesting (SPEC §5.1): apakah elemen berjenis ini boleh berada langsung di dalam `parent`
    /// (`None`: top-level). Satu-satunya sumber aturan ini; analyzer dan editor sama-sama memakainya.
    pub fn allowed_in(self, parent: Option<Kind>) -> bool {
        use Kind::*;
        match self {
            Person | System => parent.is_none(),
            Container => parent == Some(System),
            Component => matches!(parent, Some(Container | Component)),
            Code => matches!(parent, Some(Component | Code)),
        }
    }

    /// Tempat yang boleh untuk jenis ini, untuk pesan E010.
    pub fn allowed_place(self) -> &'static str {
        use Kind::*;
        match self {
            Person | System => "top-level",
            Container => "di dalam `system`",
            Component => "di dalam `container` atau `component`",
            Code => "di dalam `component` atau `code`",
        }
    }
}

/// Semua jenis elemen, dari tingkat teratas ke yang paling dalam.
pub const KINDS: [Kind; 5] = [Kind::System, Kind::Person, Kind::Container, Kind::Component, Kind::Code];

/// Keyword pembuka statement selain jenis elemen (SPEC §3.5).
pub const STATEMENT_KEYWORDS: &[&str] = &["import", "amends", "extend", "remove", "flow", "rule"];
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

/// `rule <id> ["nama"] { … }` (SPEC §15).
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub id: Ident,
    pub name: Option<StrLit>,
    pub body: Vec<RuleStmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RuleStmt {
    /// Atribut rule, mis. `description`.
    Attribute(Attribute),
    /// `forbid <sel> -> <sel> [{ <kondisi> }]`.
    Forbid {
        from: Selector,
        to: Selector,
        /// Isi blok kondisi. Validasi menolak selain atribut (E034).
        conds: Vec<Stmt>,
        span: Span,
    },
    /// `forbid data "<payload>" … -> <sel>`.
    ForbidData {
        payloads: Vec<StrLit>,
        to: Selector,
        span: Span,
    },
    /// `forbid cycle <kind>`.
    ForbidCycle { kind: Kind, span: Span },
    /// `require <sel> -> <sel> { <syarat> }`.
    Require {
        from: Selector,
        to: Selector,
        expect: Vec<Stmt>,
        span: Span,
    },
    /// `allow <path> -> <path> ["alasan"]`.
    Allow {
        from: Path,
        to: Path,
        reason: Option<StrLit>,
        span: Span,
    },
}

/// Sekumpulan elemen beserta keturunannya, mis. `not shop.api` atau `container[ui]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Selector {
    pub negated: bool,
    pub target: Target,
    /// Filter `[ui]`, `[shape database]`, dst., ditulis dengan bentuk atribut.
    pub filters: Vec<Attribute>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// Elemen di path ini dan keturunannya.
    Path(Path),
    /// Semua elemen dengan jenis ini.
    Kind(Kind, Span),
    /// `*`: semua elemen.
    Any(Span),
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
    Rule(Rule),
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
            Stmt::Rule(r) => r.span,
        }
    }
}
