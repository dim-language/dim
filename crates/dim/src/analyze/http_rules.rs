//! Endpoint HTTP (SPEC §13): atribut endpoint, `auth`/`rate`/`prefix`, pewarisan ke endpoint,
//! dan kontrak yang dipakai relasi untuk mengisi `op`, label, dan `data`.

use std::collections::{HashMap, HashSet};

use super::Analyzer;
use crate::ast::{Attribute, Kind, Value};
use crate::code::{self, TypeDoc};
use crate::diag::Span;
use crate::http::{
    self, AUTH_SCHEMES, Auth, HttpDefaults, HttpDetail, Inherited, METHODS, NamedType, RATE_KEYS, Rate, SCOPE_ATTRS,
    SetItem,
};
use crate::model::{DataFlow, Dir};

/// Nilai HTTP yang ditulis di satu elemen, sebelum pewarisan.
#[derive(Default)]
pub(super) struct HttpAttrs {
    route: Option<Route>,
    query: Vec<NamedType>,
    headers: Vec<NamedType>,
    cookies: Vec<NamedType>,
    body: Option<(TypeDoc, Span)>,
    status: Option<u16>,
    sets: Vec<SetItem>,
    prefix: Option<(String, Span)>,
    auth: Option<Auth>,
    rate: Vec<Rate>,
    /// Span kunci `auth`/`rate`/`prefix`, untuk W043.
    scope_spans: Vec<Span>,
    /// Setiap `throws` yang ditulis: span atribut dan statusnya kalau ditulis sebagai bilangan.
    pub(super) throws: Vec<(Span, Option<(u32, Span)>)>,
    /// Span setiap `param`, untuk E063.
    pub(super) params: Vec<(String, Span)>,
}

#[derive(Clone)]
struct Route {
    method: String,
    path: String,
    /// Span nilai path, tempat E063/E065 dilaporkan.
    span: Span,
}

/// Bagian kontrak endpoint yang dipakai relasi ke endpoint itu (§13.5).
pub(super) struct Contract {
    pub(super) label: String,
    pub(super) data: Vec<DataFlow>,
}

impl Analyzer<'_, '_> {
    pub(super) fn is_endpoint(&self, node: usize) -> bool {
        self.nodes[node].kind == Kind::Code && self.nodes[node].code.form.as_deref() == Some("endpoint")
    }

    /// Atribut di `http::ENDPOINT_ATTRS` dan `http::SCOPE_ATTRS`. Jenis elemen sudah dicek pemanggil;
    /// kecocokan dengan `form` dicek di `finish_code`.
    pub(super) fn http_attr(&mut self, node: usize, a: &Attribute, block_seen: &mut HashSet<String>) {
        let key = a.key.name.as_str();
        let repeatable = matches!(key, "query" | "header" | "cookie" | "sets" | "rate");
        if !repeatable && !self.first_write(node, a, block_seen) {
            return;
        }
        if self.nodes[node].kind == Kind::Code {
            self.nodes[node].code_attrs.push(key, a.key.span);
        }
        if SCOPE_ATTRS.contains(&key) {
            self.nodes[node].http.scope_spans.push(a.key.span);
        }
        match key {
            "http" => self.route_attr(node, a),
            "query" | "header" | "cookie" => self.named_attr(node, a),
            "body" => match code::parse_type_doc(a) {
                Ok(t) => self.nodes[node].http.body = Some((t, a.span)),
                Err(d) => self.diags.push(d),
            },
            "status" => match a.values.as_slice() {
                [Value::Int(n)] if (200..=399).contains(&n.value) => {
                    self.nodes[node].http.status = Some(n.value as u16);
                }
                [Value::Int(n)] => self.error(
                    "E064",
                    n.span,
                    format!("`status` adalah status sukses, jadi harus 200–399, bukan {}", n.value),
                ),
                _ => self.error(
                    "E032",
                    a.span,
                    "`status` ditulis `status <bilangan>`, mis. `status 201`",
                ),
            },
            "sets" => self.sets_attr(node, a),
            "auth" => self.auth_attr(node, a),
            "rate" => self.rate_attr(node, a),
            "prefix" => {
                if let Some(p) = self.one_string(a) {
                    if let Err(msg) = http::placeholders(&p) {
                        self.error("E062", a.values[0].span(), msg);
                    }
                    self.nodes[node].http.prefix = Some((p, a.values[0].span()));
                }
            }
            _ => unreachable!(),
        }
    }

