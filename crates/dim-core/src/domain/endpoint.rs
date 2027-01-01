//! Kontrak endpoint, autentikasi, dan batas laju (SPEC §10).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Base, Param, Throws, TypeRef};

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
