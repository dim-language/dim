//! Model hasil analisis dan format output JSON dim v0.6 (SPEC §16). Analisisnya ada di [`crate::analyze`].
//!
//! Prinsip output (SPEC §16.1): tidak ada `null`, properti opsional yang tidak ditulis tidak muncul, list kosong
//! tidak muncul kecuali di tingkat atas dokumen, dan setiap rujukan sudah di-resolve ke path penuh atau id.
//! Bentuk JSON-nya didefinisikan oleh JSON Schema dari [`schema`], yang dibuat dari tipe-tipe di modul ini.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::diag::{SourceFile, Span};

/// Versi bahasa yang didukung SDK ini.
pub const VERSION: &str = "0.6";

/// JSON Schema untuk [`Model`], sumber tipe TypeScript di `@dim/sdk`.
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(Model)
}

/// [`schema`] sebagai teks JSON yang rapi, diakhiri baris baru.
pub fn schema_json() -> String {
    serde_json::to_string_pretty(&schema()).expect("schema JSON") + "\n"
}

fn is_false(b: &bool) -> bool {
    !*b
}

// ---------------------------------------------------------------------------
// Dokumen
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub version: String,
    pub config: Config,
    pub elements: Vec<Element>,
    pub relations: Vec<Relation>,
    pub flows: Vec<Flow>,
    pub environments: Vec<Environment>,
    /// Lokasi sumber, hanya kalau diminta (`dim parse --spans`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spans: Option<Spans>,
}

impl Model {
    /// Model sebagai JSON. `spans` hanya ditulis kalau `with_spans`.
    pub fn to_json(&self, with_spans: bool) -> String {
        if with_spans || self.spans.is_none() {
            return serde_json::to_string_pretty(self).expect("model JSON");
        }
        let mut copy = self.clone();
        copy.spans = None;
        serde_json::to_string_pretty(&copy).expect("model JSON")
    }

    pub fn element(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.id() == id)
    }

    pub fn relation(&self, id: &str) -> Option<&Relation> {
        self.relations.iter().find(|r| r.id == id)
    }

    pub fn flow(&self, id: &str) -> Option<&Flow> {
        self.flows.iter().find(|f| f.id == id)
    }

    pub fn environment(&self, id: &str) -> Option<&Environment> {
        self.environments.iter().find(|e| e.id == id)
    }
}

// ---------------------------------------------------------------------------
// Konfigurasi (SPEC §5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub techs: Vec<Tech>,
    pub tags: Vec<Tag>,
    pub scopes: Vec<Scope>,
    pub roots: Vec<Root>,
    pub styles: Vec<Style>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tech {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scope {
    pub id: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: String,
    pub repo: String,
    pub branch: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub selector: StyleSelector,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
}

/// `{ "kind": "container" }`, `{ "role": "database" }`, atau `{ "tag": "pci" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum StyleSelector {
    Kind(String),
    Role(String),
    Tag(String),
}