    /// `http <METHOD> "<path>"`
    fn route_attr(&mut self, node: usize, a: &Attribute) {
        let [Value::Ident(method), Value::Str(path)] = a.values.as_slice() else {
            return self.error(
                "E032",
                a.span,
                "`http` ditulis `http <METHOD> \"<path>\"`, mis. `http POST \"/login\"`",
            );
        };
        if !METHODS.contains(&method.name.as_str()) {
            let upper = method.name.to_ascii_uppercase();
            let hint = if METHODS.contains(&upper.as_str()) {
                format!("; method ditulis huruf besar: `{upper}`")
            } else {
                format!(" (dikenal: {})", METHODS.join(", "))
            };
            self.error(
                "E061",
                method.span,
                format!("method `{}` tidak dikenal{hint}", method.name),
            );
        }
        if let Err(msg) = http::placeholders(&path.value) {
            self.error("E062", path.span, msg);
        }
        self.nodes[node].http.route = Some(Route {
            method: method.name.clone(),
            path: path.value.clone(),
            span: path.span,
        });
    }

    /// `query|header|cookie "<nama>" "<tipe>" ["<keterangan>"]`
    fn named_attr(&mut self, node: usize, a: &Attribute) {
        let key = a.key.name.as_str();
        let item = match a.values.as_slice() {
            [Value::Str(name), Value::Str(ty)] => NamedType {
                name: name.value.clone(),
                ty: ty.value.clone(),
                description: None,
            },
            [Value::Str(name), Value::Str(ty), Value::Str(desc)] => NamedType {
                name: name.value.clone(),
                ty: ty.value.clone(),
                description: Some(desc.value.clone()),
            },
            _ => {
                return self.error(
                    "E032",
                    a.span,
                    format!("`{key}` ditulis `{key} \"<nama>\" \"<tipe>\" [\"<keterangan>\"]`"),
                );
            }
        };
        let amends = self.amends;
        let http = &mut self.nodes[node].http;
        let list = match key {
            "query" => &mut http.query,
            "header" => &mut http.headers,
            _ => &mut http.cookies,
        };
        let same = |x: &NamedType| {
            if key == "header" {
                x.name.eq_ignore_ascii_case(&item.name)
            } else {
                x.name == item.name
            }
        };
        match list.iter().position(same) {
            Some(i) if amends => list[i] = item,
            Some(_) => self.error(
                "E036",
                a.span,
                format!("{key} `{}` ditulis lebih dari sekali", item.name),
            ),
            None => list.push(item),
        }
    }

    /// `sets cookie|header "<nama>" ["<keterangan>"]`
    fn sets_attr(&mut self, node: usize, a: &Attribute) {
        let (kind, name, description) = match a.values.as_slice() {
            [Value::Ident(k), Value::Str(n)] => (k, n, None),
            [Value::Ident(k), Value::Str(n), Value::Str(d)] => (k, n, Some(d.value.clone())),
            _ => {
                return self.error(
                    "E032",
                    a.span,
                    "`sets` ditulis `sets cookie \"<nama>\" [\"<keterangan>\"]` atau `sets header …`",
                );
            }
        };
        if !matches!(kind.name.as_str(), "cookie" | "header") {
            return self.error(
                "E032",
                kind.span,
                format!("`sets` hanya untuk `cookie` atau `header`, bukan `{}`", kind.name),
            );
        }
        let item = SetItem {
            kind: kind.name.clone(),
            name: name.value.clone(),
            description,
        };
        let amends = self.amends;
        let sets = &mut self.nodes[node].http.sets;
        match sets.iter().position(|x| x.kind == item.kind && x.name == item.name) {
            Some(i) if amends => sets[i] = item,
            _ => sets.push(item),
        }
    }

