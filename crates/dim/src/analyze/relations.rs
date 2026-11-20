//! Pass 2: relasi, atribut relasi, dan aliran data (SPEC §4.4, §6.2, §6.3, §9).

use std::collections::{HashMap, HashSet};

use super::{Analyzer, DataAttr, EdgeData, INTERACTION_OPS, RelAttrs, STRUCTURAL_OPS};
use crate::ast::{Attribute, Kind, Relation, Stmt, Value};
use crate::code;
use crate::diag::Span;
use crate::http;
use crate::model::{DataFlow, Dir};
use crate::vocab;

impl Analyzer<'_, '_> {
    pub(super) fn relations(&mut self) -> Vec<EdgeData> {
        let mut edges = Vec::new();
        let mut explicit_ids: HashSet<String> = HashSet::new();
        let rels = std::mem::take(&mut self.rels);

        'rels: for entry in &rels {
            let (r, scope) = (entry.rel, entry.scope);

            // Dihapus lewat `remove <id>`: tidak divalidasi ulang, hanya dihitung untuk id default.
            if let Some(id) = &r.id
                && self.id_removed(&id.name, entry.seq)
            {
                let valid_from = self.check_this(&r.from, scope);
                let valid_to = self.check_this(&r.to, scope);
                if !valid_from || !valid_to {
                    continue;
                }
                if let (Ok(from), Ok(to)) = (self.lookup(&r.from, scope), self.lookup(&r.to, scope)) {
                    edges.push(EdgeData::removed(from.node, to.node));
                }
                continue;
            }

            let from = self.resolve(&r.from, scope);
            let to = self.resolve(&r.to, scope);
            let attrs = self.relation_attrs(r);
            // Relasi ke endpoint mengambil bagian yang tidak ditulis dari kontrak endpoint (SPEC §13.5).
            let contract = to.and_then(|t| self.contract(t));
            // Dihitung sebelum cek ujung relasi supaya error atribut tetap dilaporkan walau path gagal.
            let op = match (&attrs.op, &contract) {
                (Some((o, _)), _) => o.clone(),
                (None, Some(_)) => "call".to_string(),
                (None, None) => "use".to_string(),
            };
            let structural = STRUCTURAL_OPS.contains(&op.as_str());
            let data = if structural {
                if let Some(d) = attrs.data.first() {
                    self.error(
                        "E038",
                        d.span,
                        format!("relasi struktural `op {op}` tidak punya aliran data; hapus `data`"),
                    );
                }
                Vec::new()
            } else {
                match &contract {
                    Some(c) if attrs.data.is_empty() && !c.data.is_empty() => c.data.clone(),
                    _ => self.resolve_data(&op, &attrs),
                }
            };
            let label = r
                .label
                .as_ref()
                .map(|l| l.value.clone())
                .or_else(|| contract.map(|c| c.label));

            if let Some(id) = &r.id
                && !explicit_ids.insert(id.name.clone())
            {
                self.error("E023", id.span, format!("id relasi `{}` sudah dipakai", id.name));
            }

            let (Some(from), Some(to)) = (from, to) else { continue };
            for (end, path) in [(from, &r.from), (to, &r.to)] {
                let Some(removed_at) = self.removed_since(end, entry.seq) else {
                    continue;
                };
                if removed_at > entry.seq {
                    // Ujungnya dihapus belakangan: relasi ikut hilang, begitu juga step yang merujuknya.
                    if let Some(id) = &r.id {
                        self.removed_ids.entry(id.name.clone()).or_insert(removed_at);
                    }
                } else {
                    let msg = format!("`{}` sudah dihapus dengan `remove`", self.nodes[end].path);
                    self.error("E020", path.span, msg);
                }
                continue 'rels;
            }
            if structural && (self.nodes[from].kind != Kind::Code || self.nodes[to].kind != Kind::Code) {
                self.error(
                    "E037",
                    r.span,
                    format!("`op {op}` hanya boleh antara dua elemen `code`"),
                );
                continue;
            }
            if structural && (self.is_endpoint(from) || self.is_endpoint(to)) {
                self.error(
                    "E037",
                    r.span,
                    format!("`op {op}` menggambarkan bentuk kode, jadi tidak berlaku untuk endpoint"),
                );
                continue;
            }
            if from == to {
                // Rekursi langsung: satu-satunya relasi ke diri sendiri yang bermakna.
                if !(self.nodes[from].kind == Kind::Code && op == "call") {
                    self.error(
                        "E021",
                        r.span,
                        format!(
                            "relasi ke diri sendiri (`{}`) hanya boleh untuk rekursi: elemen `code` dengan `op call`",
                            self.nodes[from].path
                        ),
                    );
                    continue;
                }
            } else if self.is_ancestor(from, to) || self.is_ancestor(to, from) {
                self.error(
                    "E022",
                    r.span,
                    format!(
                        "relasi antara `{}` dan `{}` tidak boleh: salah satunya leluhur yang lain, jadi relasi ini selalu hilang saat zoom out",
                        self.nodes[from].path, self.nodes[to].path
                    ),
                );
                continue;
            }

            self.check_person_ui(from, to, r.span);

            edges.push(EdgeData {
                id: r.id.as_ref().map(|i| i.name.clone()).unwrap_or_default(),
                from,
                to,
                label,
                op,
                data,
                tech: attrs.tech,
                description: attrs.description,
                tags: attrs.tags,
                span: r.span,
                explicit: r.id.is_some(),
                removed: false,
            });
        }

