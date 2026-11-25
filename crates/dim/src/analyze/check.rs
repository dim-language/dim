//! Properti dan member setiap elemen (SPEC §6.3–§6.8, §7.3–§7.4, §10, §13), lalu aturan yang butuh pohon utuh:
//! paradigma (E213, E301, E304, E305), `external` (E201, E212), `source` (E211), dan endpoint (E503, E510).

use serde_json::{Map, Value as Json};

use super::Analyzer;
use super::values::{check_id, flag, ident, meta, one_int, one_text, one_word, path, text, word, words};
use crate::ast::{Kind, Member, Path, Prop, Stmt, TypeExpr, Value};
use crate::diag::Span;
use crate::literal;
use crate::model::{
    Auth, AuthScheme, ContainerRole, GraphqlOperation, GrpcCode, GrpcStream, HttpMethod, InfraRole, Paradigm, Rate,
    RateKey, SetsTarget, Visibility,
};

#[derive(Default)]
pub(crate) struct Info {
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub techs: Vec<String>,
    pub container_role: Option<ContainerRole>,
    pub infra_role: Option<InfraRole>,
    pub paradigms: Vec<Paradigm>,
    pub paradigm_span: Option<Span>,
    /// Ditulis `external` di elemen ini.
    pub external: Option<Span>,
    pub source: Option<SourceDecl>,
    pub meta: Option<Map<String, Json>>,
    pub prefix: Option<(String, Span)>,
    pub auth: Option<(Auth, Span)>,
    pub rates: Vec<(Rate, Span)>,
    pub protocol: Option<Proto>,
    pub handler: Option<Path>,
    pub flags: Vec<(&'static str, Span)>,
    pub visibility: Option<(Visibility, Span)>,
    pub alias_type: Option<TypeExpr>,
    pub replicas: Option<u32>,
    pub request: Option<TypeExpr>,
    pub stream: Option<GrpcStream>,
    pub payload: Option<TypeExpr>,
    pub members: Vec<Mem>,
}

impl Info {
    pub fn has_flag(&self, name: &str) -> bool {
        self.flags.iter().any(|(f, _)| *f == name)
    }

    fn flag_span(&self, name: &str) -> Option<Span> {
        self.flags.iter().find(|(f, _)| *f == name).map(|(_, s)| *s)
    }
}

pub(crate) struct SourceDecl {
    pub root: Option<String>,
    pub path: String,
    pub line: Option<u32>,
    pub span: Span,
}

pub(crate) enum Proto {
    Http {
        method: HttpMethod,
        path: String,
        span: Span,
    },
    Grpc {
        service: String,
        rpc: String,
    },
    Graphql {
        operation: GraphqlOperation,
        field: String,
    },
    Event {
        name: String,
        queue: Path,
    },
}

impl Proto {
    fn name(&self) -> &'static str {
        match self {
            Proto::Http { .. } => "http",
            Proto::Grpc { .. } => "grpc",
            Proto::Graphql { .. } => "graphql",
            Proto::Event { .. } => "event",
        }
    }
}

pub(crate) enum Mem {
    Field {
        id: String,
        ty: TypeExpr,
        note: Option<String>,
    },
    Variant {
        id: String,
        ty: Option<TypeExpr>,
        note: Option<String>,
    },
    Param {
        id: String,
        ty: TypeExpr,
        note: Option<String>,
        span: Span,
    },
    Query {
        id: String,
        ty: TypeExpr,
        note: Option<String>,
    },
    Header {
        name: String,
        ty: TypeExpr,
        note: Option<String>,
    },
    Cookie {
        name: String,
        ty: TypeExpr,
        note: Option<String>,
    },
    Body {
        ty: TypeExpr,
    },
    Returns {
        status: Option<u16>,
        ty: Option<TypeExpr>,
        note: Option<String>,
    },
    Throws {
        status: Option<u16>,
        code: Option<GrpcCode>,
        ty: TypeExpr,
        note: Option<String>,
    },
    Sets {
        target: SetsTarget,
        name: String,
        note: Option<String>,
    },
}

const DESCRIPTION_REQUIRED: &[Kind] = &[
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
];

/// Properti wajib, yang tidak boleh di-`unset` (SPEC §11.3).
pub(crate) fn is_required(kind: Kind, key: &str) -> bool {
    match key {
        "description" => DESCRIPTION_REQUIRED.contains(&kind),
        "role" => matches!(kind, Kind::Container | Kind::Infra),
        "type" => kind == Kind::Alias,
        "replicas" => kind == Kind::Deploy,
        _ => false,
    }
}

/// Kind tempat properti berlaku (SPEC §6.3, §7.3, §10, §13). `None` kalau bukan properti elemen.
fn applies_to(key: &str) -> Option<&'static [Kind]> {
    use Kind::*;
    const ALL: &[Kind] = &[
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
        Deploy,
    ];
    Some(match key {
        "description" | "tags" | "meta" => ALL,
        "tech" => &[Container, Component, Node, Infra],
        "role" => &[Container, Infra],
        "paradigm" => &[Container, Component],
        "external" => &[System, Container],
        "source" => &[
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
        ],
        "prefix" => &[Container, Component],
        "auth" | "rate" => &[Container, Component, Endpoint],
        "http" | "grpc" | "graphql" | "event" | "handler" | "request" | "stream" | "payload" => &[Endpoint],
        "async" => &[Function, Method],
        "pure" | "effects" => &[Function],
        "visibility" => &[Class, Interface, Method, Constructor],
        "static" => &[Method],
        "abstract" => &[Class, Method],
        "type" => &[Alias],
        "replicas" => &[Deploy],
        _ => return None,
    })
}