    /// `auth <skema> ["<syarat>" ...]`
    fn auth_attr(&mut self, node: usize, a: &Attribute) {
        let Some((Value::Ident(scheme), rest)) = a.values.split_first() else {
            return self.error(
                "E032",
                a.span,
                "`auth` ditulis `auth <skema> [\"<syarat>\" ...]`, mis. `auth bearer` atau `auth none`",
            );
        };
        let requires: Option<Vec<String>> = rest
            .iter()
            .map(|v| match v {
                Value::Str(s) => Some(s.value.clone()),
                _ => None,
            })
            .collect();
        let Some(requires) = requires else {
            return self.error(
                "E032",
                a.span,
                "syarat `auth` ditulis sebagai string, mis. `auth bearer \"owner\"`",
            );
        };
        if scheme.name == "none" && !requires.is_empty() {
            return self.error(
                "E032",
                a.span,
                "`auth none` berarti publik, jadi tidak boleh punya syarat",
            );
        }
        if !AUTH_SCHEMES.contains(&scheme.name.as_str()) {
            self.warning(
                "W040",
                scheme.span,
                format!(
                    "skema auth `{}` tidak dikenal (dikenal: {})",
                    scheme.name,
                    AUTH_SCHEMES.join(", ")
                ),
            );
        }
        self.nodes[node].http.auth = Some(Auth {
            scheme: scheme.name.clone(),
            requires,
        });
    }

    /// `rate <kunci> "<n>/<jendela>"`
    fn rate_attr(&mut self, node: usize, a: &Attribute) {
        let [Value::Ident(key), Value::Str(value)] = a.values.as_slice() else {
            return self.error(
                "E032",
                a.span,
                "`rate` ditulis `rate <kunci> \"<jumlah>/<jendela>\"`, mis. `rate ip \"5/1m\"`",
            );
        };
        if !RATE_KEYS.contains(&key.name.as_str()) {
            self.warning(
                "W041",
                key.span,
                format!(
                    "kunci rate `{}` tidak dikenal (dikenal: {})",
                    key.name,
                    RATE_KEYS.join(", ")
                ),
            );
        }
        let Some((limit, window)) = http::parse_rate(&value.value) else {
            return self.error(
                "E064",
                value.span,
                format!(
                    "format rate `{}` salah; tulis `\"<jumlah>/<jendela>\"` dengan satuan s, m, h, atau d, mis. `\"5/1m\"`",
                    value.value
                ),
            );
        };
        let rate = Rate {
            key: key.name.clone(),
            limit,
            window,
        };
        let amends = self.amends;
        let rates = &mut self.nodes[node].http.rate;
        match rates.iter().position(|r| r.key == rate.key) {
            Some(i) if amends => rates[i] = rate,
            Some(_) => self.error("E036", a.span, format!("rate `{}` ditulis lebih dari sekali", key.name)),
            None => rates.push(rate),
        }
    }

    /// Pengecekan endpoint yang butuh seluruh isi elemen (dipanggil dari `finish_code`).
    pub(super) fn finish_endpoint(&mut self, idx: usize) {
        let route = self.nodes[idx].http.route.clone();
        // `http` yang salah bentuk sudah dilaporkan sebagai E032; jangan tambah E060.
        if route.is_none() && !self.nodes[idx].seen_attrs.contains("http") {
            self.error(
                "E060",
                self.nodes[idx].id_span,
                format!(
                    "endpoint `{}` belum punya `http`, mis. `http GET \"/orders/{{id}}\"`",
                    self.nodes[idx].path
                ),
            );
        }

        let parent = self.nodes[idx].parent;
        let placed = parent.is_some_and(|p| {
            self.nodes[p].kind == Kind::Component
                || matches!(self.nodes[p].code.form.as_deref(), Some("module" | "class"))
        });
        if !placed {
            self.warning(
                "W021",
                self.nodes[idx].id_span,
                "`form endpoint` sebaiknya berada langsung di dalam `component`, atau di dalam `code` dengan form module atau class",
            );
        }

        for (span, status) in self.nodes[idx].http.throws.clone() {
            match status {
                None => self.error(
                    "E032",
                    span,
                    "`throws` di endpoint ditulis dengan status HTTP sebagai bilangan, mis. `throws 404 \"Order tidak ditemukan\"`",
                ),
                Some((n, nspan)) if !(400..=599).contains(&n) => self.error(
                    "E064",
                    nspan,
                    format!("status `throws` harus 400–599, bukan {n}"),
                ),
                Some(_) => {}
            }
        }

        if let (Some(route), Some((_, span))) = (&route, &self.nodes[idx].http.body)
            && matches!(route.method.as_str(), "GET" | "HEAD")
        {
            let msg = format!(
                "`body` pada endpoint `{}` biasanya diabaikan server dan proxy",
                route.method
            );
            self.warning("W042", *span, msg);
        }
    }

