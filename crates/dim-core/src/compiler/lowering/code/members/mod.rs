//! Deklarasi member unit kode dan kontrak endpoint (SPEC §7.4, §10).

mod resolve;

use crate::ast::{Kind, Member, TypeExpr, Value};
use crate::compiler::lowering::article;
use crate::compiler::lowering::element::Info;
use crate::compiler::lowering::endpoint::Proto;
use crate::compiler::lowering::values::{check_id, checked, err, ident, text, type_value, word};
use crate::diag::{Diagnostic, Span};
use crate::i18n::tr;
use crate::literal;
use crate::model::{GrpcCode, HttpMethod, SetsTarget};
use crate::resolution::SymbolTable;
pub(crate) use resolve::{ResolvedMem, members};

pub(crate) enum Mem {
    Field {
        meta: Option<serde_json::Map<String, serde_json::Value>>,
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

pub(crate) struct MemberRules<'a> {
    pub symbols: &'a SymbolTable,
    pub diags: &'a mut Vec<Diagnostic>,
}

impl MemberRules<'_> {
    pub(crate) fn member(&mut self, kind: Kind, proto: Option<&Proto>, m: &Member) -> Option<Mem> {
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
                err(
                    self.diags,
                    "E502",
                    m.key.span,
                    tr(
                        format!("`{kw}` doesn't apply to a `{name}` endpoint"),
                        format!("`{kw}` tidak berlaku untuk endpoint `{name}`"),
                    ),
                );
            } else {
                err(
                    self.diags,
                    "E302",
                    m.key.span,
                    tr(
                        format!("member `{kw}` doesn't apply to a `{}`", kind.as_str()),
                        format!("member `{kw}` tidak berlaku di `{}`", kind.as_str()),
                    ),
                );
            }
            return None;
        }
        let http = matches!(proto, Some(Proto::Http { .. }));
        let grpc = matches!(proto, Some(Proto::Grpc { .. }));
        let usage = |s: &str| tr(format!("write `{}`", english_placeholders(s)), format!("tulis `{s}`"));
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
                    err(self.diags, "E207", m.span, usage(&form.replace("<member>", kw)));
                    return None;
                };
                if !check_id(&id.name, id.span, self.diags) {
                    return None;
                }
                let note = note.map(|t| t.value);
                if kw == "variant" {
                    if kind == Kind::Enum && m.ty.is_some() {
                        err(
                            self.diags,
                            "E302",
                            m.span,
                            tr(
                                "an `enum` variant has no type; use a `union` for choices that carry data",
                                "variant `enum` tidak bertipe; pakai `union` untuk pilihan yang membawa data",
                            ),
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
                    err(self.diags, "E207", m.span, usage(&format!("{kw} {}: <tipe>;", id.name)));
                    return None;
                };
                Some(match kw {
                    "field" => {
                        let meta = match &m.body {
                            None => None,
                            Some(block) => match block.stmts.as_slice() {
                                [crate::ast::Stmt::Prop(p)] if p.key.name == "meta" && kind == Kind::Record => {
                                    crate::compiler::lowering::values::meta(p, self.diags)
                                }
                                _ => {
                                    err(
                                        self.diags,
                                        "E009",
                                        block.span,
                                        tr(
                                            "a record field block requires exactly one meta object",
                                            "blok field record harus berisi tepat satu objek meta",
                                        ),
                                    );
                                    return None;
                                }
                            },
                        };
                        Mem::Field {
                            id: id.name,
                            ty,
                            note,
                            meta,
                        }
                    }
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
                    err(
                        self.diags,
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
                let name = checked(self.diags, name, check)?;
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
                    err(self.diags, "E207", m.span, usage("body <tipe>;"));
                    None
                }
            },
            "returns" => {
                if m.ty.is_some() {
                    err(
                        self.diags,
                        "E207",
                        m.span,
                        tr("`returns` is written without `:`", "`returns` ditulis tanpa `:`"),
                    );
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
                            err(
                                self.diags,
                                "E207",
                                m.span,
                                usage("returns <status> [<tipe>] [\"<catatan>\"];"),
                            );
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
                            err(self.diags, "E207", m.span, usage("returns <tipe> [\"<catatan>\"];"));
                            None
                        }
                    }
                }
            }
            "throws" => {
                if m.ty.is_some() {
                    err(
                        self.diags,
                        "E207",
                        m.span,
                        tr("`throws` is written without `:`", "`throws` ditulis tanpa `:`"),
                    );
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
                            err(
                                self.diags,
                                "E207",
                                m.span,
                                usage("throws <status> <tipe> [\"<catatan>\"];"),
                            );
                            None
                        }
                    }
                } else if grpc {
                    match vals {
                        [c, t] if word(c).is_some() && type_value(t).is_some() => {
                            let (cw, cspan) = word(c)?;
                            let Some(code) = GrpcCode::parse(cw) else {
                                err(
                                    self.diags,
                                    "E504",
                                    cspan,
                                    tr(
                                        format!("unknown gRPC status code `{cw}`"),
                                        format!("kode status gRPC `{cw}` tidak dikenal"),
                                    ),
                                );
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
                            err(
                                self.diags,
                                "E207",
                                m.span,
                                usage("throws <kode> <tipe> [\"<catatan>\"];"),
                            );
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
                            err(self.diags, "E207", m.span, usage("throws <tipe> [\"<catatan>\"];"));
                            None
                        }
                    }
                }
            }
            _ => {
                // The first string is the required cookie/header name.
                let (vals, note) = if m.values.len() == 3 {
                    split_note(&m.values)
                } else {
                    (m.values.as_slice(), None)
                };
                match vals {
                    [t, Value::Text(n)] if word(t).is_some() && m.ty.is_none() => {
                        let (tw, tspan) = word(t)?;
                        let Some(target) = SetsTarget::parse(tw) else {
                            err(
                                self.diags,
                                "E207",
                                tspan,
                                tr(
                                    "`sets` is followed by `cookie` or `header`",
                                    "`sets` diikuti `cookie` atau `header`",
                                ),
                            );
                            return None;
                        };
                        let check = if target == SetsTarget::Header {
                            literal::header_name
                        } else {
                            literal::cookie_name
                        };
                        let name = checked(self.diags, n, check)?;
                        Some(Mem::Sets { target, name, note })
                    }
                    _ => {
                        err(
                            self.diags,
                            "E207",
                            m.span,
                            usage("sets cookie|header \"<nama>\" [\"<catatan>\"];"),
                        );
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
            err(
                self.diags,
                "E504",
                span,
                tr(
                    format!("an HTTP `{what}` status must be {lo}–{hi}"),
                    format!("status `{what}` HTTP harus {lo}–{hi}"),
                ),
            );
            None
        }
    }

    pub(crate) fn check_member_counts(&mut self, idx: usize, kind: Kind, info: &Info) {
        let id_span = self.symbols.nodes[idx].id.span;
        let variants = info.members.iter().filter(|m| matches!(m, Mem::Variant { .. })).count();
        let written_variants = self.symbols.nodes[idx]
            .members
            .iter()
            .filter(|m| m.key.name == "variant")
            .count();
        if kind == Kind::Enum && written_variants == 0 {
            err(
                self.diags,
                "E302",
                id_span,
                tr(
                    "an `enum` needs at least one `variant`",
                    "`enum` butuh minimal satu `variant`",
                ),
            );
        }
        if kind == Kind::Union && written_variants < 2 && variants == written_variants {
            err(
                self.diags,
                "E302",
                id_span,
                tr(
                    "a `union` needs at least two `variant`s",
                    "`union` butuh minimal dua `variant`",
                ),
            );
        }
        if kind != Kind::Endpoint {
            return;
        }
        let has_returns = self.symbols.nodes[idx].members.iter().any(|m| m.key.name == "returns");
        let has = |k: &str| k == "returns" && has_returns;
        match &info.protocol {
            Some(Proto::Http { method, .. }) => {
                if !has("returns") {
                    err(
                        self.diags,
                        "E205",
                        id_span,
                        tr(
                            "an HTTP endpoint must have `returns <status> [<type>]`",
                            "endpoint HTTP wajib punya `returns <status> [<tipe>]`",
                        ),
                    );
                }
                if matches!(method, HttpMethod::Get | HttpMethod::Head)
                    && let Some(b) = self.symbols.nodes[idx].members.iter().find(|m| m.key.name == "body")
                {
                    let span = b.key.span;
                    err(
                        self.diags,
                        "E509",
                        span,
                        tr(
                            format!(
                                "{} `{}` endpoint can't have a `body`",
                                article(method.as_str()),
                                method.as_str()
                            ),
                            format!("endpoint `{}` tidak boleh punya `body`", method.as_str()),
                        ),
                    );
                }
            }
            Some(Proto::Grpc { .. }) => {
                if self.symbols.prop(idx, "request").is_none() {
                    err(
                        self.diags,
                        "E205",
                        id_span,
                        tr(
                            "a gRPC endpoint must have a `request`",
                            "endpoint gRPC wajib punya `request`",
                        ),
                    );
                }
                if !has("returns") {
                    err(
                        self.diags,
                        "E205",
                        id_span,
                        tr(
                            "a gRPC endpoint must have `returns`",
                            "endpoint gRPC wajib punya `returns`",
                        ),
                    );
                }
            }
            Some(Proto::Graphql { .. }) if !has("returns") => {
                err(
                    self.diags,
                    "E205",
                    id_span,
                    tr(
                        "a GraphQL endpoint must have `returns`",
                        "endpoint GraphQL wajib punya `returns`",
                    ),
                );
            }
            Some(Proto::Event { .. }) if self.symbols.prop(idx, "payload").is_none() => {
                err(
                    self.diags,
                    "E205",
                    id_span,
                    tr(
                        "an event endpoint must have a `payload`",
                        "endpoint event wajib punya `payload`",
                    ),
                );
            }
            _ => {}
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

/// Bentuk penulisan dengan placeholder bahasa Inggris, untuk pesan `tulis …` dalam dua bahasa.
fn english_placeholders(form: &str) -> String {
    [
        ("<tipe>", "<type>"),
        ("<catatan>", "<note>"),
        ("<nama>", "<name>"),
        ("<kode>", "<code>"),
        ("<jumlah>", "<limit>"),
        ("<durasi>", "<duration>"),
        ("<operasi>", "<operation>"),
    ]
    .iter()
    .fold(form.to_string(), |acc, (id, en)| acc.replace(id, en))
}
