//! Deklarasi dan aturan protokol endpoint (SPEC §10).

mod contract;

mod settings;

use crate::ast::{Kind, Path, Prop, Value};
use crate::compiler::lowering::config::Project;
use crate::compiler::lowering::element::Info;
use crate::compiler::lowering::values::{checked, err, one_text, one_word, path, type_value, word};
use crate::diag::{Diagnostic, SourceFile, Span};
use crate::i18n::tr;
use crate::literal;
use crate::model::{GraphqlOperation, GrpcStream, HttpMethod};
pub(crate) use contract::{check_endpoint_contracts, endpoint, endpoint_data, index_endpoints};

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
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Proto::Http { .. } => "http",
            Proto::Grpc { .. } => "grpc",
            Proto::Graphql { .. } => "graphql",
            Proto::Event { .. } => "event",
        }
    }
}

/// Kind yang menerima properti endpoint atau default untuk endpoint di bawahnya.
pub(crate) fn applies_to(key: &str) -> Option<&'static [Kind]> {
    use Kind::*;
    Some(match key {
        "prefix" => &[Container, Component],
        "auth" | "rate" => &[Container, Component, Endpoint],
        "http" | "grpc" | "graphql" | "event" | "handler" | "request" | "stream" | "payload" => &[Endpoint],
        _ => return None,
    })
}

pub(crate) struct EndpointReader<'a> {
    pub project: &'a Project,
    pub files: &'a [SourceFile],
    pub diags: &'a mut Vec<Diagnostic>,
}

impl EndpointReader<'_> {
    pub(crate) fn read_endpoint_property(
        &mut self,
        p: &Prop,
        info: &mut Info,
        protocol_spans: &mut Vec<Span>,
        proto_only: &mut Vec<(&'static str, Span)>,
    ) {
        let key = p.key.name.as_str();
        match key {
            "prefix" => {
                if let Some(t) = one_text(p, self.diags) {
                    match literal::http_path(&t.value) {
                        Ok(_) => info.prefix = Some((t.value.clone(), p.key.span)),
                        Err(e) => err(
                            self.diags,
                            "E007",
                            t.span,
                            tr(
                                format!("`{}` isn't {}", t.value, e.en),
                                format!("`{}` bukan {}", t.value, e.id),
                            ),
                        ),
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
                        err(
                            self.diags,
                            "E508",
                            p.span,
                            tr(
                                format!("`rate {}` is written twice on this element", r.key.as_str()),
                                format!("`rate {}` ditulis dua kali di elemen ini", r.key.as_str()),
                            ),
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
                _ => err(
                    self.diags,
                    "E207",
                    p.span,
                    tr(
                        "`handler` takes one path to a `function` or `method`",
                        "`handler` butuh satu path ke `function` atau `method`",
                    ),
                ),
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
                    _ => err(
                        self.diags,
                        "E207",
                        p.span,
                        tr(format!("`{key}` takes one type"), format!("`{key}` butuh satu tipe")),
                    ),
                }
            }
            "stream" => {
                proto_only.push(("stream", p.key.span));
                if let Some((w, span)) = one_word(p, self.diags, "mode") {
                    match GrpcStream::parse(w) {
                        Some(s) => info.stream = Some(s),
                        None => err(
                            self.diags,
                            "E207",
                            span,
                            tr(
                                format!("unknown `stream {w}`; use `client`, `server`, or `bidi`"),
                                format!("`stream {w}` tidak dikenal; pakai `client`, `server`, atau `bidi`"),
                            ),
                        ),
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn check_endpoint_properties(
        &mut self,
        id_span: Span,
        protocol_spans: &[Span],
        proto_only: &[(&str, Span)],
        info: &Info,
    ) {
        match protocol_spans.len() {
            0 => err(
                self.diags,
                "E501",
                id_span,
                tr(
                    "an endpoint needs exactly one protocol line: `http`, `grpc`, `graphql`, or `event`",
                    "endpoint butuh tepat satu baris protokol: `http`, `grpc`, `graphql`, atau `event`",
                ),
            ),
            1 => {}
            _ => {
                for span in &protocol_spans[1..] {
                    err(
                        self.diags,
                        "E501",
                        *span,
                        tr(
                            "an endpoint can have only one protocol line",
                            "endpoint hanya boleh punya satu baris protokol",
                        ),
                    );
                }
            }
        }
        if let Some(proto) = &info.protocol {
            let name = proto.name();
            for (key, span) in proto_only {
                let ok = match *key {
                    "auth" | "rate" => name != "event",
                    "request" | "stream" => name == "grpc",
                    _ => name == "event",
                };
                if !ok {
                    err(
                        self.diags,
                        "E502",
                        *span,
                        tr(
                            format!("`{key}` doesn't apply to a `{name}` endpoint"),
                            format!("`{key}` tidak berlaku untuk endpoint `{name}`"),
                        ),
                    );
                }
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
                    err(
                        self.diags,
                        "E207",
                        mspan,
                        tr(
                            format!("unknown HTTP method `{mw}`; use {}", HttpMethod::WORDS.join(", ")),
                            format!(
                                "method HTTP `{mw}` tidak dikenal; pakai {}",
                                HttpMethod::WORDS.join(", ")
                            ),
                        ),
                    );
                }
                if let Err(e) = literal::http_path(&t.value) {
                    err(
                        self.diags,
                        "E007",
                        t.span,
                        tr(
                            format!("`{}` isn't {}", t.value, e.en),
                            format!("`{}` bukan {}", t.value, e.id),
                        ),
                    );
                    return None;
                }
                Some(Proto::Http {
                    method: method?,
                    path: t.value.clone(),
                    span: t.span,
                })
            }
            ("grpc", [Value::Text(s), Value::Text(r)]) => {
                let service = checked(self.diags, s, literal::external_name);
                let rpc = checked(self.diags, r, literal::external_name);
                Some(Proto::Grpc {
                    service: service?,
                    rpc: rpc?,
                })
            }
            ("graphql", [o, Value::Text(f)]) if word(o).is_some() => {
                let (ow, ospan) = word(o)?;
                let operation = GraphqlOperation::parse(ow);
                if operation.is_none() {
                    err(
                        self.diags,
                        "E207",
                        ospan,
                        tr(
                            format!("unknown GraphQL operation `{ow}`; use query, mutation, or subscription"),
                            format!("operasi GraphQL `{ow}` tidak dikenal; pakai query, mutation, atau subscription"),
                        ),
                    );
                }
                let field = checked(self.diags, f, literal::external_name);
                Some(Proto::Graphql {
                    operation: operation?,
                    field: field?,
                })
            }
            ("event", [Value::Text(n), on, q]) if word(on).is_some_and(|(w, _)| w == "on") && path(q).is_some() => {
                let name = checked(self.diags, n, literal::external_name)?;
                Some(Proto::Event {
                    name,
                    queue: path(q)?.clone(),
                })
            }
            _ => {
                let usage = match key {
                    "http" => "`http <method> \"<path>\";`",
                    "grpc" => "`grpc \"<service>\" \"<rpc>\";`",
                    "graphql" => "`graphql <operation> \"<field>\";`",
                    _ => "`event \"<nama>\" on <path-queue>;`",
                };
                err(
                    self.diags,
                    "E207",
                    p.span,
                    tr(format!("write {usage}"), format!("tulis {usage}")),
                );
                None
            }
        }
    }
}