    /// `throws <status>` hanya bermakna di endpoint.
    pub(super) fn reject_status_throws(&mut self, idx: usize, form: &str) {
        for (span, status) in self.nodes[idx].http.throws.clone() {
            if status.is_some() {
                self.error(
                    "E032",
                    span,
                    format!(
                        "status HTTP di `throws` hanya untuk `form endpoint`; di `form {form}`, tulis tipe error sebagai string"
                    ),
                );
            }
        }
    }

    /// Pewarisan `prefix`/`auth`/`rate` ke setiap endpoint (§13.4), E063, E065, dan W043.
    /// Hasilnya disimpan di `code.http` supaya relasi bisa memakainya.
    pub(super) fn resolve_endpoints(&mut self) {
        let live = |a: &Self, i: usize| a.nodes[i].removed.is_none();
        let endpoints: Vec<usize> = (0..self.nodes.len())
            .filter(|&i| live(self, i) && self.is_endpoint(i))
            .collect();

        let mut covers_endpoint = vec![false; self.nodes.len()];
        for &e in &endpoints {
            let mut cur = self.nodes[e].parent;
            while let Some(p) = cur {
                covers_endpoint[p] = true;
                cur = self.nodes[p].parent;
            }
        }
        for (i, covers) in covers_endpoint.into_iter().enumerate() {
            if covers || !live(self, i) || self.is_endpoint(i) {
                continue;
            }
            for span in self.nodes[i].http.scope_spans.clone() {
                let msg = format!(
                    "`{}` tidak punya endpoint di bawahnya, jadi atribut ini tidak berlaku untuk apa pun",
                    self.nodes[i].path
                );
                self.warning("W043", span, msg);
            }
        }

        // (container, method, bentuk path) -> path lengkap endpoint pertama.
        let mut routes: HashMap<(Option<usize>, String, String), String> = HashMap::new();
        for e in endpoints {
            let Some(route) = self.nodes[e].http.route.clone() else {
                continue;
            };
            let mut chain = vec![e];
            while let Some(p) = self.nodes[*chain.last().unwrap()].parent {
                chain.push(p);
            }
            chain.reverse();

            let prefixes: Vec<String> = chain
                .iter()
                .filter_map(|&i| self.nodes[i].http.prefix.as_ref().map(|(p, _)| p.clone()))
                .collect();
            let prefix_refs: Vec<&str> = prefixes.iter().map(String::as_str).collect();
            let path = http::join_path(&prefix_refs, &route.path);
            self.check_placeholders(e, &prefixes, &route, &path);

            let auth = chain.iter().rev().find_map(|&i| {
                self.nodes[i].http.auth.clone().map(|value| Inherited {
                    value,
                    from: self.nodes[i].path.clone(),
                })
            });
            let mut rate: Vec<Inherited<Rate>> = Vec::new();
            for &i in chain.iter().rev() {
                for r in &self.nodes[i].http.rate {
                    if !rate.iter().any(|x| x.value.key == r.key) {
                        rate.push(Inherited {
                            value: r.clone(),
                            from: self.nodes[i].path.clone(),
                        });
                    }
                }
            }
            rate.sort_by(|a, b| http::rate_order(&a.value.key).cmp(&http::rate_order(&b.value.key)));

            let container = chain.iter().copied().find(|&i| self.nodes[i].kind == Kind::Container);
            let key = (container, route.method.clone(), http::route_shape(&path));
            if let Some(first) = routes.get(&key) {
                let msg = format!(
                    "`{} {path}` sudah dipakai endpoint lain di container yang sama (`{first}`)",
                    route.method
                );
                self.error("E065", route.span, msg);
            } else {
                routes.insert(key, self.nodes[e].path.clone());
            }

            let h = &self.nodes[e].http;
            let detail = HttpDetail {
                method: route.method.clone(),
                path,
                status: h.status.unwrap_or(200),
                auth,
                rate,
                query: h.query.clone(),
                headers: h.headers.clone(),
                cookies: h.cookies.clone(),
                body: h.body.as_ref().map(|(t, _)| t.clone()),
                sets: h.sets.clone(),
            };
            self.nodes[e].code.http = Some(detail);
        }
    }

