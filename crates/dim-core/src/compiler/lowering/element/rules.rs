//! Properti umum elemen dan validasi lintas hierarki (SPEC §6).

use super::ElementTree;
use crate::ast::{Kind, Path, Prop, TypeExpr};
use crate::compiler::lowering::article;
use crate::compiler::lowering::code::members::Mem;
use crate::compiler::lowering::element::source::SourceDecl;
use crate::compiler::lowering::endpoint::{self, Proto};
use crate::compiler::lowering::values::{err, flag, meta, one_int, one_text, one_word, type_value, words};
use crate::compiler::lowering::{code::members::MemberRules, config::Project};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::i18n::tr;
use crate::model::{Auth, ContainerRole, GrpcStream, InfraRole, Paradigm, Rate, Visibility};
use crate::resolution::SymbolTable;
use serde_json::{Map, Value as Json};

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
    pub verify: Option<crate::model::Verification>,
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

    pub(crate) fn flag_span(&self, name: &str) -> Option<Span> {
        self.flags.iter().find(|(f, _)| *f == name).map(|(_, s)| *s)
    }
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
        "source" | "verify" => &[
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
        "async" => &[Function, Method],
        "pure" | "effects" => &[Function],
        "visibility" => &[Class, Interface, Method, Constructor],
        "static" => &[Method],
        "abstract" => &[Class, Method],
        "type" => &[Alias],
        "replicas" => &[Deploy],
        _ => return endpoint::applies_to(key),
    })
}

pub(crate) struct ElementReader<'a> {
    pub symbols: &'a SymbolTable,
    pub project: &'a Project,
    pub files: &'a [SourceFile],
    pub diags: &'a mut Vec<Diagnostic>,
}