fn type_value(v: &Value) -> Option<&TypeExpr> {
    match v {
        Value::Type(t) => Some(t),
        _ => None,
    }
}

impl Analyzer<'_> {
    fn duration_text(&self, span: Span) -> String {
        self.files[span.file as usize].text[span.start..span.end].to_string()
    }

    fn checked(&mut self, t: &crate::ast::Text, check: fn(&str) -> literal::Check) -> Option<String> {
        match check(&t.value) {
            Ok(()) => Some(t.value.clone()),
            Err(e) => {
                self.error("E007", t.span, format!("`{}` bukan {e}", t.value));
                None
            }
        }
    }

    pub(crate) fn check_node(&mut self, idx: usize) {
        let kind = self.kind(idx);
        let props: Vec<Prop> = self.nodes[idx].props.iter().map(|p| p.prop.clone()).collect();
        let mut info = Info::default();
        let mut protocol_spans: Vec<Span> = Vec::new();
        let mut proto_only: Vec<(&'static str, Span)> = Vec::new();
        for p in &props {
            let key = p.key.name.as_str();
            match applies_to(key) {
                Some(kinds) if kinds.contains(&kind) => {}
                Some(kinds) => {
                    let list = kinds
                        .iter()
                        .map(|k| format!("`{}`", k.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.error(
                        "E204",
                        p.key.span,
                        format!("`{key}` tidak berlaku di `{}`; berlaku di {list}", kind.as_str()),
                    );
                    continue;
                }
                None => {
                    self.error("E204", p.key.span, format!("`{key}` bukan properti elemen"));
                    continue;
                }
            }
            match key {
                "description" => info.description = one_text(p, self.diags).map(|t| t.value.clone()),
                "tags" => info.tags = self.config_refs(p, "tag"),
                "tech" => info.techs = self.config_refs(p, "tech"),
                "role" => self.role(kind, p, &mut info),
                "paradigm" => {
                    if let Some(ws) = words(p, self.diags, "paradigma") {
                        for (w, span) in ws {
                            match Paradigm::parse(w) {
                                Some(par) => info.paradigms.push(par),
                                None => self.error(
                                    "E207",
                                    span,
                                    format!(
                                        "paradigma `{w}` tidak dikenal; pakai `procedural`, `functional`, atau `oop`"
                                    ),
                                ),
                            }
                        }
                        info.paradigm_span = Some(p.key.span);
                    }
                }
                "external" => {
                    if flag(p, self.diags) {
                        info.external = Some(p.key.span);
                    }
                }
                "source" => info.source = self.source(p),
                "meta" => info.meta = meta(p, self.diags),
                "prefix" => {
                    if let Some(t) = one_text(p, self.diags) {
                        match literal::http_path(&t.value) {
                            Ok(_) => info.prefix = Some((t.value.clone(), p.key.span)),
                            Err(e) => self.error("E007", t.span, format!("`{}` bukan {e}", t.value)),
                        }
                    }
                }
                "auth" => {
                    info.auth = self.auth(p).map(|a| (a, p.key.span));
                    proto_only.push(("auth", p.key.span));
                }
                "rate" => {
                    if let Some(r) = self.rate(p) {
                        if info.rates.iter().any(|(o, _)| o.key == r.key) {
                            self.error(
                                "E508",
                                p.span,
                                format!("`rate {}` ditulis dua kali di elemen ini", r.key.as_str()),
                            );
                        } else {
                            info.rates.push((r, p.span));
                        }
                    }
                    proto_only.push(("rate", p.key.span));
                }
                "http" | "grpc" | "graphql" | "event" => {
                    protocol_spans.push(p.key.span);
                    if info.protocol.is_none() {
                        info.protocol = self.protocol(p);
                    }
                }
                "handler" => match p.values.as_slice() {
                    [v] if path(v).is_some() => info.handler = path(v).cloned(),
                    _ => self.error("E207", p.span, "`handler` butuh satu path ke `function` atau `method`"),
                },
                "request" | "payload" => {
                    proto_only.push((if key == "request" { "request" } else { "payload" }, p.key.span));
                    match p.values.as_slice() {
                        [v] if type_value(v).is_some() => {
                            let t = type_value(v).cloned();
                            if key == "request" {
                                info.request = t
                            } else {
                                info.payload = t
                            }
                        }
                        _ => self.error("E207", p.span, format!("`{key}` butuh satu tipe")),
                    }
                }
                "stream" => {
                    proto_only.push(("stream", p.key.span));
                    if let Some((w, span)) = one_word(p, self.diags, "mode") {
                        match GrpcStream::parse(w) {
                            Some(s) => info.stream = Some(s),
                            None => self.error(
                                "E207",
                                span,
                                format!("`stream {w}` tidak dikenal; pakai `client`, `server`, atau `bidi`"),
                            ),
                        }
                    }
                }
                "async" | "pure" | "effects" | "static" | "abstract" => {
                    if flag(p, self.diags) {
                        let name = match key {
                            "async" => "async",
                            "pure" => "pure",
                            "effects" => "effects",
                            "static" => "static",
                            _ => "abstract",
                        };
                        info.flags.push((name, p.key.span));
                    }
                }
                "visibility" => {
                    if let Some((w, span)) = one_word(p, self.diags, "visibility") {
                        match Visibility::parse(w) {
                            Some(v) => info.visibility = Some((v, p.key.span)),
                            None => self.error("E207", span, format!("visibility `{w}` tidak dikenal; pakai `public`, `private`, `protected`, atau `internal`")),
                        }
                    }
                }
                "type" => match p.values.as_slice() {
                    [v] if type_value(v).is_some() => info.alias_type = type_value(v).cloned(),
                    _ => self.error("E207", p.span, "`type` butuh satu ekspresi tipe"),
                },
                "replicas" => {
                    if let Some((n, span)) = one_int(p, self.diags) {
                        if n < 1 {
                            self.error("E703", span, "`replicas` minimal 1");
                        } else {
                            info.replicas = Some(n);
                        }
                    }
                }
                _ => {}
            }
        }

        let id_span = self.nodes[idx].id.span;
        if kind == Kind::Endpoint {
            match protocol_spans.len() {
                0 => self.error(
                    "E501",
                    id_span,
                    "endpoint butuh tepat satu baris protokol: `http`, `grpc`, `graphql`, atau `event`",
                ),
                1 => {}
                _ => {
                    for span in &protocol_spans[1..] {
                        self.error("E501", *span, "endpoint hanya boleh punya satu baris protokol");
                    }
                }
            }
            if let Some(proto) = &info.protocol {
                let name = proto.name();
                for (key, span) in &proto_only {
                    let ok = match *key {
                        "auth" | "rate" => name != "event",
                        "request" | "stream" => name == "grpc",
                        _ => name == "event",
                    };
                    if !ok {
                        self.error("E502", *span, format!("`{key}` tidak berlaku untuk endpoint `{name}`"));
                    }
                }
            }
        }
        if DESCRIPTION_REQUIRED.contains(&kind) && info.description.is_none() && self.prop(idx, "description").is_none()
        {
            self.error(
                "E205",
                id_span,
                format!("`{}` wajib punya `description`", kind.as_str()),
            );
        }
        if matches!(kind, Kind::Container | Kind::Infra) && self.prop(idx, "role").is_none() {
            let hint = if kind == Kind::Container {
                "app, service, database, queue, storage, atau cache"
            } else {
                "loadBalancer, cdn, dns, firewall, atau apiGateway"
            };
            self.error(
                "E205",
                id_span,
                format!("`{}` wajib punya `role` ({hint})", kind.as_str()),
            );
        }
        if kind == Kind::Alias && self.prop(idx, "type").is_none() {
            self.error("E205", id_span, "`alias` wajib punya `type`");
        }
        if kind == Kind::Deploy && self.prop(idx, "replicas").is_none() {
            self.error("E703", id_span, "`deploy` wajib punya `replicas` (minimal 1)");
        }

        let members = self.nodes[idx].members.clone();
        for m in &members {
            if let Some(mem) = self.member(kind, info.protocol.as_ref(), m) {
                info.members.push(mem);
            }
        }
        self.check_member_counts(idx, kind, &info);
        self.info[idx] = info;
    }

    fn config_refs(&mut self, p: &Prop, what: &'static str) -> Vec<String> {
        let Some(ws) = words(p, self.diags, what) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (w, span) in ws {
            let known = if what == "tag" {
                self.project.has_tag(w)
            } else {
                self.project.has_tech(w)
            };
            if known {
                out.push(w.to_string());
            } else {
                self.error(
                    "E104",
                    span,
                    format!("{what} `{w}` tidak dideklarasikan di `dim.config`"),
                );
            }
        }
        out
    }

    fn role(&mut self, kind: Kind, p: &Prop, info: &mut Info) {
        let Some((w, span)) = one_word(p, self.diags, "role") else {
            return;
        };
        if kind == Kind::Container {
            match ContainerRole::parse(w) {
                Some(r) => info.container_role = Some(r),
                None => self.error(
                    "E207",
                    span,
                    format!(
                        "role container `{w}` tidak dikenal; pakai {}",
                        ContainerRole::WORDS.join(", ")
                    ),
                ),
            }
        } else {
            match InfraRole::parse(w) {
                Some(r) => info.infra_role = Some(r),
                None => self.error(
                    "E207",
                    span,
                    format!("role infra `{w}` tidak dikenal; pakai {}", InfraRole::WORDS.join(", ")),
                ),
            }
        }
    }

    fn source(&mut self, p: &Prop) -> Option<SourceDecl> {
        let Some(block) = &p.block else {
            self.error(
                "E207",
                p.span,
                "tulis `source { root <root>; path \"<path>\"; line <n>; }`",
            );
            return None;
        };
        if !p.values.is_empty() {
            self.error("E207", p.values[0].span(), "`source` hanya berisi blok");
        }
        let (mut root, mut file, mut line) = (None, None, None);
        let mut seen: Vec<&str> = Vec::new();
        for stmt in &block.stmts {
            let Stmt::Prop(q) = stmt else {
                self.error(
                    "E204",
                    stmt.span(),
                    "blok `source` hanya berisi `root`, `path`, dan `line`",
                );
                continue;
            };
            let key = q.key.name.as_str();
            if !matches!(key, "root" | "path" | "line") {
                self.error(
                    "E204",
                    q.key.span,
                    format!("`{key}` tidak berlaku di `source`; pakai `root`, `path`, atau `line`"),
                );
                continue;
            }
            if seen.contains(&key) {
                self.error("E206", q.key.span, format!("`{key}` ditulis lebih dari sekali"));
                continue;
            }
            seen.push(key);
            match key {
                "root" => {
                    if let Some((w, span)) = one_word(q, self.diags, "root") {
                        if self.project.has_root(w) {
                            root = Some(w.to_string());
                        } else {
                            self.error("E104", span, format!("root `{w}` tidak dideklarasikan di `dim.config`"));
                        }
                    }
                }
                "path" => {
                    if let Some(t) = one_text(q, self.diags) {
                        file = self.checked(t, literal::file_path);
                    }
                }
                _ => {
                    if let Some((n, span)) = one_int(q, self.diags) {
                        if n == 0 {
                            self.error("E207", span, "`line` dimulai dari 1");
                        } else {
                            line = Some(n);
                        }
                    }
                }
            }
        }
        if !seen.contains(&"path") {
            self.error("E205", p.key.span, "`source` wajib punya `path`");
        }
        Some(SourceDecl {
            root,
            path: file?,
            line,
            span: p.key.span,
        })
    }

    fn auth(&mut self, p: &Prop) -> Option<Auth> {
        let mut vals = p.values.iter();
        let Some((scheme_word, span)) = vals.next().and_then(word) else {
            self.error(
                "E207",
                p.span,
                "tulis `auth <skema> [scope…]`, mis. `auth bearer ordersWrite;` atau `auth none;`",
            );
            return None;
        };
        let Some(scheme) = AuthScheme::parse(scheme_word) else {
            self.error(
                "E207",
                span,
                format!(
                    "skema auth `{scheme_word}` tidak dikenal; pakai {}",
                    AuthScheme::WORDS.join(", ")
                ),
            );
            return None;
        };
        let mut scopes = Vec::new();
        for v in vals {
            let Some((w, s)) = word(v) else {
                self.error("E207", v.span(), "scope ditulis sebagai id dari `dim.config`");
                continue;
            };
            if scheme == AuthScheme::None {
                self.error("E508", s, "`auth none` tidak boleh diikuti scope");
                continue;
            }
            if !self.project.has_scope(w) {
                self.error("E104", s, format!("scope `{w}` tidak dideklarasikan di `dim.config`"));
                continue;
            }
            scopes.push(w.to_string());
        }
        Some(Auth { scheme, scopes })
    }

    fn rate(&mut self, p: &Prop) -> Option<Rate> {
        let usage = "tulis `rate <key> <jumlah> per <durasi>`, mis. `rate ip 100 per 1m;`";
        match p.values.as_slice() {
            [k, Value::Int(n, _), per, Value::Duration(ms, dspan)] if word(per).is_some_and(|(w, _)| w == "per") => {
                let (kw, kspan) = word(k).or_else(|| {
                    self.error("E207", k.span(), usage);
                    None
                })?;
                let Some(key) = RateKey::parse(kw) else {
                    self.error(
                        "E207",
                        kspan,
                        format!("key rate `{kw}` tidak dikenal; pakai {}", RateKey::WORDS.join(", ")),
                    );
                    return None;
                };
                Some(Rate {
                    key,
                    limit: *n,
                    per: self.duration_text(*dspan),
                    per_ms: *ms,
                })
            }
            _ => {
                self.error("E207", p.span, usage);
                None
            }
        }
    }

    fn protocol(&mut self, p: &Prop) -> Option<Proto> {
        let key = p.key.name.as_str();
        match (key, p.values.as_slice()) {
            ("http", [m, Value::Text(t)]) if word(m).is_some() => {
                let (mw, mspan) = word(m)?;
                let method = HttpMethod::parse(mw);
                if method.is_none() {
                    self.error(
                        "E207",
                        mspan,
                        format!(
                            "method HTTP `{mw}` tidak dikenal; pakai {}",
                            HttpMethod::WORDS.join(", ")
                        ),
                    );
                }
                if let Err(e) = literal::http_path(&t.value) {
                    self.error("E007", t.span, format!("`{}` bukan {e}", t.value));
                    return None;
                }
                Some(Proto::Http {
                    method: method?,
                    path: t.value.clone(),
                    span: t.span,
                })
            }
            ("grpc", [Value::Text(s), Value::Text(r)]) => {
                let service = self.checked(s, literal::external_name);
                let rpc = self.checked(r, literal::external_name);
                Some(Proto::Grpc {
                    service: service?,
                    rpc: rpc?,
                })
            }
            ("graphql", [o, Value::Text(f)]) if word(o).is_some() => {
                let (ow, ospan) = word(o)?;
                let operation = GraphqlOperation::parse(ow);
                if operation.is_none() {
                    self.error(
                        "E207",
                        ospan,
                        format!("operasi GraphQL `{ow}` tidak dikenal; pakai query, mutation, atau subscription"),
                    );
                }
                let field = self.checked(f, literal::external_name);
                Some(Proto::Graphql {
                    operation: operation?,
                    field: field?,
                })
            }
            ("event", [Value::Text(n), on, q]) if word(on).is_some_and(|(w, _)| w == "on") && path(q).is_some() => {
                let name = self.checked(n, literal::external_name)?;
                Some(Proto::Event {
                    name,
                    queue: path(q)?.clone(),
                })
            }
            _ => {
                let usage = match key {
                    "http" => "`http <method> \"<path>\";`",
                    "grpc" => "`grpc \"<service>\" \"<rpc>\";`",
                    "graphql" => "`graphql <operasi> \"<field>\";`",
                    _ => "`event \"<nama>\" on <path-queue>;`",
                };
                self.error("E207", p.span, format!("tulis {usage}"));
                None
            }
        }
    }

    // -----------------------------------------------------------------------
    // Member (SPEC §7.4, §10)
    // -----------------------------------------------------------------------

    fn member(&mut self, kind: Kind, proto: Option<&Proto>, m: &Member) -> Option<Mem> {
        let kw = m.key.name.as_str();
        let allowed: &[&str] = match kind {
            Kind::Record | Kind::Class => &["field"],
            Kind::Enum | Kind::Union => &["variant"],
            Kind::Function | Kind::Method => &["param", "returns", "throws"],
            Kind::Constructor => &["param", "throws"],
            Kind::Endpoint => match proto? {
                Proto::Http { .. } => &[
                    "param", "query", "header", "cookie", "body", "returns", "throws", "sets",
                ],
                Proto::Grpc { .. } => &["returns", "throws"],
                Proto::Graphql { .. } => &["param", "returns", "throws"],
                Proto::Event { .. } => &[],
            },
            _ => &[],
        };
        if !allowed.contains(&kw) {
            if kind == Kind::Endpoint {
                let name = proto.map_or("", Proto::name);
                self.error(
                    "E502",
                    m.key.span,
                    format!("`{kw}` tidak berlaku untuk endpoint `{name}`"),
                );
            } else {
                self.error(
                    "E302",
                    m.key.span,
                    format!("member `{kw}` tidak berlaku di `{}`", kind.as_str()),
                );
            }
            return None;
        }
        let http = matches!(proto, Some(Proto::Http { .. }));
        let grpc = matches!(proto, Some(Proto::Grpc { .. }));
        let usage = |s: &str| format!("tulis `{s}`");
        match kw {
            "field" | "param" | "query" | "variant" => {
                let (id, note) = match m.values.as_slice() {
                    [v] => (ident(v), m.note.clone()),
                    [v, Value::Text(t)] if m.ty.is_none() => (ident(v), Some(t.clone())),
                    _ => (None, None),
                };
                let Some(id) = id else {
                    let form = if kw == "variant" {
                        "variant <id>[: <tipe>] [\"<catatan>\"];"
                    } else {
                        "<member> <id>: <tipe> [\"<catatan>\"];"
                    };
                    self.error("E207", m.span, usage(&form.replace("<member>", kw)));
                    return None;
                };
                if !check_id(&id.name, id.span, self.diags) {
                    return None;
                }
                let note = note.map(|t| t.value);
                if kw == "variant" {
                    if kind == Kind::Enum && m.ty.is_some() {
                        self.error(
                            "E302",
                            m.span,
                            "variant `enum` tidak bertipe; pakai `union` untuk pilihan yang membawa data",
                        );
                        return None;
                    }
                    return Some(Mem::Variant {
                        id: id.name,
                        ty: m.ty.clone(),
                        note,
                    });
                }
                let Some(ty) = m.ty.clone() else {
                    self.error("E207", m.span, usage(&format!("{kw} {}: <tipe>;", id.name)));
                    return None;
                };
                Some(match kw {
                    "field" => Mem::Field { id: id.name, ty, note },
                    "param" => Mem::Param {
                        id: id.name,
                        ty,
                        note,
                        span: id.span,
                    },
                    _ => Mem::Query { id: id.name, ty, note },
                })
            }
            "header" | "cookie" => {
                let (Some(name), Some(ty)) = (
                    m.values.first().and_then(text).filter(|_| m.values.len() == 1),
                    m.ty.clone(),
                ) else {
                    self.error(
                        "E207",
                        m.span,
                        usage(&format!("{kw} \"<nama>\": <tipe> [\"<catatan>\"];")),
                    );
                    return None;
                };
                let check = if kw == "header" {
                    literal::header_name
                } else {
                    literal::cookie_name
                };
                let name = self.checked(name, check)?;
                let note = m.note.as_ref().map(|t| t.value.clone());
                Some(if kw == "header" {
                    Mem::Header { name, ty, note }
                } else {
                    Mem::Cookie { name, ty, note }
                })
            }
            "body" => match (m.values.as_slice(), &m.ty) {
                ([v], None) if type_value(v).is_some() => Some(Mem::Body {
                    ty: type_value(v)?.clone(),
                }),
                _ => {
                    self.error("E207", m.span, usage("body <tipe>;"));
                    None
                }
            },
            "returns" => {
                if m.ty.is_some() {
                    self.error("E207", m.span, "`returns` ditulis tanpa `:`");
                    return None;
                }
                let (vals, note) = split_note(&m.values);
                if http {
                    match vals {
                        [Value::Int(n, s)] => Some(Mem::Returns {
                            status: self.status(*n, *s, 200, 399, "returns")?,
                            ty: None,
                            note,
                        }),
                        [Value::Int(n, s), t] if type_value(t).is_some() => Some(Mem::Returns {
                            status: self.status(*n, *s, 200, 399, "returns")?,
                            ty: type_value(t).cloned(),
                            note,
                        }),
                        _ => {
                            self.error("E207", m.span, usage("returns <status> [<tipe>] [\"<catatan>\"];"));
                            None
                        }
                    }
                } else {
                    match vals {
                        [t] if type_value(t).is_some() => Some(Mem::Returns {
                            status: None,
                            ty: type_value(t).cloned(),
                            note,
                        }),
                        _ => {
                            self.error("E207", m.span, usage("returns <tipe> [\"<catatan>\"];"));
                            None
                        }
                    }
                }
            }
            "throws" => {
                if m.ty.is_some() {
                    self.error("E207", m.span, "`throws` ditulis tanpa `:`");
                    return None;
                }
                let (vals, note) = split_note(&m.values);
                if http {
                    match vals {
                        [Value::Int(n, s), t] if type_value(t).is_some() => Some(Mem::Throws {
                            status: self.status(*n, *s, 400, 599, "throws")?,
                            code: None,
                            ty: type_value(t)?.clone(),
                            note,
                        }),
                        _ => {
                            self.error("E207", m.span, usage("throws <status> <tipe> [\"<catatan>\"];"));
                            None
                        }
                    }
                } else if grpc {
                    match vals {
                        [c, t] if word(c).is_some() && type_value(t).is_some() => {
                            let (cw, cspan) = word(c)?;
                            let Some(code) = GrpcCode::parse(cw) else {
                                self.error("E504", cspan, format!("kode status gRPC `{cw}` tidak dikenal"));
                                return None;
                            };
                            Some(Mem::Throws {
                                status: None,
                                code: Some(code),
                                ty: type_value(t)?.clone(),
                                note,
                            })
                        }
                        _ => {
                            self.error("E207", m.span, usage("throws <kode> <tipe> [\"<catatan>\"];"));
                            None
                        }
                    }
                } else {
                    match vals {
                        [t] if type_value(t).is_some() => Some(Mem::Throws {
                            status: None,
                            code: None,
                            ty: type_value(t)?.clone(),
                            note,
                        }),
                        _ => {
                            self.error("E207", m.span, usage("throws <tipe> [\"<catatan>\"];"));
                            None
                        }
                    }
                }
            }
            _ => {
                // sets
                let (vals, note) = split_note(&m.values);
                match vals {
                    [t, Value::Text(n)] if word(t).is_some() && m.ty.is_none() => {
                        let (tw, tspan) = word(t)?;
                        let Some(target) = SetsTarget::parse(tw) else {
                            self.error("E207", tspan, "`sets` diikuti `cookie` atau `header`");
                            return None;
                        };
                        let check = if target == SetsTarget::Header {
                            literal::header_name
                        } else {
                            literal::cookie_name
                        };
                        let name = self.checked(n, check)?;
                        Some(Mem::Sets { target, name, note })
                    }
                    _ => {
                        self.error("E207", m.span, usage("sets cookie|header \"<nama>\" [\"<catatan>\"];"));
                        None
                    }
                }
            }
        }
    }

    fn status(&mut self, n: u32, span: Span, lo: u32, hi: u32, what: &str) -> Option<Option<u16>> {
        if (lo..=hi).contains(&n) {
            Some(Some(n as u16))
        } else {
            self.error("E504", span, format!("status `{what}` HTTP harus {lo}–{hi}"));
            None
        }
    }

    fn check_member_counts(&mut self, idx: usize, kind: Kind, info: &Info) {
        let id_span = self.nodes[idx].id.span;
        let variants = info.members.iter().filter(|m| matches!(m, Mem::Variant { .. })).count();
        let written_variants = self.nodes[idx]
            .members
            .iter()
            .filter(|m| m.key.name == "variant")
            .count();
        if kind == Kind::Enum && written_variants == 0 {
            self.error("E302", id_span, "`enum` butuh minimal satu `variant`");
        }
        if kind == Kind::Union && written_variants < 2 && variants == written_variants {
            self.error("E302", id_span, "`union` butuh minimal dua `variant`");
        }
        if kind != Kind::Endpoint {
            return;
        }
        let has_returns = self.nodes[idx].members.iter().any(|m| m.key.name == "returns");
        let has = |k: &str| k == "returns" && has_returns;
        match &info.protocol {
            Some(Proto::Http { method, .. }) => {
                if !has("returns") {
                    self.error("E205", id_span, "endpoint HTTP wajib punya `returns <status> [<tipe>]`");
                }
                if matches!(method, HttpMethod::Get | HttpMethod::Head)
                    && let Some(b) = self.nodes[idx].members.iter().find(|m| m.key.name == "body")
                {
                    let span = b.key.span;
                    self.error(
                        "E509",
                        span,
                        format!("endpoint `{}` tidak boleh punya `body`", method.as_str()),
                    );
                }
            }
            Some(Proto::Grpc { .. }) => {
                if self.prop(idx, "request").is_none() {
                    self.error("E205", id_span, "endpoint gRPC wajib punya `request`");
                }
                if !has("returns") {
                    self.error("E205", id_span, "endpoint gRPC wajib punya `returns`");
                }
            }
            Some(Proto::Graphql { .. }) if !has("returns") => {
                self.error("E205", id_span, "endpoint GraphQL wajib punya `returns`");
            }
            Some(Proto::Event { .. }) if self.prop(idx, "payload").is_none() => {
                self.error("E205", id_span, "endpoint event wajib punya `payload`");
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // Aturan yang butuh pohon utuh
    // -----------------------------------------------------------------------

    /// Paradigma efektif: `paradigm` komponen atau container terdekat yang menulisnya (SPEC §6.6).
    pub(crate) fn effective_paradigms(&self, idx: usize) -> Option<&[Paradigm]> {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if matches!(self.kind(i), Kind::Container | Kind::Component) && !self.info[i].paradigms.is_empty() {
                return Some(&self.info[i].paradigms);
            }
            cur = self.nodes[i].parent;
        }
        None
    }

    /// Elemen ini eksternal: ditulis `external`, atau di dalam elemen eksternal.
    pub(crate) fn is_external(&self, idx: usize) -> bool {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if self.info[i].external.is_some() {
                return true;
            }
            cur = self.nodes[i].parent;
        }
        false
    }

    pub(crate) fn check_tree(&mut self) {
        let order = self.software_order();
        for &i in &order {
            let kind = self.kind(i);
            let parent = self.nodes[i].parent;
            // `external` (SPEC §6.4)
            if kind == Kind::Container
                && let Some(span) = self.info[i].external
                && parent.is_some_and(|p| self.is_external(p))
            {
                self.error(
                    "E212",
                    span,
                    "container ini sudah eksternal lewat sistemnya; hapus `external`",
                );
            }
            if kind.is_code() && !kind.is_data_type() && parent.is_some_and(|p| self.is_external(p)) {
                let span = self.nodes[i].id.span;
                self.error("E201", span, format!("elemen eksternal hanya boleh berisi tipe data (`record`, `enum`, `union`, `alias`), bukan `{}`", kind.as_str()));
            }
            self.check_paradigms(i);
            // `source` (SPEC §6.7)
            if let Some(src) = &self.info[i].source
                && src.root.is_none()
                && !self.inherited_root(i).is_some()
            {
                let span = src.span;
                self.error("E211", span, "`source` butuh `root`, di elemen ini atau di leluhurnya");
            }
        }
        for &i in &order {
            if matches!(self.kind(i), Kind::Container | Kind::Component) {
                self.check_endpoint_defaults(i);
            }
            if self.kind(i) == Kind::Endpoint {
                self.check_placeholders(i);
            }
        }
    }

    /// Root `source` terdekat dari leluhur-atau-diri.
    pub(crate) fn inherited_root(&self, idx: usize) -> Option<String> {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if let Some(root) = self.info[i].source.as_ref().and_then(|s| s.root.clone()) {
                return Some(root);
            }
            cur = self.nodes[i].parent;
        }
        None
    }

    fn check_paradigms(&mut self, i: usize) {
        let kind = self.kind(i);
        let id_span = self.nodes[i].id.span;
        if kind == Kind::Container && self.info[i].paradigms.is_empty() && !self.is_external(i) {
            let needs = self
                .descendants(i)
                .into_iter()
                .find(|&d| self.kind(d).is_code() && !self.kind(d).is_data_type());
            if let Some(d) = needs {
                let what = self.kind(d).as_str();
                self.error("E213", id_span, format!("container berisi `{what}`, jadi wajib menulis `paradigm` (procedural, functional, dan/atau oop)"));
            }
        }
        if kind == Kind::Component && !self.info[i].paradigms.is_empty() {
            let outer = self.nodes[i]
                .parent
                .and_then(|p| self.effective_paradigms(p))
                .map(<[_]>::to_vec)
                .unwrap_or_default();
            let extra: Vec<_> = self.info[i]
                .paradigms
                .iter()
                .filter(|p| !outer.contains(p))
                .map(|p| p.as_str())
                .collect();
            if !extra.is_empty() {
                let span = self.info[i].paradigm_span.unwrap_or(id_span);
                self.error(
                    "E213",
                    span,
                    format!(
                        "`paradigm` komponen hanya boleh mempersempit paradigma leluhurnya; `{}` tidak ada di leluhur",
                        extra.join("`, `")
                    ),
                );
            }
        }
        if !kind.is_code() {
            return;
        }
        let eff = self.effective_paradigms(i).map(<[_]>::to_vec);
        let has = |p: Paradigm| eff.as_ref().is_some_and(|e| e.contains(&p));
        if let Some(e) = &eff {
            let ok = match kind {
                Kind::Module | Kind::Function => e.contains(&Paradigm::Procedural) || e.contains(&Paradigm::Functional),
                Kind::Class | Kind::Interface | Kind::Method | Kind::Constructor => e.contains(&Paradigm::Oop),
                _ => true,
            };
            if !ok {
                let need = if matches!(kind, Kind::Module | Kind::Function) {
                    "`procedural` atau `functional`"
                } else {
                    "`oop`"
                };
                let span = self.nodes[i].span;
                let kspan = crate::diag::Span::new(span.file, span.start, id_span.end);
                self.error("E301", kspan, format!("`{}` butuh paradigma {need}", kind.as_str()));
            }
        }
        let info = &self.info[i];
        let (pure, effects) = (info.flag_span("pure"), info.flag_span("effects"));
        if kind == Kind::Function {
            if has(Paradigm::Functional) {
                if pure.is_some() == effects.is_some() {
                    let span = pure.or(effects).unwrap_or(id_span);
                    self.error(
                        "E304",
                        span,
                        "fungsi di paradigma `functional` wajib menulis tepat satu dari `pure` atau `effects`",
                    );
                }
            } else {
                for span in [pure, effects].into_iter().flatten() {
                    self.error(
                        "E304",
                        span,
                        "`pure` dan `effects` hanya berlaku di paradigma `functional`",
                    );
                }
            }
        }
        let info = &self.info[i];
        let oop_only: Vec<(&str, Span)> = [
            info.visibility.map(|(_, s)| ("visibility", s)),
            info.flag_span("static").map(|s| ("static", s)),
            info.flag_span("abstract").map(|s| ("abstract", s)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if eff.is_some() && !has(Paradigm::Oop) {
            for (what, span) in oop_only {
                self.error("E305", span, format!("`{what}` hanya berlaku di paradigma `oop`"));
            }
        } else if kind == Kind::Method
            && let Some(span) = self.info[i].flag_span("abstract")
        {
            let parent = self.nodes[i].parent;
            let abstract_class =
                parent.is_some_and(|p| self.kind(p) == Kind::Class && self.info[p].has_flag("abstract"));
            if !abstract_class {
                self.error(
                    "E305",
                    span,
                    "method `abstract` hanya boleh di dalam `class` yang `abstract`",
                );
            }
        }
    }

    /// E510: `prefix`, `auth`, atau `rate` tanpa endpoint yang cocok di bawahnya.
    fn check_endpoint_defaults(&mut self, i: usize) {
        let endpoints: Vec<usize> = self
            .descendants(i)
            .into_iter()
            .filter(|&d| self.kind(d) == Kind::Endpoint)
            .collect();
        let http = endpoints
            .iter()
            .any(|&e| matches!(self.info[e].protocol, Some(Proto::Http { .. })));
        let callable = endpoints
            .iter()
            .any(|&e| !matches!(self.info[e].protocol, Some(Proto::Event { .. }) | None));
        if let Some((_, span)) = &self.info[i].prefix
            && !http
        {
            let span = *span;
            self.error(
                "E510",
                span,
                "`prefix` hanya berguna kalau ada endpoint HTTP di bawah elemen ini",
            );
        }
        if let Some((_, span)) = &self.info[i].auth
            && !callable
        {
            let span = *span;
            self.error(
                "E510",
                span,
                "`auth` hanya berguna kalau ada endpoint HTTP, gRPC, atau GraphQL di bawah elemen ini",
            );
        }
        if let Some((_, span)) = self.info[i].rates.first()
            && !callable
        {
            let span = *span;
            self.error(
                "E510",
                span,
                "`rate` hanya berguna kalau ada endpoint HTTP, gRPC, atau GraphQL di bawah elemen ini",
            );
        }
    }

    /// `prefix` dari semua leluhur, dari luar ke dalam.
    pub(crate) fn prefixes(&self, idx: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = self.nodes[idx].parent;
        while let Some(i) = cur {
            if let Some((p, _)) = &self.info[i].prefix {
                out.push(p.clone());
            }
            cur = self.nodes[i].parent;
        }
        out.reverse();
        out
    }

    /// E503: setiap `{name}` di path penuh punya tepat satu `param`, dan sebaliknya.
    fn check_placeholders(&mut self, i: usize) {
        let Some(Proto::Http { path, span, .. }) = &self.info[i].protocol else {
            return;
        };
        let (path, span) = (path.clone(), *span);
        let mut placeholders: Vec<String> = Vec::new();
        for prefix in self.prefixes(i) {
            placeholders.extend(literal::http_path(&prefix).unwrap_or_default());
        }
        placeholders.extend(literal::http_path(&path).unwrap_or_default());
        let params: Vec<(String, Span)> = self.info[i]
            .members
            .iter()
            .filter_map(|m| {
                if let Mem::Param { id, span, .. } = m {
                    Some((id.clone(), *span))
                } else {
                    None
                }
            })
            .collect();
        let mut seen: Vec<&str> = Vec::new();
        for ph in &placeholders {
            if seen.contains(&ph.as_str()) {
                self.error(
                    "E503",
                    span,
                    format!("`{{{ph}}}` muncul lebih dari sekali di path penuh"),
                );
            }
            seen.push(ph);
            if !params.iter().any(|(p, _)| p == ph) {
                self.error("E503", span, format!("`{{{ph}}}` di path butuh `param {ph}: <tipe>;`"));
            }
        }
        for (p, pspan) in &params {
            if !placeholders.contains(p) {
                self.error(
                    "E503",
                    *pspan,
                    format!("`param {p}` tidak punya `{{{p}}}` di path penuh"),
                );
            }
        }
    }
}

/// Pisahkan catatan (string terakhir) dari nilai member tanpa `:`.
fn split_note(values: &[Value]) -> (&[Value], Option<String>) {
    match values.split_last() {
        Some((Value::Text(t), rest)) => (rest, Some(t.value.clone())),
        _ => (values, None),
    }
}
