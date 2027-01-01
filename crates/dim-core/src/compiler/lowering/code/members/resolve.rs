//! Resolusi rujukan tipe pada member.

use super::Mem;
use crate::compiler::lowering::types::TypeResolver;
use crate::model::{Field, GrpcCode, NamedParam, Param, Sets, TypeRef, Variant};

pub(crate) enum ResolvedMem {
    Field(Field),
    Variant(Variant),
    Param(Param),
    Query(Param),
    Header(NamedParam),
    Cookie(NamedParam),
    Body(TypeRef),
    Returns {
        status: Option<u16>,
        ty: Option<TypeRef>,
        note: Option<String>,
    },
    Throws {
        status: Option<u16>,
        code: Option<GrpcCode>,
        ty: TypeRef,
        note: Option<String>,
    },
    Sets(Sets),
}

/// Resolve tipe setiap member dari scope elemennya.
pub(crate) fn members(types: &mut TypeResolver<'_>, i: usize) -> Vec<ResolvedMem> {
    let mems = &types.tree.info[i].members;
    let code = types.tree.symbols.kind(i).is_code();
    let mut out = Vec::new();
    for m in mems {
        let r = match m {
            Mem::Field { id, ty, note, meta } => types.ty(Some(i), ty).map(|ty| {
                ResolvedMem::Field(Field {
                    meta: meta.clone(),
                    id: id.clone(),
                    ty,
                    description: note.clone(),
                })
            }),
            Mem::Variant { id, ty, note } => {
                let t = match ty {
                    Some(t) => Some(types.ty(Some(i), t)).flatten().map(Some),
                    None => Some(None),
                };
                t.map(|ty| {
                    ResolvedMem::Variant(Variant {
                        id: id.clone(),
                        ty,
                        description: note.clone(),
                    })
                })
            }
            Mem::Param { id, ty, note, .. } => types.ty(Some(i), ty).map(|ty| {
                ResolvedMem::Param(Param {
                    id: id.clone(),
                    ty,
                    description: note.clone(),
                })
            }),
            Mem::Query { id, ty, note } => types.ty(Some(i), ty).map(|ty| {
                ResolvedMem::Query(Param {
                    id: id.clone(),
                    ty,
                    description: note.clone(),
                })
            }),
            Mem::Header { name, ty, note } => types.ty(Some(i), ty).map(|ty| {
                ResolvedMem::Header(NamedParam {
                    name: name.clone(),
                    ty,
                    description: note.clone(),
                })
            }),
            Mem::Cookie { name, ty, note } => types.ty(Some(i), ty).map(|ty| {
                ResolvedMem::Cookie(NamedParam {
                    name: name.clone(),
                    ty,
                    description: note.clone(),
                })
            }),
            Mem::Body { ty } => types.ty(Some(i), ty).map(ResolvedMem::Body),
            Mem::Returns { status, ty, note } => {
                let t = match ty {
                    Some(t) => types.ty(Some(i), t).map(Some),
                    None => Some(None),
                };
                t.map(|ty| ResolvedMem::Returns {
                    status: *status,
                    ty,
                    note: note.clone(),
                })
            }
            Mem::Throws {
                status,
                code: grpc,
                ty,
                note,
                ..
            } => {
                let t = if code {
                    types.code_throws(i, ty)
                } else {
                    types.ty(Some(i), ty)
                };
                t.map(|ty| ResolvedMem::Throws {
                    status: *status,
                    code: *grpc,
                    ty,
                    note: note.clone(),
                })
            }
            Mem::Sets { target, name, note } => Some(ResolvedMem::Sets(Sets {
                target: *target,
                name: name.clone(),
                description: note.clone(),
            })),
        };
        if let Some(r) = r {
            out.push(r);
        }
    }

    out
}
