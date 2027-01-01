//! Resolusi kontrak endpoint dan penurunan data relasi (SPEC §10).

use super::Proto;
use crate::compiler::lowering::code::members::ResolvedMem;
use crate::compiler::lowering::values::err;
use crate::compiler::lowering::{code::members::members, types::TypeResolver};
use crate::diag::Diagnostic;
use crate::i18n::tr;
use crate::literal;
use crate::model::Kind;
use crate::model::{
    Base, ContainerRole, DataFlow, Dir, Element, Endpoint, Event, Graphql, Grpc, GrpcThrows, Http, HttpReturns,
    HttpThrows, Param, Protocol, Throws, TypeRef,
};
use crate::resolution::SymbolTable;
use std::collections::HashMap;

pub(crate) fn endpoint(types: &mut TypeResolver<'_>, i: usize, base: Base) -> Option<Endpoint> {
    let handler = match types.tree.info[i].handler.clone() {
        Some(p) => {
            let h = types.resolve(Some(i), &p)?;
            let same = types.tree.symbols.ancestor_or_self(h, Kind::Container)
                == types.tree.symbols.ancestor_or_self(i, Kind::Container);
            if !matches!(types.tree.symbols.kind(h), Kind::Function | Kind::Method) || !same {
                let path = &types.tree.symbols.nodes[h].path;
                let msg = tr(
                    format!("`handler` must point to a `function` or `method` in the same container, not {path}"),
                    format!("`handler` harus menunjuk `function` atau `method` di container yang sama, bukan {path}"),
                );
                err(types.diags, "E506", p.span, msg);
                return None;
            }
            Some(types.tree.symbols.nodes[h].path.clone())
        }
        None => None,
    };
    let mems = members(types, i);
    let returns = mems.iter().find_map(|m| match m {
        ResolvedMem::Returns { status, ty, note } => Some((*status, ty.clone(), note.clone())),
        _ => None,
    });
    let params: Vec<Param> = mems
        .iter()
        .filter_map(|m| {
            if let ResolvedMem::Param(p) = m {
                Some(p.clone())
            } else {
                None
            }
        })
        .collect();
    let event = matches!(types.tree.info[i].protocol, Some(Proto::Event { .. }));
    let protocol = match types.tree.info[i].protocol.as_ref()? {
        Proto::Http { method, path, .. } => {
            let (method, path) = (*method, path.clone());
            let mut parts = types.tree.prefixes(i);
            parts.push(path.clone());
            let full_path = literal::join_http(&parts.iter().map(String::as_str).collect::<Vec<_>>());
            let (status, ty, note) = returns?;
            Protocol::Http(Http {
                method,
                path,
                full_path,
                params,
                queries: mems
                    .iter()
                    .filter_map(|m| {
                        if let ResolvedMem::Query(p) = m {
                            Some(p.clone())
                        } else {
                            None
                        }
                    })
                    .collect(),
                headers: mems
                    .iter()
                    .filter_map(|m| {
                        if let ResolvedMem::Header(p) = m {
                            Some(p.clone())
                        } else {
                            None
                        }
                    })
                    .collect(),
                cookies: mems
                    .iter()
                    .filter_map(|m| {
                        if let ResolvedMem::Cookie(p) = m {
                            Some(p.clone())
                        } else {
                            None
                        }
                    })
                    .collect(),
                body: mems.iter().find_map(|m| {
                    if let ResolvedMem::Body(t) = m {
                        Some(t.clone())
                    } else {
                        None
                    }
                }),
                returns: HttpReturns {
                    status: status?,
                    ty,
                    description: note,
                },
                throws: mems
                    .iter()
                    .filter_map(|m| match m {
                        ResolvedMem::Throws {
                            status: Some(s),
                            ty,
                            note,
                            ..
                        } => Some(HttpThrows {
                            status: *s,
                            ty: ty.clone(),
                            description: note.clone(),
                        }),
                        _ => None,
                    })
                    .collect(),
                sets: mems
                    .iter()
                    .filter_map(|m| {
                        if let ResolvedMem::Sets(s) = m {
                            Some(s.clone())
                        } else {
                            None
                        }
                    })
                    .collect(),
            })
        }
        Proto::Grpc { service, rpc } => {
            let (service, rpc) = (service.clone(), rpc.clone());
            let request = types.tree.info[i].request.clone();
            let request = types.ty(Some(i), &request?)?;
            let (_, ty, _) = returns?;
            Protocol::Grpc(Grpc {
                service,
                rpc,
                request,
                returns: ty?,
                stream: types.tree.info[i].stream,
                throws: mems
                    .iter()
                    .filter_map(|m| match m {
                        ResolvedMem::Throws {
                            code: Some(c),
                            ty,
                            note,
                            ..
                        } => Some(GrpcThrows {
                            code: *c,
                            ty: ty.clone(),
                            description: note.clone(),
                        }),
                        _ => None,
                    })
                    .collect(),
            })
        }
        Proto::Graphql { operation, field } => {
            let (operation, field) = (*operation, field.clone());
            let (_, ty, _) = returns?;
            Protocol::Graphql(Graphql {
                operation,
                field,
                params,
                returns: ty?,
                throws: mems
                    .iter()
                    .filter_map(|m| match m {
                        ResolvedMem::Throws { ty, note, .. } => Some(Throws {
                            ty: ty.clone(),
                            description: note.clone(),
                        }),
                        _ => None,
                    })
                    .collect(),
            })
        }
        Proto::Event { name, queue } => {
            let (name, queue) = (name.clone(), queue.clone());
            let q = types.resolve(Some(i), &queue)?;
            if !(types.tree.symbols.kind(q) == Kind::Container
                && types.tree.info[q].container_role == Some(ContainerRole::Queue))
            {
                let path = &types.tree.symbols.nodes[q].path;
                let msg = tr(
                    format!("an event queue must be a container with `role queue`, not {path}"),
                    format!("antrian event harus container ber-`role queue`, bukan {path}"),
                );
                err(types.diags, "E507", queue.span, msg);
                return None;
            }
            let payload = types.tree.info[i].payload.clone();
            let payload = types.ty(Some(i), &payload?)?;
            Protocol::Event(Event {
                event: name,
                queue: types.tree.symbols.nodes[q].path.clone(),
                payload,
            })
        }
    };
    Some(Endpoint {
        base,
        handler,
        auth: if event { None } else { types.tree.inherited_auth(i) },
        rates: if event {
            Vec::new()
        } else {
            types.tree.inherited_rates(i)
        },
        protocol,
    })
}

