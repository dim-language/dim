//! Pohon sintaks bahasa dim v0.6 (SPEC §4). Parser hanya memeriksa bentuk; arti setiap properti dan aturan
//! nesting diperiksa analyzer.

use crate::diag::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

/// String: prosa atau literal bertipe (SPEC §3.6, §3.9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub value: String,
    pub span: Span,
    pub multiline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStart {
    Relative,
    /// `::a.b`
    Absolute,
    /// `this` atau `this.a.b`
    This,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub start: PathStart,
    pub segments: Vec<Ident>,
    pub span: Span,
}

impl Path {
    /// Path satu segmen tanpa `::` atau `this`: dipakai untuk kata seperti `call` atau `database`.
    pub fn word(&self) -> Option<&str> {
        match (self.start, self.segments.as_slice()) {
            (PathStart::Relative, [one]) => Some(&one.name),
            _ => None,
        }
    }

    pub fn display(&self) -> String {
        let joined = self
            .segments
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        match self.start {
            PathStart::Relative => joined,
            PathStart::Absolute => format!("::{joined}"),
            PathStart::This if joined.is_empty() => "this".into(),
            PathStart::This => format!("this.{joined}"),
        }
    }
}

/// Ekspresi tipe (SPEC §8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeExpr {
    Primitive(Ident),
    Named(Path),
    List(Box<TypeExpr>, Span),
    Optional(Box<TypeExpr>, Span),
    Map {
        key: Box<TypeExpr>,
        value: Box<TypeExpr>,
        span: Span,
    },
}

impl TypeExpr {
    pub fn span(&self) -> Span {
        match self {
            TypeExpr::Primitive(i) => i.span,
            TypeExpr::Named(p) => p.span,
            TypeExpr::List(_, s) | TypeExpr::Optional(_, s) | TypeExpr::Map { span: s, .. } => *s,
        }
    }

    /// Kata tunggal (`call`, `database`, `post`), kalau ekspresi ini hanya satu nama.
    pub fn word(&self) -> Option<&str> {
        match self {
            TypeExpr::Primitive(i) => Some(&i.name),
            TypeExpr::Named(p) => p.word(),
            _ => None,
        }
    }
}

/// Nilai properti atau member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(Text),
    Int(u32, Span),
    /// Milidetik.
    Duration(u64, Span),
    /// Kata, path, atau ekspresi tipe.
    Type(TypeExpr),
}

impl Value {
    pub fn span(&self) -> Span {
        match self {
            Value::Text(t) => t.span,
            Value::Int(_, s) | Value::Duration(_, s) => *s,
            Value::Type(t) => t.span(),
        }
    }

