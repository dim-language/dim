//! Elemen dan relasi output (SPEC §16), sekaligus resolusi tipe (SPEC §8) dan aturan endpoint yang butuh path
//! (E505, E506, E507).

use crate::i18n::tr;
use std::collections::{HashMap, HashSet};

use super::Analyzer;
use super::check::{Mem, Proto};
use super::relations::RelInfo;
use crate::ast::{Kind, TypeExpr};
use crate::literal;
use crate::model::{
    self, Alias, Auth, Base, Class, Code, CodeForm, Component, Constructor, Container, ContainerRole, DataFlow, Dir,
    Element, Endpoint, Enum, Event, Field, Function, Graphql, Grpc, Http, HttpReturns, HttpThrows, Interface, MapType,
    Method, Module, NamedParam, Param, Person, Primitive, Protocol, Rate, RateKey, Record, Relation, Returns, Sets,
    Source, Spans, System, Throws, TypeRef, Union, Variant, span_out,
};

impl Analyzer<'_> {
    // -----------------------------------------------------------------------
    // Tipe (SPEC §8)
    // -----------------------------------------------------------------------

    /// Resolve ekspresi tipe dari `scope`. Melaporkan E208–E210, E306, dan E308.
    pub(crate) fn ty(&mut self, scope: Option<usize>, t: &TypeExpr) -> Option<TypeRef> {
        match t {
            TypeExpr::Primitive(i) => Primitive::parse(&i.name).map(TypeRef::Primitive),
            TypeExpr::Named(p) => {
                let idx = self.resolve(scope, p)?;
                if !self.kind(idx).is_named_type() {
                    let (path, kind) = (&self.nodes[idx].path, self.kind(idx).as_str());
                    let msg = tr(
                        format!(
                            "`{path}` is a `{kind}`, not a type; types are `record`, `enum`, `union`, `alias`, `class`, or `interface`"
                        ),
                        format!(
                            "`{path}` adalah `{kind}`, bukan tipe; tipe adalah `record`, `enum`, `union`, `alias`, `class`, atau `interface`"
                        ),
                    );
                    self.error("E306", p.span, msg);
                    return None;
                }
                Some(TypeRef::Ref(self.nodes[idx].path.clone()))
            }
            TypeExpr::List(inner, _) => Some(TypeRef::List(Box::new(self.ty(scope, inner)?))),
            TypeExpr::Optional(inner, _) => Some(TypeRef::Optional(Box::new(self.ty(scope, inner)?))),
            TypeExpr::Map { key, value, .. } => {
                let k = self.ty(scope, key);
                let v = self.ty(scope, value);
                let k = k?;
                if !self.map_key_ok(&k, 0) {
                    self.error(
                        "E308",
                        key.span(),
                        tr(
                            "a `map` key must be `string`, `int`, `uuid`, or an `enum`",
                            "key `map` harus `string`, `int`, `uuid`, atau `enum`",
                        ),
                    );
                    return None;
                }
                Some(TypeRef::Map(Box::new(MapType { key: k, value: v? })))
            }
        }
    }

    fn node_of(&self, path: &str) -> Option<usize> {
        self.by_path.get(path).copied()
    }

    /// Tipe `alias`, di-resolve sekali (E310 untuk siklus dilaporkan terpisah).
    pub(crate) fn alias_type(&mut self, idx: usize) -> Option<TypeRef> {
        if let Some(t) = self.alias_types.get(&idx) {
            return t.clone();
        }
        if !self.alias_busy.insert(idx) {
            return None;
        }
        let expr = self.info[idx].alias_type.clone();
        let t = expr.and_then(|e| self.ty(Some(idx), &e));
        self.alias_busy.remove(&idx);
        self.alias_types.insert(idx, t.clone());
        t
    }

    /// Tipe bernama di ujung rantai `alias` langsung (tanpa `[]`, `?`, atau `map`).
    fn through_aliases(&mut self, t: &TypeRef, depth: usize) -> Option<TypeRef> {
        if depth > 32 {
            return None;
        }
        if let TypeRef::Ref(p) = t
            && let Some(i) = self.node_of(p)
            && self.kind(i) == Kind::Alias
        {
            let target = self.alias_type(i)?;
            return self.through_aliases(&target, depth + 1);
        }
        Some(t.clone())
    }

    fn map_key_ok(&mut self, t: &TypeRef, depth: usize) -> bool {
        match self.through_aliases(t, depth) {
            Some(TypeRef::Primitive(Primitive::String | Primitive::Int | Primitive::Uuid)) => true,
            Some(TypeRef::Ref(p)) => self.node_of(&p).is_some_and(|i| self.kind(i) == Kind::Enum),
            // Alias yang tidak bisa di-resolve sudah dilaporkan di tempat lain.
            None => true,
            _ => false,
        }
    }

    /// Tipe `throws` di level kode harus `record`, `enum`, `union`, atau `class` (E307).
    fn code_throws(&mut self, scope: usize, t: &TypeExpr) -> Option<TypeRef> {
        let r = self.ty(Some(scope), t)?;
        let ok = match self.through_aliases(&r, 0) {
            Some(TypeRef::Ref(p)) => self
                .node_of(&p)
                .is_some_and(|i| matches!(self.kind(i), Kind::Record | Kind::Enum | Kind::Union | Kind::Class)),
            None => true,
            _ => false,
        };
        if !ok {
            self.error(
                "E307",
                t.span(),
                tr(
                    "a `throws` type must be a `record`, `enum`, `union`, or `class`",
                    "tipe `throws` harus `record`, `enum`, `union`, atau `class`",
                ),
            );
            return None;
        }
        Some(r)
    }

    // -----------------------------------------------------------------------
    // Elemen
    // -----------------------------------------------------------------------

    pub(crate) fn build(&mut self, rels: &[RelInfo]) -> (Vec<Element>, Vec<Relation>) {
        let order = self.software_order();
        for &i in &order {
            if self.kind(i) == Kind::Alias {
                self.alias_type(i);
            }
        }
        let mut elements = Vec::new();
        for &i in &order {
            if let Some(e) = self.element(i) {
                elements.push(e);
            }
        }
        self.check_endpoint_contracts(&order, &elements);
        self.check_recursion(&elements);
        let endpoints: HashMap<String, Endpoint> = elements
            .iter()
            .filter_map(|e| {
                if let Element::Endpoint(ep) = e {
                    Some((ep.base.id.clone(), ep.clone()))
                } else {
                    None
                }
            })
            .collect();
        let mut relations = Vec::new();
        let software: Vec<&RelInfo> = rels.iter().filter(|r| !self.rels[r.rel].env).collect();
        for r in software {
            if let Some(rel) = self.relation(r, &endpoints) {
                relations.push(rel);
            }
        }
        (elements, relations)
    }

    fn base(&self, i: usize) -> Base {
        let n = &self.nodes[i];
        let info = &self.info[i];
        let source = info.source.as_ref().and_then(|s| {
            let root = s.root.clone().or_else(|| self.inherited_root(i))?;
            Some(Source {
                root,
                path: s.path.clone(),
                line: s.line,
            })
        });
        Base {
            id: n.path.clone(),
            parent: n.parent.map(|p| self.nodes[p].path.clone()),
            name: n.name.as_ref().map(|t| t.value.clone()).unwrap_or_default(),
            description: info.description.clone(),
            tags: info.tags.clone(),
            source,
            meta: info.meta.clone(),
        }
    }

    fn element(&mut self, i: usize) -> Option<Element> {
        let kind = self.kind(i);
        let base = self.base(i);
        Some(match kind {
            Kind::Person => Element::Person(Person { base }),
            Kind::System => Element::System(System {
                base,
                external: self.info[i].external.is_some(),
            }),
            Kind::Container => {
                let info = &self.info[i];
                Element::Container(Container {
                    base,
                    role: info.container_role.unwrap_or(ContainerRole::Service),
                    paradigms: info.paradigms.clone(),
                    techs: info.techs.clone(),
                    external: self.is_external(i),
                    prefix: info.prefix.as_ref().map(|(p, _)| p.clone()),
                    auth: info.auth.as_ref().map(|(a, _)| a.clone()),
                    rates: info.rates.iter().map(|(r, _)| r.clone()).collect(),
                })
            }
            Kind::Component => {
                let info = &self.info[i];
                Element::Component(Component {
                    base,
                    paradigms: info.paradigms.clone(),
                    techs: info.techs.clone(),
                    prefix: info.prefix.as_ref().map(|(p, _)| p.clone()),
                    auth: info.auth.as_ref().map(|(a, _)| a.clone()),
                    rates: info.rates.iter().map(|(r, _)| r.clone()).collect(),
                })
            }
            Kind::Endpoint => Element::Endpoint(self.endpoint(i, base)?),
            k if k.is_code() => Element::Code(Code {
                base,
                form: self.code_form(i)?,
            }),
            _ => return None,
        })
    }

    /// Resolve tipe setiap member dari scope elemennya.
    fn members(&mut self, i: usize) -> Vec<ResolvedMem> {
        let mems = std::mem::take(&mut self.info[i].members);
        let code = self.kind(i).is_code();
        let mut out = Vec::new();
        for m in &mems {
            let r = match m {
                Mem::Field { id, ty, note } => self.ty(Some(i), ty).map(|ty| {
                    ResolvedMem::Field(Field {
                        id: id.clone(),
                        ty,
                        description: note.clone(),
                    })
                }),
                Mem::Variant { id, ty, note } => {
                    let t = match ty {
                        Some(t) => Some(self.ty(Some(i), t)).flatten().map(Some),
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
                Mem::Param { id, ty, note, .. } => self.ty(Some(i), ty).map(|ty| {
                    ResolvedMem::Param(Param {
                        id: id.clone(),
                        ty,
                        description: note.clone(),
                    })
                }),
                Mem::Query { id, ty, note } => self.ty(Some(i), ty).map(|ty| {
                    ResolvedMem::Query(Param {
                        id: id.clone(),
                        ty,
                        description: note.clone(),
                    })
                }),
                Mem::Header { name, ty, note } => self.ty(Some(i), ty).map(|ty| {
                    ResolvedMem::Header(NamedParam {
                        name: name.clone(),
                        ty,
                        description: note.clone(),
                    })
                }),
                Mem::Cookie { name, ty, note } => self.ty(Some(i), ty).map(|ty| {
                    ResolvedMem::Cookie(NamedParam {
                        name: name.clone(),
                        ty,
                        description: note.clone(),
                    })
                }),
                Mem::Body { ty } => self.ty(Some(i), ty).map(ResolvedMem::Body),
                Mem::Returns { status, ty, note } => {
                    let t = match ty {
                        Some(t) => self.ty(Some(i), t).map(Some),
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
                        self.code_throws(i, ty)
                    } else {
                        self.ty(Some(i), ty)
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
        self.info[i].members = mems;
        out
    }

    fn code_form(&mut self, i: usize) -> Option<CodeForm> {
        let kind = self.kind(i);
        let mems = self.members(i);
        let info = &self.info[i];
        let flag = |f: &str| info.has_flag(f);
        let visibility = info.visibility.map(|(v, _)| v);
        let fields = || {
            mems.iter()
                .filter_map(|m| {
                    if let ResolvedMem::Field(f) = m {
                        Some(f.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };
        let variants = || {
            mems.iter()
                .filter_map(|m| {
                    if let ResolvedMem::Variant(v) = m {
                        Some(v.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };
        let params = || {
            mems.iter()
                .filter_map(|m| {
                    if let ResolvedMem::Param(p) = m {
                        Some(p.clone())
                    } else {
                        None
                    }
                })
                .collect()
        };
        let returns = || {
            mems.iter().find_map(|m| match m {
                ResolvedMem::Returns { ty: Some(ty), note, .. } => Some(Returns {
                    ty: ty.clone(),
                    description: note.clone(),
                }),
                _ => None,
            })
        };
        let throws = || {
            mems.iter()
                .filter_map(|m| match m {
                    ResolvedMem::Throws { ty, note, .. } => Some(Throws {
                        ty: ty.clone(),
                        description: note.clone(),
                    }),
                    _ => None,
                })
                .collect()
        };
        Some(match kind {
            Kind::Module => CodeForm::Module(Module {}),
            Kind::Function => CodeForm::Function(Function {
                is_async: flag("async"),
                pure: flag("pure"),
                effects: flag("effects"),
                params: params(),
                returns: returns(),
                throws: throws(),
            }),
            Kind::Class => CodeForm::Class(Class {
                visibility,
                is_abstract: flag("abstract"),
                fields: fields(),
            }),
            Kind::Interface => CodeForm::Interface(Interface { visibility }),
            Kind::Method => CodeForm::Method(Method {
                is_async: flag("async"),
                visibility,
                is_static: flag("static"),
                is_abstract: flag("abstract"),
                params: params(),
                returns: returns(),
                throws: throws(),
            }),
            Kind::Constructor => CodeForm::Constructor(Constructor {
                visibility,
                params: params(),
                throws: throws(),
            }),
            Kind::Record => CodeForm::Record(Record { fields: fields() }),
            Kind::Enum => CodeForm::Enum(Enum { variants: variants() }),
            Kind::Union => CodeForm::Union(Union { variants: variants() }),
            Kind::Alias => CodeForm::Alias(Alias {
                ty: self.alias_type(i)?,
            }),
            _ => return None,
        })
    }

    // -----------------------------------------------------------------------
    // Endpoint (SPEC §10)
    // -----------------------------------------------------------------------

    /// `auth` yang berlaku: milik sendiri atau leluhur terdekat yang menulisnya.
    fn inherited_auth(&self, i: usize) -> Option<Auth> {
        let mut cur = Some(i);
        while let Some(n) = cur {
            if let Some((a, _)) = &self.info[n].auth {
                return Some(a.clone());
            }
            cur = self.nodes[n].parent;
        }
        None
    }

    /// `rate` yang berlaku, per key dari elemen terdekat yang menulisnya.
    fn inherited_rates(&self, i: usize) -> Vec<Rate> {
        let mut by_key: HashMap<RateKey, Rate> = HashMap::new();
        let mut cur = Some(i);
        while let Some(n) = cur {
            for (r, _) in &self.info[n].rates {
                by_key.entry(r.key).or_insert_with(|| r.clone());
            }
            cur = self.nodes[n].parent;
        }
        RateKey::ALL.iter().filter_map(|k| by_key.remove(k)).collect()
    }

    fn endpoint(&mut self, i: usize, base: Base) -> Option<Endpoint> {
        let handler = match self.info[i].handler.clone() {
            Some(p) => {
                let h = self.resolve(Some(i), &p)?;
                let same = self.ancestor_or_self(h, Kind::Container) == self.ancestor_or_self(i, Kind::Container);
                if !matches!(self.kind(h), Kind::Function | Kind::Method) || !same {
                    let path = &self.nodes[h].path;
                    let msg = tr(
                        format!("`handler` must point to a `function` or `method` in the same container, not {path}"),
                        format!(
                            "`handler` harus menunjuk `function` atau `method` di container yang sama, bukan {path}"
                        ),
                    );
                    self.error("E506", p.span, msg);
                    return None;
                }
                Some(self.nodes[h].path.clone())
            }
            None => None,
        };
        let mems = self.members(i);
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
        let event = matches!(self.info[i].protocol, Some(Proto::Event { .. }));
        let protocol = match self.info[i].protocol.as_ref()? {
            Proto::Http { method, path, .. } => {
                let (method, path) = (*method, path.clone());
                let mut parts = self.prefixes(i);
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
                let request = self.info[i].request.clone();
                let request = self.ty(Some(i), &request?)?;
                let (_, ty, _) = returns?;
                Protocol::Grpc(Grpc {
                    service,
                    rpc,
                    request,
                    returns: ty?,
                    stream: self.info[i].stream,
                    throws: mems
                        .iter()
                        .filter_map(|m| match m {
                            ResolvedMem::Throws {
                                code: Some(c),
                                ty,
                                note,
                                ..
                            } => Some(model::GrpcThrows {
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
                let q = self.resolve(Some(i), &queue)?;
                if !(self.kind(q) == Kind::Container && self.info[q].container_role == Some(ContainerRole::Queue)) {
                    let path = &self.nodes[q].path;
                    let msg = tr(
                        format!("an event queue must be a container with `role queue`, not {path}"),
                        format!("antrian event harus container ber-`role queue`, bukan {path}"),
                    );
                    self.error("E507", queue.span, msg);
                    return None;
                }
                let payload = self.info[i].payload.clone();
                let payload = self.ty(Some(i), &payload?)?;
                Protocol::Event(Event {
                    event: name,
                    queue: self.nodes[q].path.clone(),
                    payload,
                })
            }
        };
        Some(Endpoint {
            base,
            handler,
            auth: if event { None } else { self.inherited_auth(i) },
            rates: if event { Vec::new() } else { self.inherited_rates(i) },
            protocol,
        })
    }

    /// E505: dua endpoint di satu container dengan kontrak yang sama.
    fn check_endpoint_contracts(&mut self, order: &[usize], elements: &[Element]) {
        let built: HashMap<&str, &Endpoint> = elements
            .iter()
            .filter_map(|e| {
                if let Element::Endpoint(ep) = e {
                    Some((ep.base.id.as_str(), ep))
                } else {
                    None
                }
            })
            .collect();
        let mut seen: HashMap<(usize, String), String> = HashMap::new();
        let mut errors = Vec::new();
        for &i in order {
            let Some(ep) = built.get(self.nodes[i].path.as_str()) else {
                continue;
            };
            let Some(container) = self.ancestor_or_self(i, Kind::Container) else {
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
                errors.push((
                    self.nodes[i].id.span,
                    tr(
                        format!("the contract `{key}` is already used by `{first}` in the same container"),
                        format!("kontrak `{key}` sudah dipakai `{first}` di container yang sama"),
                    ),
                ));
            } else {
                seen.insert((container, key), self.nodes[i].path.clone());
            }
        }
        for (span, msg) in errors {
            self.error("E505", span, msg);
        }
    }

    /// E309 (record yang merujuk dirinya tanpa `[]`, `?`, atau `map`) dan E310 (alias yang merujuk dirinya).
    fn check_recursion(&mut self, elements: &[Element]) {
        let mut aliases: HashMap<String, TypeRef> = HashMap::new();
        let mut records: HashMap<String, Vec<(String, TypeRef)>> = HashMap::new();
        for e in elements {
            if let Element::Code(c) = e {
                match &c.form {
                    CodeForm::Alias(a) => {
                        aliases.insert(c.base.id.clone(), a.ty.clone());
                    }
                    CodeForm::Record(r) => {
                        records.insert(
                            c.base.id.clone(),
                            r.fields.iter().map(|f| (f.id.clone(), f.ty.clone())).collect(),
                        );
                    }
                    _ => {}
                }
            }
        }
        // Alias: ikuti semua rujukan alias di dalam tipenya.
        for (name, ty) in &aliases {
            let mut stack: Vec<String> = ty.refs().into_iter().map(str::to_string).collect();
            let mut seen = HashSet::new();
            let mut cyclic = false;
            while let Some(r) = stack.pop() {
                if r == *name {
                    cyclic = true;
                    break;
                }
                if seen.insert(r.clone())
                    && let Some(t) = aliases.get(&r)
                {
                    stack.extend(t.refs().into_iter().map(str::to_string));
                }
            }
            if cyclic && let Some(&i) = self.by_path.get(name) {
                let span = self.nodes[i].id.span;
                self.error(
                    "E310",
                    span,
                    tr(
                        format!("alias `{name}` refers to itself"),
                        format!("alias `{name}` merujuk dirinya sendiri"),
                    ),
                );
            }
        }
        // Record: rujukan langsung (tanpa pembungkus) ke record lain, lewat alias langsung juga.
        let direct = |t: &TypeRef| -> Option<String> {
            let mut cur = t.clone();
            for _ in 0..32 {
                match cur {
                    TypeRef::Ref(p) if records.contains_key(&p) => return Some(p),
                    TypeRef::Ref(p) => cur = aliases.get(&p)?.clone(),
                    _ => return None,
                }
            }
            None
        };
        let edges: HashMap<&String, Vec<(String, String)>> = records
            .iter()
            .map(|(r, fields)| {
                (
                    r,
                    fields
                        .iter()
                        .filter_map(|(f, t)| direct(t).map(|to| (f.clone(), to)))
                        .collect(),
                )
            })
            .collect();
        let mut names: Vec<&String> = records.keys().collect();
        names.sort();
        for r in names {
            for (field, to) in &edges[r] {
                let mut stack = vec![to.clone()];
                let mut seen = HashSet::new();
                let mut cyclic = false;
                while let Some(n) = stack.pop() {
                    if n == *r {
                        cyclic = true;
                        break;
                    }
                    if seen.insert(n.clone())
                        && let Some(next) = edges.get(&n)
                    {
                        stack.extend(next.iter().map(|(_, t)| t.clone()));
                    }
                }
                if cyclic && let Some(&i) = self.by_path.get(r) {
                    let span = self.nodes[i].id.span;
                    let msg = tr(
                        format!(
                            "field `{field}` makes `{r}` refer to itself without `[]`, `?`, or `map`, so its value never ends"
                        ),
                        format!(
                            "field `{field}` membuat `{r}` merujuk dirinya tanpa `[]`, `?`, atau `map`, jadi nilainya tidak pernah selesai"
                        ),
                    );
                    self.error("E309", span, msg);
                    break;
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Relasi
    // -----------------------------------------------------------------------

    fn relation(&mut self, r: &RelInfo, endpoints: &HashMap<String, Endpoint>) -> Option<Relation> {
        let scope = self.rels[r.rel].scope;
        let mut data = Vec::new();
        for (dir, t) in &r.data {
            data.push(DataFlow {
                dir: *dir,
                ty: self.ty(scope, t)?,
                derived: false,
            });
        }
        if self.kind(r.to) == Kind::Endpoint
            && let Some(ep) = endpoints.get(&self.nodes[r.to].path)
        {
            data = endpoint_data(ep, r.op);
        }
        let rel = &self.rels[r.rel];
        Some(Relation {
            id: rel.id.name.clone(),
            from: self.nodes[r.from].path.clone(),
            to: self.nodes[r.to].path.clone(),
            op: r.op,
            category: r.op.category(),
            label: rel.label.as_ref().map(|t| t.value.clone()),
            data,
            techs: r.techs.clone(),
            description: r.description.clone(),
            tags: r.tags.clone(),
            meta: r.meta.clone(),
        })
    }

    pub(crate) fn spans(&self) -> Spans {
        let mut s = Spans::default();
        for i in self.software_order() {
            s.elements
                .insert(self.nodes[i].path.clone(), span_out(self.files, self.nodes[i].span));
        }
        for r in self.rels.iter().filter(|r| !r.removed) {
            s.relations.insert(r.id.name.clone(), span_out(self.files, r.span));
        }
        for f in self.flows.iter().filter(|f| !f.removed) {
            s.flows.insert(f.id.name.clone(), span_out(self.files, f.span));
        }
        for &e in self.envs.iter().filter(|&&e| self.live(e)) {
            s.environments
                .insert(self.nodes[e].path.clone(), span_out(self.files, self.nodes[e].span));
            for d in self.descendants(e) {
                s.environments
                    .insert(self.nodes[d].path.clone(), span_out(self.files, self.nodes[d].span));
            }
        }
        for (k, span) in &self.project.spans {
            s.config.insert(k.clone(), span_out(self.files, *span));
        }
        s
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
fn endpoint_data(ep: &Endpoint, op: crate::model::Op) -> Vec<DataFlow> {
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

enum ResolvedMem {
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
        code: Option<model::GrpcCode>,
        ty: TypeRef,
        note: Option<String>,
    },
    Sets(Sets),
}