macro_rules! word_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
        pub enum $name {
            $(#[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub const WORDS: &'static [&'static str] = &[$($text),+];

            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }

            pub fn parse(word: &str) -> Option<Self> {
                match word { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

word_enum!(
    /// Ikon dari set tertutup (SPEC §5.7).
    Icon {
        User = "user", Users = "users", Browser = "browser", Mobile = "mobile", Desktop = "desktop",
        Server = "server", Api = "api", Database = "database", Queue = "queue", Storage = "storage",
        Cache = "cache", Cloud = "cloud", Lock = "lock", Key = "key", Mail = "mail", Payment = "payment",
        Cart = "cart", Search = "search", Chart = "chart", File = "file", Folder = "folder", Gear = "gear",
        Bell = "bell", Globe = "globe",
    }
);

word_enum!(
    /// Token palet latar (SPEC §5.8).
    Background {
        Neutral = "neutral", Accent = "accent", Info = "info", Success = "success", Warning = "warning",
        Danger = "danger", Blue = "blue", Green = "green", Purple = "purple", Orange = "orange", Pink = "pink",
        Teal = "teal",
    }
);

word_enum!(
    /// Peran container (SPEC §6.5).
    ContainerRole { App = "app", Service = "service", Database = "database", Queue = "queue", Storage = "storage", Cache = "cache" }
);

word_enum!(
    /// Peran infra (SPEC §13.3).
    InfraRole { LoadBalancer = "loadBalancer", Cdn = "cdn", Dns = "dns", Firewall = "firewall", ApiGateway = "apiGateway" }
);

word_enum!(
    /// Paradigma (SPEC §6.6).
    Paradigm { Procedural = "procedural", Functional = "functional", Oop = "oop" }
);

word_enum!(
    /// Jenis relasi (SPEC §9.3).
    Op {
        Use = "use", Call = "call", Read = "read", Write = "write", Publish = "publish", Subscribe = "subscribe",
        Inherits = "inherits", Implements = "implements", Owns = "owns", Refers = "refers",
    }
);

impl Op {
    pub fn is_structural(self) -> bool {
        matches!(self, Op::Inherits | Op::Implements | Op::Owns | Op::Refers)
    }

    pub fn category(self) -> Category {
        if self.is_structural() {
            Category::Structure
        } else {
            Category::Interaction
        }
    }
}

word_enum!(Category { Interaction = "interaction", Structure = "structure" });

word_enum!(
    /// Arah data, dilihat dari pemulai relasi (SPEC §9.5).
    Dir { Push = "push", Pull = "pull" }
);

word_enum!(Visibility { Public = "public", Private = "private", Protected = "protected", Internal = "internal" });

word_enum!(
    Primitive {
        String = "string", Int = "int", Float = "float", Decimal = "decimal", Bool = "bool", Bytes = "bytes",
        Date = "date", Datetime = "datetime", Duration = "duration", Uuid = "uuid", Url = "url",
    }
);

word_enum!(HttpMethod { Get = "get", Post = "post", Put = "put", Patch = "patch", Delete = "delete", Head = "head", Options = "options" });

word_enum!(GraphqlOperation { Query = "query", Mutation = "mutation", Subscription = "subscription" });

word_enum!(GrpcStream { Client = "client", Server = "server", Bidi = "bidi" });

word_enum!(
    /// Kode status gRPC untuk `throws` (SPEC §10.4).
    GrpcCode {
        Cancelled = "cancelled", Unknown = "unknown", InvalidArgument = "invalidArgument",
        DeadlineExceeded = "deadlineExceeded", NotFound = "notFound", AlreadyExists = "alreadyExists",
        PermissionDenied = "permissionDenied", ResourceExhausted = "resourceExhausted",
        FailedPrecondition = "failedPrecondition", Aborted = "aborted", OutOfRange = "outOfRange",
        Unimplemented = "unimplemented", Internal = "internal", Unavailable = "unavailable", DataLoss = "dataLoss",
        Unauthenticated = "unauthenticated",
    }
);

word_enum!(AuthScheme { None = "none", Bearer = "bearer", Cookie = "cookie", Basic = "basic", ApiKey = "apiKey" });

word_enum!(RateKey { Ip = "ip", User = "user", Session = "session", ApiKey = "apiKey" });

word_enum!(SetsTarget { Cookie = "cookie", Header = "header" });

// ---------------------------------------------------------------------------
// Tipe (SPEC §8, §16.3)
// ---------------------------------------------------------------------------

/// Ekspresi tipe, objek dengan tepat satu key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TypeRef {
    Primitive(Primitive),
    /// Path penuh ke `record`, `enum`, `union`, `alias`, `class`, atau `interface`.
    Ref(String),
    List(Box<TypeRef>),
    Optional(Box<TypeRef>),
    Map(Box<MapType>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MapType {
    pub key: TypeRef,
    pub value: TypeRef,
}

impl TypeRef {
    /// Semua path tipe bernama di ekspresi ini, berurutan.
    pub fn refs(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect_refs(&mut out);
        out
    }

    fn collect_refs<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            TypeRef::Primitive(_) => {}
            TypeRef::Ref(r) => out.push(r),
            TypeRef::List(t) | TypeRef::Optional(t) => t.collect_refs(out),
            TypeRef::Map(m) => {
                m.key.collect_refs(out);
                m.value.collect_refs(out);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Elemen (SPEC §16.2)
// ---------------------------------------------------------------------------

/// Field yang dimiliki setiap elemen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Base {
    /// Path penuh.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    /// Root yang berlaku, sudah diwarisi dari leluhur.
    pub root: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

// Ukuran varian berbeda jauh (endpoint dan kode lebih besar), tapi model ini dibaca utuh dan jarang dipindah.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Element {
    Person(Person),
    System(System),
    Container(Container),
    Component(Component),
    Endpoint(Endpoint),
    Code(Code),
}

impl Element {
    pub fn base(&self) -> &Base {
        match self {
            Element::Person(e) => &e.base,
            Element::System(e) => &e.base,
            Element::Container(e) => &e.base,
            Element::Component(e) => &e.base,
            Element::Endpoint(e) => &e.base,
            Element::Code(e) => &e.base,
        }
    }

    pub fn id(&self) -> &str {
        &self.base().id
    }

    pub fn parent(&self) -> Option<&str> {
        self.base().parent.as_deref()
    }

    pub fn name(&self) -> &str {
        &self.base().name
    }

    /// `person`, `system`, `container`, `component`, `endpoint`, atau `code`.
    pub fn kind(&self) -> &'static str {
        match self {
            Element::Person(_) => "person",
            Element::System(_) => "system",
            Element::Container(_) => "container",
            Element::Component(_) => "component",
            Element::Endpoint(_) => "endpoint",
            Element::Code(_) => "code",
        }
    }

    /// Keyword yang menulis elemen ini: sama dengan [`Element::kind`], kecuali elemen kode yang memakai
    /// bentuknya (`class`, `function`, ...).
    pub fn keyword(&self) -> &'static str {
        match self {
            Element::Code(c) => c.form.as_str(),
            _ => self.kind(),
        }
    }

    pub fn external(&self) -> bool {
        match self {
            Element::System(s) => s.external,
            Element::Container(c) => c.external,
            _ => false,
        }
    }

    /// Teknologi yang ditulis pada elemen (id dari `dim.config`).
    pub fn techs(&self) -> &[String] {
        match self {
            Element::Container(c) => &c.techs,
            Element::Component(c) => &c.techs,
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    #[serde(flatten)]
    pub base: Base,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct System {
    #[serde(flatten)]
    pub base: Base,
    #[serde(default, skip_serializing_if = "is_false")]
    pub external: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    #[serde(flatten)]
    pub base: Base,
    pub role: ContainerRole,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paradigms: Vec<Paradigm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    /// Benar kalau ditulis `external` atau berada di sistem eksternal.
    #[serde(default, skip_serializing_if = "is_false")]
    pub external: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<Rate>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Component {
    #[serde(flatten)]
    pub base: Base,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paradigms: Vec<Paradigm>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<Rate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Auth {
    pub scheme: AuthScheme,
    /// Id `scope` dari `dim.config`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rate {
    pub key: RateKey,
    pub limit: u32,
    /// Durasi seperti ditulis, mis. `"1m"`.
    pub per: String,
    /// Durasi yang sama dalam milidetik.
    pub per_ms: u64,
}

// ---------------------------------------------------------------------------
// Endpoint (SPEC §10)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    #[serde(flatten)]
    pub base: Base,
    /// Path penuh ke `function` atau `method`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler: Option<String>,
    /// `auth` yang berlaku setelah pewarisan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    /// `rate` yang berlaku setelah pewarisan per key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rates: Vec<Rate>,
    #[serde(flatten)]
    pub protocol: Protocol,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "protocol", rename_all = "camelCase")]
pub enum Protocol {
    Http(Http),
    Grpc(Grpc),
    Graphql(Graphql),
    Event(Event),
}

impl Protocol {
    pub fn as_str(&self) -> &'static str {
        match self {
            Protocol::Http(_) => "http",
            Protocol::Grpc(_) => "grpc",
            Protocol::Graphql(_) => "graphql",
            Protocol::Event(_) => "event",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Http {
    pub method: HttpMethod,
    pub path: String,
    /// `prefix` semua leluhur digabung dari luar ke dalam, lalu `path`.
    pub full_path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queries: Vec<Param>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<NamedParam>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cookies: Vec<NamedParam>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<TypeRef>,
    pub returns: HttpReturns,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub throws: Vec<HttpThrows>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets: Vec<Sets>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HttpReturns {
    pub status: u16,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<TypeRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HttpThrows {
    pub status: u16,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Sets {
    pub target: SetsTarget,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NamedParam {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Grpc {
    pub service: String,
    pub rpc: String,
    pub request: TypeRef,
    pub returns: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream: Option<GrpcStream>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub throws: Vec<GrpcThrows>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GrpcThrows {
    pub code: GrpcCode,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Graphql {
    pub operation: GraphqlOperation,
    pub field: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    pub returns: TypeRef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub throws: Vec<Throws>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub event: String,
    /// Path penuh ke container ber-`role queue`.
    pub queue: String,
    pub payload: TypeRef,
}

// ---------------------------------------------------------------------------
// Level kode (SPEC §7)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    #[serde(flatten)]
    pub base: Base,
    #[serde(flatten)]
    pub form: CodeForm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "form", rename_all = "camelCase")]
pub enum CodeForm {
    Module(Module),
    Function(Function),
    Class(Class),
    Interface(Interface),
    Method(Method),
    Constructor(Constructor),
    Record(Record),
    Enum(Enum),
    Union(Union),
    Alias(Alias),
}

impl CodeForm {
    pub fn as_str(&self) -> &'static str {
        match self {
            CodeForm::Module(_) => "module",
            CodeForm::Function(_) => "function",
            CodeForm::Class(_) => "class",
            CodeForm::Interface(_) => "interface",
            CodeForm::Method(_) => "method",
            CodeForm::Constructor(_) => "constructor",
            CodeForm::Record(_) => "record",
            CodeForm::Enum(_) => "enum",
            CodeForm::Union(_) => "union",
            CodeForm::Alias(_) => "alias",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Module {}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Function {
    #[serde(default, rename = "async", skip_serializing_if = "is_false")]
    pub is_async: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pure: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub effects: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Returns>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub throws: Vec<Throws>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Class {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    #[serde(default, rename = "abstract", skip_serializing_if = "is_false")]
    pub is_abstract: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Interface {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Method {
    #[serde(default, rename = "async", skip_serializing_if = "is_false")]
    pub is_async: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    #[serde(default, rename = "static", skip_serializing_if = "is_false")]
    pub is_static: bool,
    #[serde(default, rename = "abstract", skip_serializing_if = "is_false")]
    pub is_abstract: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns: Option<Returns>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub throws: Vec<Throws>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Constructor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub throws: Vec<Throws>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Enum {
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Union {
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Alias {
    #[serde(rename = "type")]
    pub ty: TypeRef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub id: String,
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub ty: Option<TypeRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Param {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Returns {
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Throws {
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

// ---------------------------------------------------------------------------
// Relasi (SPEC §9, §16.4)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub id: String,
    pub from: String,
    pub to: String,
    pub op: Op,
    pub category: Category,
    /// Hanya kalau ditulis; label turunan dihitung konsumen (SPEC §9.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataFlow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DataFlow {
    pub dir: Dir,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    /// Diambil dari kontrak endpoint, bukan ditulis di relasi (SPEC §10.8).
    #[serde(default, skip_serializing_if = "is_false")]
    pub derived: bool,
}

// ---------------------------------------------------------------------------
// Flow (SPEC §12, §16.5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Flow {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
    pub steps: Vec<FlowItem>,
}

impl Flow {
    /// Semua step, termasuk di dalam cabang, dalam urutan tulis.
    pub fn all_steps(&self) -> Vec<&FlowStep> {
        fn walk<'a>(items: &'a [FlowItem], out: &mut Vec<&'a FlowStep>) {
            for item in items {
                match item {
                    FlowItem::Step(s) => out.push(s),
                    FlowItem::Opt(o) => walk(&o.branch.steps, out),
                    FlowItem::Alt(b) | FlowItem::Par(b) => {
                        for br in &b.branches {
                            walk(&br.steps, out);
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.steps, &mut out);
        out
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FlowItem {
    Step(FlowStep),
    Opt(OptBlock),
    Alt(Branches),
    Par(Branches),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FlowStep {
    /// Id relasi.
    pub relation: String,
    /// Nomor di model penuh (SPEC §12.3), mis. `"4a.2b.1"`.
    pub number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OptBlock {
    pub number: String,
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Branches {
    pub number: String,
    pub branches: Vec<Branch>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub id: String,
    pub label: String,
    pub letter: String,
    pub steps: Vec<FlowItem>,
}

// ---------------------------------------------------------------------------
// Deployment (SPEC §13, §16.6)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<DeploymentElement>,
    /// Relasi infra (SPEC §13.5); `from` dan `to` adalah path di dalam environment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// Path penuh container yang di-`omit`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DeploymentElement {
    Node(DeployNode),
    Infra(Infra),
    Deploy(Deploy),
}

impl DeploymentElement {
    pub fn id(&self) -> &str {
        match self {
            DeploymentElement::Node(n) => &n.id,
            DeploymentElement::Infra(n) => &n.id,
            DeploymentElement::Deploy(n) => &n.id,
        }
    }

    pub fn parent(&self) -> Option<&str> {
        match self {
            DeploymentElement::Node(n) => n.parent.as_deref(),
            DeploymentElement::Infra(n) => Some(&n.parent),
            DeploymentElement::Deploy(n) => Some(&n.parent),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeployNode {
    /// Path di dalam environment, mis. `"aws.cluster"`.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Infra {
    pub id: String,
    pub parent: String,
    pub name: String,
    pub role: InfraRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub techs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Deploy {
    pub id: String,
    pub parent: String,
    /// Path penuh container.
    pub container: String,
    pub replicas: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
}

// ---------------------------------------------------------------------------
// Lokasi sumber (SPEC §16.7)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Spans {
    /// Per path penuh elemen.
    pub elements: BTreeMap<String, SourceSpan>,
    /// Per id relasi, termasuk relasi infra.
    pub relations: BTreeMap<String, SourceSpan>,
    pub flows: BTreeMap<String, SourceSpan>,
    /// Per id environment, dan per `<environment>.<path>` untuk isinya.
    pub environments: BTreeMap<String, SourceSpan>,
    /// Per `<jenis>.<id>`, mis. `tech.postgres`; style per `style.<selector>.<nilai>`.
    pub config: BTreeMap<String, SourceSpan>,
}

/// Baris dan kolom mulai dari 1; kolom dihitung per karakter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceSpan {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

pub(crate) fn span_out(files: &[SourceFile], span: Span) -> SourceSpan {
    let file = &files[span.file as usize];
    let (line, col) = file.line_col(span.start);
    let (end_line, end_col) = file.line_col(span.end);
    SourceSpan {
        file: file.name.clone(),
        line,
        col,
        end_line,
        end_col,
    }
}