    /// E063: placeholder di path lengkap dan `param` endpoint harus berpasangan satu-satu.
    /// Dilewati kalau ada path yang sudah salah tulis (E062), supaya error tidak berlipat.
    fn check_placeholders(&mut self, e: usize, prefixes: &[String], route: &Route, full: &str) {
        let mut holes = Vec::new();
        for p in prefixes.iter().map(String::as_str).chain([route.path.as_str()]) {
            match http::placeholders(p) {
                Ok(h) => holes.extend(h),
                Err(_) => return,
            }
        }
        let mut seen = HashSet::new();
        for h in &holes {
            if !seen.insert(h.as_str()) {
                let msg = format!("placeholder `{{{h}}}` muncul lebih dari sekali di path `{full}`");
                self.error("E063", route.span, msg);
            }
        }
        let params: Vec<String> = self.nodes[e].code.params.iter().map(|p| p.name.clone()).collect();
        for h in &holes {
            if !params.contains(h) {
                let msg = format!("placeholder `{{{h}}}` di path `{full}` belum punya `param {h} \"<tipe>\"`");
                self.error("E063", route.span, msg);
            }
        }
        for name in params {
            if holes.contains(&name) {
                continue;
            }
            let span = self.nodes[e]
                .http
                .params
                .iter()
                .rev()
                .find(|(n, _)| *n == name)
                .map_or(self.nodes[e].id_span, |(_, s)| *s);
            let msg = format!("`param {name}` tidak punya placeholder `{{{name}}}` di path `{full}`");
            self.error("E063", span, msg);
        }
    }

    /// Kontrak endpoint untuk relasi yang menuju `node` (§13.5), kalau `node` endpoint.
    pub(super) fn contract(&self, node: usize) -> Option<Contract> {
        let http = self.nodes[node].code.http.as_ref()?;
        let mut data = Vec::new();
        if let Some(body) = &http.body {
            data.push(DataFlow {
                dir: Dir::Push,
                payload: vec![body.ty.clone()],
            });
        }
        if let Some(ret) = &self.nodes[node].code.returns {
            data.push(DataFlow {
                dir: Dir::Pull,
                payload: vec![ret.ty.clone()],
            });
        }
        Some(Contract {
            label: format!("{} {}", http.method, http.path),
            data,
        })
    }

    /// `httpDefaults` untuk output: nilai yang ditulis di elemen itu sendiri, kecuali di endpoint.
    pub(super) fn http_defaults(&self, node: usize) -> Option<HttpDefaults> {
        if self.is_endpoint(node) {
            return None;
        }
        let h = &self.nodes[node].http;
        if h.prefix.is_none() && h.auth.is_none() && h.rate.is_empty() {
            return None;
        }
        let mut rate = h.rate.clone();
        rate.sort_by(|a, b| http::rate_order(&a.key).cmp(&http::rate_order(&b.key)));
        Some(HttpDefaults {
            prefix: h.prefix.as_ref().map(|(p, _)| p.clone()),
            auth: h.auth.clone(),
            rate,
        })
    }
}