    pub fn word(&self) -> Option<&str> {
        match self {
            Value::Type(t) => t.word(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Person,
    System,
    Container,
    Component,
    Endpoint,
    Module,
    Function,
    Class,
    Interface,
    Method,
    Constructor,
    Record,
    Enum,
    Union,
    Alias,
    Environment,
    Node,
    Infra,
    /// `deploy <id> <container>`: tidak dibaca sebagai elemen oleh parser ([`Stmt::Deploy`]), tapi analyzer dan
    /// selector `style kind` memperlakukannya sebagai elemen deployment.
    Deploy,
}

impl Kind {
    pub const ALL: [Kind; 18] = [
        Kind::Person,
        Kind::System,
        Kind::Container,
        Kind::Component,
        Kind::Endpoint,
        Kind::Module,
        Kind::Function,
        Kind::Class,
        Kind::Interface,
        Kind::Method,
        Kind::Constructor,
        Kind::Record,
        Kind::Enum,
        Kind::Union,
        Kind::Alias,
        Kind::Environment,
        Kind::Node,
        Kind::Infra,
    ];

    pub fn from_keyword(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Person => "person",
            Kind::System => "system",
            Kind::Container => "container",
            Kind::Component => "component",
            Kind::Endpoint => "endpoint",
            Kind::Module => "module",
            Kind::Function => "function",
            Kind::Class => "class",
            Kind::Interface => "interface",
            Kind::Method => "method",
            Kind::Constructor => "constructor",
            Kind::Record => "record",
            Kind::Enum => "enum",
            Kind::Union => "union",
            Kind::Alias => "alias",
            Kind::Environment => "environment",
            Kind::Node => "node",
            Kind::Infra => "infra",
            Kind::Deploy => "deploy",
        }
    }

    /// Unit kode (SPEC §7.2).
    pub fn is_code(self) -> bool {
        matches!(
            self,
            Kind::Module
                | Kind::Function
                | Kind::Class
                | Kind::Interface
                | Kind::Method
                | Kind::Constructor
                | Kind::Record
                | Kind::Enum
                | Kind::Union
                | Kind::Alias
        )
    }

    /// Tipe data, boleh di paradigma mana pun (SPEC §7.1).
    pub fn is_data_type(self) -> bool {
        matches!(self, Kind::Record | Kind::Enum | Kind::Union | Kind::Alias)
    }

    /// Tipe bernama yang bisa dirujuk dari ekspresi tipe (SPEC §8.4).
    pub fn is_named_type(self) -> bool {
        self.is_data_type() || matches!(self, Kind::Class | Kind::Interface)
    }

    pub fn is_deployment(self) -> bool {
        matches!(self, Kind::Environment | Kind::Node | Kind::Infra | Kind::Deploy)
    }

    /// Semua kind yang diterima selector `style kind` (SPEC §5.6).
    pub fn styleable(word: &str) -> Option<Kind> {
        if word == "deploy" {
            Some(Kind::Deploy)
        } else {
            Kind::from_keyword(word)
        }
    }

    /// Kind yang boleh menjadi induk langsung (SPEC §6.1, §7.2, §13). Kosong untuk kind tingkat atas.
    pub fn parents(self) -> &'static [Kind] {
        use Kind::*;
        match self {
            Person | System | Environment => &[],
            Container => &[System],
            Component => &[Container, Component],
            Endpoint => &[Component],
            Module | Function | Class | Interface => &[Component, Module],
            Method => &[Class, Interface],
            Constructor => &[Class],
            Record | Enum | Union | Alias => &[Component, Module, Class],
            Node => &[Environment, Node],
            Infra | Deploy => &[Node],
        }
    }

    /// Kind elemen di level C4 (bukan level kode atau deployment).
    pub fn is_software(self) -> bool {
        matches!(
            self,
            Kind::Person | Kind::System | Kind::Container | Kind::Component | Kind::Endpoint
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub kind: Kind,
    pub kind_span: Span,
    pub id: Ident,
    pub name: Option<Text>,
    pub body: Option<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub id: Ident,
    pub from: Path,
    pub to: Path,
    pub label: Option<Text>,
    pub body: Option<Block>,
    pub span: Span,
}

/// Properti, termasuk flag, baris protokol endpoint, `source { … }`, dan `meta { … }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prop {
    pub key: Ident,
    pub values: Vec<Value>,
    pub block: Option<Block>,
    /// Teks JSON untuk `meta`.
    pub json: Option<Text>,
    pub span: Span,
}

/// Member: `field`, `variant`, `param`, `returns`, `throws`, `query`, `header`, `cookie`, `body`, `sets`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub key: Ident,
    /// Nilai sebelum `:` (atau semua nilai kalau tidak ada `:`), termasuk keterangan di akhir.
    pub values: Vec<Value>,
    /// Tipe setelah `:`.
    pub ty: Option<TypeExpr>,
    /// Keterangan setelah tipe.
    pub note: Option<Text>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclKind {
    Tech,
    Tag,
    Scope,
    Root,
    Style,
}

impl DeclKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeclKind::Tech => "tech",
            DeclKind::Tag => "tag",
            DeclKind::Scope => "scope",
            DeclKind::Root => "root",
            DeclKind::Style => "style",
        }
    }
}

/// Deklarasi di `dim.config` (SPEC §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub kind: DeclKind,
    pub kind_span: Span,
    /// Id, atau untuk `style` jenis selector diikuti nilainya; lalu nama atau nilai string.
    pub head: Vec<Value>,
    pub body: Option<Block>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub id: Option<Ident>,
    pub label: Option<Text>,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Version(Text, Span),
    Import(Text, Span),
    Amends(Text, Span),
    Element(Element),
    Relation(Relation),
    Prop(Prop),
    Member(Member),
    Decl(Decl),
    Extend {
        target: Path,
        body: Block,
        span: Span,
    },
    Remove {
        target: Path,
        span: Span,
    },
    Unset {
        key: Ident,
        arg: Option<Value>,
        span: Span,
    },
    Flow {
        id: Ident,
        name: Option<Text>,
        body: Block,
        span: Span,
    },
    Step {
        relation: Ident,
        note: Option<Text>,
        span: Span,
    },
    Opt(Branch),
    Alt {
        body: Block,
        span: Span,
    },
    Case(Branch),
    Par {
        body: Block,
        span: Span,
    },
    Lane(Branch),
    Deploy {
        id: Ident,
        container: Path,
        body: Option<Block>,
        span: Span,
    },
    Omit {
        container: Path,
        span: Span,
    },
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Stmt::Version(_, s) | Stmt::Import(_, s) | Stmt::Amends(_, s) => *s,
            Stmt::Element(e) => e.span,
            Stmt::Relation(r) => r.span,
            Stmt::Prop(p) => p.span,
            Stmt::Member(m) => m.span,
            Stmt::Decl(d) => d.span,
            Stmt::Extend { span, .. }
            | Stmt::Remove { span, .. }
            | Stmt::Unset { span, .. }
            | Stmt::Flow { span, .. }
            | Stmt::Step { span, .. }
            | Stmt::Alt { span, .. }
            | Stmt::Par { span, .. }
            | Stmt::Deploy { span, .. }
            | Stmt::Omit { span, .. } => *span,
            Stmt::Opt(b) | Stmt::Case(b) | Stmt::Lane(b) => b.span,
        }
    }

    pub fn block(&self) -> Option<&Block> {
        match self {
            Stmt::Element(e) => e.body.as_ref(),
            Stmt::Relation(r) => r.body.as_ref(),
            Stmt::Prop(p) => p.block.as_ref(),
            Stmt::Decl(d) => d.body.as_ref(),
            Stmt::Extend { body, .. } | Stmt::Flow { body, .. } | Stmt::Alt { body, .. } | Stmt::Par { body, .. } => {
                Some(body)
            }
            Stmt::Opt(b) | Stmt::Case(b) | Stmt::Lane(b) => Some(&b.body),
            Stmt::Deploy { body, .. } => body.as_ref(),
            _ => None,
        }
    }
}