        // Id default `<from>-><to>#<k>`, k dihitung atas semua relasi dengan pasangan sama (SPEC §9),
        // termasuk yang dihapus, supaya id relasi lain tidak bergeser di model turunan.
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        for e in &mut edges {
            let k = counts.entry((e.from, e.to)).or_insert(0);
            if e.id.is_empty() {
                e.id = format!("{}->{}#{}", self.nodes[e.from].path, self.nodes[e.to].path, k);
            }
            *k += 1;
        }
        edges.retain(|e| !e.removed);
        edges
    }

    pub(super) fn relation_attrs(&mut self, r: &Relation) -> RelAttrs {
        let mut out = RelAttrs::default();
        for stmt in &r.body {
            let a = match stmt {
                Stmt::Attribute(a) => a,
                Stmt::Version(_) | Stmt::Unset(_) => continue,
                Stmt::Element(e) => {
                    self.error("E034", e.span, "elemen tidak boleh dideklarasikan di dalam blok relasi");
                    continue;
                }
                Stmt::Relation(x) => {
                    self.error("E034", x.span, "relasi tidak boleh ditulis di dalam blok relasi");
                    continue;
                }
                other => {
                    self.error("E034", other.span(), "blok relasi hanya berisi atribut");
                    continue;
                }
            };
            let key = a.key.name.as_str();
            match key {
                k if vocab::RELATION_ATTRS.contains(&k) => {}
                k if vocab::ELEMENT_ATTRS.contains(&k)
                    || code::CODE_ATTRS.contains(&k)
                    || http::ENDPOINT_ATTRS.contains(&k)
                    || http::SCOPE_ATTRS.contains(&k) =>
                {
                    self.error(
                        "E031",
                        a.key.span,
                        format!("atribut `{key}` hanya berlaku untuk elemen"),
                    );
                    continue;
                }
                _ => {
                    self.error("E030", a.key.span, format!("atribut `{key}` tidak dikenal"));
                    continue;
                }
            }
            if key != "data" && !out.seen.insert(key.to_string()) {
                self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
                continue;
            }
            match key {
                "op" => {
                    if let Some(op) = self.one_ident(a) {
                        if !INTERACTION_OPS.contains(&op.name.as_str()) && !STRUCTURAL_OPS.contains(&op.name.as_str()) {
                            let known = [INTERACTION_OPS, STRUCTURAL_OPS].concat().join(", ");
                            self.warning(
                                "W002",
                                op.span,
                                format!("op `{}` tidak dikenal (dikenal: {known})", op.name),
                            );
                        }
                        out.op = Some((op.name, op.span));
                    }
                }
                "data" => {
                    if let Some(d) = self.data_attr(a) {
                        out.data.push(d);
                    }
                }
                "tech" => out.tech = self.one_string(a),
                "description" => out.description = self.one_string(a),
                "tags" => out.tags = self.strings(a).unwrap_or_default(),
                _ => unreachable!(),
            }
        }
        out
    }

    /// `data [push|pull] "payload"...` (SPEC §6.3).
    pub(super) fn data_attr(&mut self, a: &Attribute) -> Option<DataAttr> {
        if a.values.is_empty() {
            self.error(
                "E032",
                a.span,
                "`data` butuh arah (`push`/`pull`), payload, atau keduanya",
            );
            return None;
        }
        let mut dir = None;
        let mut payload = Vec::new();
        let mut ok = true;
        for (i, v) in a.values.iter().enumerate() {
            match v {
                Value::Ident(id) if i == 0 => match id.name.as_str() {
                    "push" => dir = Some((Dir::Push, id.span)),
                    "pull" => dir = Some((Dir::Pull, id.span)),
                    other => {
                        self.error(
                            "E032",
                            id.span,
                            format!("arah data harus `push` atau `pull`, bukan `{other}`"),
                        );
                        ok = false;
                    }
                },
                Value::Ident(id) => {
                    self.error(
                        "E032",
                        id.span,
                        format!(
                            "payload `data` harus string (tulis \"{}\"), dan arah hanya boleh di posisi pertama",
                            id.name
                        ),
                    );
                    ok = false;
                }
                Value::Str(s) => payload.push(s.value.clone()),
                Value::Int(n) => {
                    self.error(
                        "E032",
                        n.span,
                        format!("payload `data` harus string (tulis \"{}\")", n.value),
                    );
                    ok = false;
                }
            }
        }
        ok.then_some(DataAttr {
            dir,
            payload,
            span: a.span,
        })
    }

    pub(super) fn resolve_data(&mut self, op: &str, attrs: &RelAttrs) -> Vec<DataFlow> {
        let default = default_dir(op);
        if attrs.data.is_empty() {
            return default
                .map(|dir| {
                    vec![DataFlow {
                        dir,
                        payload: Vec::new(),
                        refs: Vec::new(),
                    }]
                })
                .unwrap_or_default();
        }
        let mut out = Vec::new();
        for DataAttr {
            dir: explicit,
            payload,
            span,
        } in &attrs.data
        {
            let dir = match (explicit, default) {
                (Some((d, dspan)), Some(def)) => {
                    if *d != def {
                        self.warning(
                            "W003",
                            *dspan,
                            format!(
                                "arah `{}` bertentangan dengan `op {op}` (defaultnya `{}`)",
                                d.as_str(),
                                def.as_str()
                            ),
                        );
                    }
                    *d
                }
                (Some((d, _)), None) => *d,
                (None, Some(def)) => def,
                (None, None) => {
                    self.error(
                        "E035",
                        *span,
                        format!(
                            "arah `data` wajib ditulis (`push` atau `pull`) karena `op {op}` tidak punya arah default"
                        ),
                    );
                    continue;
                }
            };
            out.push(DataFlow {
                dir,
                payload: payload.clone(),
                refs: Vec::new(),
            });
        }
        out
    }

    /// W010: person yang terhubung ke elemen di dalam container tanpa penanda `ui`.
    pub(super) fn check_person_ui(&mut self, from: usize, to: usize, span: Span) {
        for (person, other) in [(from, to), (to, from)] {
            if self.nodes[person].kind != Kind::Person {
                continue;
            }
            if matches!(self.nodes[other].kind, Kind::Person | Kind::System) {
                continue;
            }
            let mut cur = Some(other);
            let mut has_ui = false;
            while let Some(n) = cur {
                if self.nodes[n].ui {
                    has_ui = true;
                    break;
                }
                if self.nodes[n].kind == Kind::Container {
                    break;
                }
                cur = self.nodes[n].parent;
            }
            if !has_ui {
                let msg = format!(
                    "`{}` (person) terhubung ke `{}`, tapi tidak ada container/component bertanda `ui` di jalurnya",
                    self.nodes[person].path, self.nodes[other].path
                );
                self.warning("W010", span, msg);
            }
        }
    }
}

fn default_dir(op: &str) -> Option<Dir> {
    match op {
        "read" | "subscribe" => Some(Dir::Pull),
        "write" | "publish" => Some(Dir::Push),
        _ => None,
    }
}