impl ElementReader<'_> {
    pub(crate) fn read(&mut self) -> Vec<Info> {
        (0..self.symbols.nodes.len())
            .map(|i| {
                if self.symbols.live(i) {
                    self.check_node(i)
                } else {
                    Info::default()
                }
            })
            .collect()
    }

    fn endpoint_reader(&mut self) -> endpoint::EndpointReader<'_> {
        endpoint::EndpointReader {
            project: self.project,
            files: self.files,
            diags: self.diags,
        }
    }

    fn check_node(&mut self, idx: usize) -> Info {
        let kind = self.symbols.kind(idx);
        let symbols = self.symbols;
        let mut info = Info::default();
        let mut protocol_spans: Vec<Span> = Vec::new();
        let mut proto_only: Vec<(&'static str, Span)> = Vec::new();
        for entry in &symbols.nodes[idx].props {
            let p = &entry.prop;
            let key = p.key.name.as_str();
            match applies_to(key) {
                Some(kinds) if kinds.contains(&kind) => {}
                Some(kinds) => {
                    let list = kinds
                        .iter()
                        .map(|k| format!("`{}`", k.as_str()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    err(
                        self.diags,
                        "E204",
                        p.key.span,
                        tr(
                            format!("`{key}` doesn't apply to `{}`; it applies to {list}", kind.as_str()),
                            format!("`{key}` tidak berlaku di `{}`; berlaku di {list}", kind.as_str()),
                        ),
                    );
                    continue;
                }
                None => {
                    err(
                        self.diags,
                        "E204",
                        p.key.span,
                        tr(
                            format!("`{key}` isn't an element property"),
                            format!("`{key}` bukan properti elemen"),
                        ),
                    );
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
                                None => err(
                                    self.diags,
                                    "E207",
                                    span,
                                    tr(
                                        format!("unknown paradigm `{w}`; use `procedural`, `functional`, or `oop`"),
                                        format!(
                                            "paradigma `{w}` tidak dikenal; pakai `procedural`, `functional`, atau `oop`"
                                        ),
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
                "verify" => {
                    use crate::compiler::lowering::values::{text, word};
                    if let [backend, file] = p.values.as_slice()
                        && p.block.is_none()
                        && p.json.is_none()
                        && matches!(word(backend), Some(("lean", _)))
                        && let Some(t) = text(file)
                        && !t.multiline
                        && t.value.ends_with(".lean")
                        && !t.value.contains(['\\', ':'])
                        && !t.value.chars().any(char::is_control)
                        && t.value.split('/').all(|s| !matches!(s, "" | "." | ".." | ".lean"))
                    {
                        info.verify = Some(crate::model::Verification { lean: t.value.clone() });
                    } else {
                        err(
                            self.diags,
                            "E207",
                            p.span,
                            tr(
                                r#"expected `verify lean "proofs/Example.lean";` with a relative path inside the project"#,
                                r#"gunakan `verify lean "proofs/Example.lean";` dengan path relatif di dalam proyek"#,
                            ),
                        );
                    }
                }
                "meta" => info.meta = meta(p, self.diags),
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
                            None => err(
                                self.diags,
                                "E207",
                                span,
                                tr(
                                    format!(
                                        "unknown visibility `{w}`; use `public`, `private`, `protected`, or `internal`"
                                    ),
                                    format!(
                                        "visibility `{w}` tidak dikenal; pakai `public`, `private`, `protected`, atau `internal`"
                                    ),
                                ),
                            ),
                        }
                    }
                }
                "type" => match p.values.as_slice() {
                    [v] if type_value(v).is_some() => info.alias_type = type_value(v).cloned(),
                    _ => err(
                        self.diags,
                        "E207",
                        p.span,
                        tr("`type` takes one type expression", "`type` butuh satu ekspresi tipe"),
                    ),
                },
                "replicas" => {
                    if let Some((n, span)) = one_int(p, self.diags) {
                        if n < 1 {
                            err(
                                self.diags,
                                "E703",
                                span,
                                tr("`replicas` must be at least 1", "`replicas` minimal 1"),
                            );
                        } else {
                            info.replicas = Some(n);
                        }
                    }
                }
                _ => self
                    .endpoint_reader()
                    .read_endpoint_property(p, &mut info, &mut protocol_spans, &mut proto_only),
            }
        }

        let id_span = self.symbols.nodes[idx].id.span;
        if kind == Kind::Endpoint {
            self.endpoint_reader()
                .check_endpoint_properties(id_span, &protocol_spans, &proto_only, &info);
        }
        if is_required(kind, "description")
            && info.description.is_none()
            && self.symbols.prop(idx, "description").is_none()
        {
            err(
                self.diags,
                "E205",
                id_span,
                tr(
                    format!(
                        "{} `{}` must have a `description`",
                        article(kind.as_str()),
                        kind.as_str()
                    ),
                    format!("`{}` wajib punya `description`", kind.as_str()),
                ),
            );
        }
        if is_required(kind, "role") && self.symbols.prop(idx, "role").is_none() {
            let (hint_en, hint) = if kind == Kind::Container {
                (
                    "app, service, database, queue, storage, or cache",
                    "app, service, database, queue, storage, atau cache",
                )
            } else {
                (
                    "loadBalancer, cdn, dns, firewall, or apiGateway",
                    "loadBalancer, cdn, dns, firewall, atau apiGateway",
                )
            };
            err(
                self.diags,
                "E205",
                id_span,
                tr(
                    format!(
                        "{} `{}` must have a `role` ({hint_en})",
                        article(kind.as_str()),
                        kind.as_str()
                    ),
                    format!("`{}` wajib punya `role` ({hint})", kind.as_str()),
                ),
            );
        }
        if is_required(kind, "type") && self.symbols.prop(idx, "type").is_none() {
            err(
                self.diags,
                "E205",
                id_span,
                tr("an `alias` must have a `type`", "`alias` wajib punya `type`"),
            );
        }
        if is_required(kind, "replicas") && self.symbols.prop(idx, "replicas").is_none() {
            err(
                self.diags,
                "E703",
                id_span,
                tr(
                    "a `deploy` must have `replicas` (at least 1)",
                    "`deploy` wajib punya `replicas` (minimal 1)",
                ),
            );
        }

        let mut members = MemberRules {
            symbols: self.symbols,
            diags: self.diags,
        };
        for m in &self.symbols.nodes[idx].members {
            if let Some(mem) = members.member(kind, info.protocol.as_ref(), m) {
                info.members.push(mem);
            }
        }
        members.check_member_counts(idx, kind, &info);
        info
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
                err(
                    self.diags,
                    "E104",
                    span,
                    tr(
                        format!("{what} `{w}` isn't declared in `dim.config`"),
                        format!("{what} `{w}` tidak dideklarasikan di `dim.config`"),
                    ),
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
                None => err(
                    self.diags,
                    "E207",
                    span,
                    tr(
                        format!("unknown container role `{w}`; use {}", ContainerRole::WORDS.join(", ")),
                        format!(
                            "role container `{w}` tidak dikenal; pakai {}",
                            ContainerRole::WORDS.join(", ")
                        ),
                    ),
                ),
            }
        } else {
            match InfraRole::parse(w) {
                Some(r) => info.infra_role = Some(r),
                None => err(
                    self.diags,
                    "E207",
                    span,
                    tr(
                        format!("unknown infra role `{w}`; use {}", InfraRole::WORDS.join(", ")),
                        format!("role infra `{w}` tidak dikenal; pakai {}", InfraRole::WORDS.join(", ")),
                    ),
                ),
            }
        }
    }
}

impl ElementTree<'_> {
    /// Elemen ini eksternal: ditulis `external`, atau di dalam elemen eksternal.
    pub(crate) fn is_external(&self, idx: usize) -> bool {
        let mut cur = Some(idx);
        while let Some(i) = cur {
            if self.info[i].external.is_some() {
                return true;
            }
            cur = self.symbols.nodes[i].parent;
        }
        false
    }

    pub(crate) fn check_tree(&self, order: &[usize], diags: &mut Vec<Diagnostic>) {
        for &i in order {
            let kind = self.symbols.kind(i);
            let parent = self.symbols.nodes[i].parent;
            // `external` (SPEC §6.4)
            if kind == Kind::Container
                && let Some(span) = self.info[i].external
                && parent.is_some_and(|p| self.is_external(p))
            {
                err(
                    diags,
                    "E212",
                    span,
                    tr(
                        "this container is already external through its system; remove `external`",
                        "container ini sudah eksternal lewat sistemnya; hapus `external`",
                    ),
                );
            }
            if kind.is_code() && !kind.is_data_type() && parent.is_some_and(|p| self.is_external(p)) {
                let span = self.symbols.nodes[i].id.span;
                err(
                    diags,
                    "E201",
                    span,
                    tr(
                        format!(
                            "an external element can hold only data types (`record`, `enum`, `union`, `alias`), not `{}`",
                            kind.as_str()
                        ),
                        format!(
                            "elemen eksternal hanya boleh berisi tipe data (`record`, `enum`, `union`, `alias`), bukan `{}`",
                            kind.as_str()
                        ),
                    ),
                );
            }
            self.check_paradigms(i, diags);
            // `source` (SPEC §6.7)
            if let Some(src) = &self.info[i].source
                && src.root.is_none()
                && self.inherited_root(i).is_none()
            {
                let span = src.span;
                err(
                    diags,
                    "E211",
                    span,
                    tr(
                        "`source` needs a `root`, on this element or one of its ancestors",
                        "`source` butuh `root`, di elemen ini atau di leluhurnya",
                    ),
                );
            }
        }
        for &i in order {
            if matches!(self.symbols.kind(i), Kind::Container | Kind::Component) {
                self.check_endpoint_defaults(i, diags);
            }
            if self.symbols.kind(i) == Kind::Endpoint {
                self.check_placeholders(i, diags);
            }
        }
    }
}