pub const MEMBER_KEYWORDS: &[&str] = &[
    "field", "variant", "param", "returns", "throws", "query", "header", "cookie", "body", "sets",
];

pub const STATEMENT_KEYWORDS: &[&str] = &[
    "dim", "import", "amends", "extend", "remove", "unset", "flow", "step", "opt", "alt", "case", "par", "lane",
    "deploy", "omit",
];

pub const CONFIG_KEYWORDS: &[&str] = &["tech", "tag", "scope", "root", "style"];

pub const PROTOCOL_KEYWORDS: &[&str] = &["http", "grpc", "graphql", "event", "on"];

pub const PROPERTY_KEYWORDS: &[&str] = &[
    "description",
    "tags",
    "role",
    "paradigm",
    "external",
    "source",
    "path",
    "line",
    "repo",
    "branch",
    "version",
    "url",
    "meta",
    "op",
    "data",
    "push",
    "pull",
    "handler",
    "status",
    "auth",
    "rate",
    "per",
    "prefix",
    "request",
    "stream",
    "payload",
    "replicas",
    "icon",
    "background",
    "kind",
    "type",
    "async",
    "pure",
    "effects",
    "static",
    "abstract",
    "visibility",
];

pub const TYPE_KEYWORDS: &[&str] = &[
    "string", "int", "float", "decimal", "bool", "bytes", "date", "datetime", "duration", "uuid", "url", "map",
];

pub const PRIMITIVES: &[&str] = &[
    "string", "int", "float", "decimal", "bool", "bytes", "date", "datetime", "duration", "uuid", "url",
];

/// Semua keyword reserved (SPEC §3.5).
pub fn is_reserved(word: &str) -> bool {
    Kind::from_keyword(word).is_some()
        || MEMBER_KEYWORDS.contains(&word)
        || STATEMENT_KEYWORDS.contains(&word)
        || CONFIG_KEYWORDS.contains(&word)
        || PROTOCOL_KEYWORDS.contains(&word)
        || PROPERTY_KEYWORDS.contains(&word)
        || TYPE_KEYWORDS.contains(&word)
        || word == "this"
}

/// Id camelCase (SPEC §3.4): diawali huruf kecil, hanya huruf dan angka, tanpa dua huruf besar berurutan.
pub fn is_camel_case(word: &str) -> bool {
    let bytes = word.as_bytes();
    !bytes.is_empty()
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(u8::is_ascii_alphanumeric)
        && !bytes
            .windows(2)
            .any(|w| w[0].is_ascii_uppercase() && w[1].is_ascii_uppercase())
}

/// Saran camelCase untuk id yang salah, mis. `order_repo` → `orderRepo`, `HTTPClient` → `httpClient`.
pub fn suggest_camel_case(word: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = word.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let boundary = c.is_ascii_uppercase()
            && !current.is_empty()
            && (chars[i - 1].is_ascii_lowercase()
                || chars[i - 1].is_ascii_digit()
                || chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase()));
        if boundary {
            words.push(std::mem::take(&mut current));
        }
        current.push(c);
    }
    if !current.is_empty() {
        words.push(current);
    }
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        let lower = w.to_ascii_lowercase();
        if i == 0 {
            out.push_str(&lower);
        } else {
            let mut cs = lower.chars();
            if let Some(f) = cs.next() {
                out.push(f.to_ascii_uppercase());
                out.extend(cs);
            }
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, 'n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camel_case() {
        for ok in ["order", "orderRepo", "httpClient", "parseUrl", "v2", "a1b2"] {
            assert!(is_camel_case(ok), "{ok}");
        }
        for bad in [
            "Order",
            "order_repo",
            "HTTPClient",
            "parseURL",
            "order-repo",
            "1order",
            "",
        ] {
            assert!(!is_camel_case(bad), "{bad}");
        }
    }

    #[test]
    fn suggestions() {
        assert_eq!(suggest_camel_case("order_repo"), "orderRepo");
        assert_eq!(suggest_camel_case("HTTPClient"), "httpClient");
        assert_eq!(suggest_camel_case("parseURL"), "parseUrl");
        assert_eq!(suggest_camel_case("Order"), "order");
        assert_eq!(suggest_camel_case("checkout_post"), "checkoutPost");
    }
}