pub(crate) fn index_endpoints(elements: &[Element]) -> HashMap<&str, &Endpoint> {
    elements
        .iter()
        .filter_map(|e| match e {
            Element::Endpoint(ep) => Some((ep.base.id.as_str(), ep)),
            _ => None,
        })
        .collect()
}

/// E505: dua endpoint di satu container dengan kontrak yang sama.
pub(crate) fn check_endpoint_contracts(
    symbols: &SymbolTable,
    diags: &mut Vec<Diagnostic>,
    order: &[usize],
    built: &HashMap<&str, &Endpoint>,
) {
    let mut seen: HashMap<(usize, String), String> = HashMap::new();
    for &i in order {
        let Some(ep) = built.get(symbols.nodes[i].path.as_str()) else {
            continue;
        };
        let Some(container) = symbols.ancestor_or_self(i, Kind::Container) else {
            continue;
        };
        let key = match &ep.protocol {
            Protocol::Http(h) => {
                let shape: String = normalize_params(&h.full_path);
                format!("HTTP {} {shape}", h.method.as_str().to_uppercase())
            }
            Protocol::Grpc(g) => format!("gRPC {}/{}", g.service, g.rpc),
            Protocol::Graphql(g) => format!("GraphQL {} {}", g.operation.as_str(), g.field),
            Protocol::Event(e) => format!("event {} on {}", e.event, e.queue),
        };
        if let Some(first) = seen.get(&(container, key.clone())) {
            err(
                diags,
                "E505",
                symbols.nodes[i].id.span,
                tr(
                    format!("the contract `{key}` is already used by `{first}` in the same container"),
                    format!("kontrak `{key}` sudah dipakai `{first}` di container yang sama"),
                ),
            );
        } else {
            seen.insert((container, key), symbols.nodes[i].path.clone());
        }
    }
}

/// `{id}` dan `{orderId}` dianggap sama saat membandingkan rute.
fn normalize_params(path: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in path.chars() {
        match c {
            '{' => {
                inside = true;
                out.push_str("{}");
            }
            '}' => inside = false,
            _ if inside => {}
            _ => out.push(c),
        }
    }
    out
}

/// Data relasi ke endpoint, dari kontraknya (SPEC §10.8).
pub(crate) fn endpoint_data(ep: &Endpoint, op: crate::model::Op) -> Vec<DataFlow> {
    let mut push: Vec<TypeRef> = Vec::new();
    let mut pull: Vec<TypeRef> = Vec::new();
    match &ep.protocol {
        Protocol::Http(h) => {
            push.extend(h.params.iter().map(|p| p.ty.clone()));
            push.extend(h.body.clone());
            pull.extend(h.returns.ty.clone());
        }
        Protocol::Grpc(g) => {
            push.push(g.request.clone());
            pull.push(g.returns.clone());
        }
        Protocol::Graphql(g) => {
            push.extend(g.params.iter().map(|p| p.ty.clone()));
            pull.push(g.returns.clone());
        }
        Protocol::Event(e) => {
            if op == crate::model::Op::Subscribe {
                pull.push(e.payload.clone());
            } else {
                push.push(e.payload.clone());
            }
        }
    }
    let mut out = Vec::new();
    for (dir, list) in [(Dir::Push, push), (Dir::Pull, pull)] {
        let mut seen: Vec<TypeRef> = Vec::new();
        for t in list {
            if !seen.contains(&t) {
                seen.push(t.clone());
                out.push(DataFlow {
                    dir,
                    ty: t,
                    derived: true,
                });
            }
        }
    }
    out
}
