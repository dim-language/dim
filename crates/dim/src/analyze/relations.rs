//! Relasi (SPEC §9, §7.5, §13.5): id, `op`, ujung, dan arah data.

use crate::i18n::tr;
use std::collections::HashMap;

use serde_json::{Map, Value as Json};

use super::check::Proto;
use super::resolve::Lookup;
use super::values::{meta, one_text, one_word, word};
use super::{Analyzer, repeatable};
use crate::ast::{Kind, Path, Prop, TypeExpr, Value};
use crate::model::{ContainerRole, Dir, Op};

/// Relasi yang lolos resolusi ujungnya.
pub(crate) struct RelInfo {
    /// Indeks di `Analyzer::rels`.
    pub rel: usize,
    pub from: usize,
    pub to: usize,
    pub op: Op,
    pub data: Vec<(Dir, TypeExpr)>,
    pub techs: Vec<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub meta: Option<Map<String, Json>>,
}

enum End {
    Ok(usize),
    /// Ujungnya dihapus `remove` yang ditulis setelah relasi ini, jadi relasinya ikut hilang.
    Dropped,
    Failed,
}

impl Analyzer<'_> {
    fn rel_end(&mut self, r: usize, path: &Path) -> End {
        let scope = self.rels[r].scope;
        match self.lookup(scope, path) {
            Lookup::Found(i) => {
                self.refs.push((path.span, i));
                End::Ok(i)
            }
            Lookup::Removed(i) => {
                if self.nodes[i].removed.is_some_and(|at| self.rels[r].seq < at) {
                    End::Dropped
                } else {
                    let msg = tr(
                        format!("`{}` was already removed with `remove`", self.nodes[i].path),
                        format!("`{}` sudah dihapus dengan `remove`", self.nodes[i].path),
                    );
                    self.error("E208", path.span, msg);
                    End::Failed
                }
            }
            other => {
                self.report_lookup(other);
                End::Failed
            }
        }
    }

    pub(crate) fn check_relations(&mut self) -> Vec<RelInfo> {
        let mut out = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for r in 0..self.rels.len() {
            if self.rels[r].removed {
                continue;
            }
            let id = self.rels[r].id.clone();
            if seen.contains_key(&id.name) {
                self.error(
                    "E401",
                    id.span,
                    tr(
                        format!(
                            "relation id `{}` is already used; relation ids are unique across the model",
                            id.name
                        ),
                        format!("id relasi `{}` sudah dipakai; id relasi unik di seluruh model", id.name),
                    ),
                );
                continue;
            }
            let (from_path, to_path) = (self.rels[r].from.clone(), self.rels[r].to.clone());
            let (from, to) = (self.rel_end(r, &from_path), self.rel_end(r, &to_path));
            if matches!(from, End::Dropped) || matches!(to, End::Dropped) {
                self.rels[r].removed = true;
                self.removed_rels.insert(id.name.clone());
                continue;
            }
            seen.insert(id.name.clone(), r);
            let Some(info) = self.rel_props(r) else { continue };
            let (End::Ok(from), End::Ok(to)) = (from, to) else {
                continue;
            };
            let Some(op) = info.0 else { continue };
            let rel = RelInfo {
                rel: r,
                from,
                to,
                op,
                data: info.1,
                techs: info.2,
                description: info.3,
                tags: info.4,
                meta: info.5,
            };
            let ok = if self.rels[r].env {
                self.check_infra_relation(&rel)
            } else {
                self.check_ends(&rel)
            };
            if ok {
                out.push(rel);
            }
        }
        out
    }

    #[allow(clippy::type_complexity)]
    fn rel_props(
        &mut self,
        r: usize,
    ) -> Option<(
        Option<Op>,
        Vec<(Dir, TypeExpr)>,
        Vec<String>,
        Option<String>,
        Vec<String>,
        Option<Map<String, Json>>,
    )> {
        let props: Vec<Prop> = self.rels[r].props.clone();
        let env = self.rels[r].env;
        let mut seen: Vec<&str> = Vec::new();
        let (mut op, mut data, mut techs, mut description, mut tags, mut meta_out) =
            (None, Vec::new(), Vec::new(), None, Vec::new(), None);
        let mut has_op = false;
        for p in &props {
            let key = p.key.name.as_str();
            if !repeatable(key) && seen.contains(&key) {
                self.error(
                    "E206",
                    p.key.span,
                    tr(
                        format!("`{key}` is written more than once"),
                        format!("`{key}` ditulis lebih dari sekali"),
                    ),
                );
                continue;
            }
            seen.push(key);
            match key {
                "op" => {
                    has_op = true;
                    if let Some((w, span)) = one_word(p, self.diags, "op") {
                        match Op::parse(w) {
                            Some(o) => op = Some(o),
                            None => self.error(
                                "E207",
                                span,
                                tr(
                                    format!("unknown op `{w}`; use {}", Op::WORDS.join(", ")),
                                    format!("op `{w}` tidak dikenal; pakai {}", Op::WORDS.join(", ")),
                                ),
                            ),
                        }
                    }
                }
                "data" if !env => {
                    if let Some(d) = self.data(p) {
                        data.push(d);
                    }
                }
                "tech" => techs = self.rel_refs(p, "tech"),
                "tags" => tags = self.rel_refs(p, "tag"),
                "description" => description = one_text(p, self.diags).map(|t| t.value.clone()),
                "meta" => meta_out = meta(p, self.diags),
                _ => {
                    let msg = if env {
                        tr(
                            format!(
                                "`{key}` doesn't apply to an infra relation; these do: `op`, `tech`, `description`, `tags`, `meta`"
                            ),
                            format!(
                                "`{key}` tidak berlaku di relasi infra; yang berlaku: `op`, `tech`, `description`, `tags`, `meta`"
                            ),
                        )
                    } else {
                        tr(
                            format!(
                                "`{key}` doesn't apply to a relation; these do: `op`, `data`, `tech`, `description`, `tags`, `meta`"
                            ),
                            format!(
                                "`{key}` tidak berlaku di relasi; yang berlaku: `op`, `data`, `tech`, `description`, `tags`, `meta`"
                            ),
                        )
                    };
                    self.error("E204", p.key.span, msg);
                }
            }
        }
        if !has_op {
            let span = self.rels[r].id.span;
            self.error(
                "E402",
                span,
                tr(
                    "a relation must have an `op`, e.g. `{ op call; }`",
                    "relasi wajib punya `op`, mis. `{ op call; }`",
                ),
            );
        }
        Some((op, data, techs, description, tags, meta_out))
    }

    fn rel_refs(&mut self, p: &Prop, what: &'static str) -> Vec<String> {
        let Some(ws) = super::values::words(p, self.diags, what) else {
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
                    tr(
                        format!("{what} `{w}` isn't declared in `dim.config`"),
                        format!("{what} `{w}` tidak dideklarasikan di `dim.config`"),
                    ),
                );
            }
        }
        out
    }

    fn data(&mut self, p: &Prop) -> Option<(Dir, TypeExpr)> {
        match p.values.as_slice() {
            [d, Value::Type(t)] if word(d).and_then(|(w, _)| Dir::parse(w)).is_some() => {
                Some((word(d).and_then(|(w, _)| Dir::parse(w))?, t.clone()))
            }
            [Value::Type(t)] if t.word().and_then(Dir::parse).is_none() => {
                self.error(
                    "E406",
                    p.span,
                    tr(
                        "the data direction must be written: `data push <type>;` or `data pull <type>;`",
                        "arah data wajib ditulis: `data push <tipe>;` atau `data pull <tipe>;`",
                    ),
                );
                None
            }
            _ => {
                self.error(
                    "E207",
                    p.span,
                    tr(
                        "write `data push <type>;` or `data pull <type>;`",
                        "tulis `data push <tipe>;` atau `data pull <tipe>;`",
                    ),
                );
                None
            }
        }
    }

    fn container_role(&self, idx: usize) -> Option<ContainerRole> {
        self.ancestor_or_self(idx, Kind::Container)
            .and_then(|c| self.info[c].container_role)
    }

    fn is_storage(&self, idx: usize) -> bool {
        matches!(
            self.container_role(idx),
            Some(ContainerRole::Database | ContainerRole::Storage | ContainerRole::Cache)
        )
    }

    fn is_queue(&self, idx: usize) -> bool {
        self.container_role(idx) == Some(ContainerRole::Queue)
    }

    fn describe(&self, idx: usize) -> String {
        format!("`{}` ({})", self.nodes[idx].path, self.kind(idx).as_str())
    }

    /// Aturan ujung relasi software (SPEC §9.4, §7.5, §9.5).
    fn check_ends(&mut self, r: &RelInfo) -> bool {
        let (from, to, op) = (r.from, r.to, r.op);
        let (fk, tk) = (self.kind(from), self.kind(to));
        let span = self.rels[r.rel].id.span;
        if fk.is_deployment() || tk.is_deployment() {
            self.error(
                "E405",
                span,
                tr(
                    "a software relation can't point to a deployment element",
                    "relasi software tidak bisa menunjuk elemen deployment",
                ),
            );
            return false;
        }
        if from == to {
            if !(op == Op::Call && matches!(fk, Kind::Function | Kind::Method)) {
                self.error(
                    "E403",
                    span,
                    tr(
                        "a relation to itself is only allowed for recursion: a `call` from a `function` or `method`",
                        "relasi ke diri sendiri hanya boleh untuk rekursi: `call` dari `function` atau `method`",
                    ),
                );
                return false;
            }
        } else if self.is_ancestor(from, to) || self.is_ancestor(to, from) {
            self.error(
                "E404",
                span,
                tr(
                    "a relation between an element and its ancestor or descendant always disappears when zooming out",
                    "relasi antara elemen dan leluhur atau keturunannya selalu hilang saat zoom keluar",
                ),
            );
            return false;
        }
        let mut ok = true;
        if op.is_structural() {
            let fits = match op {
                Op::Inherits => matches!(
                    (fk, tk),
                    (Kind::Class, Kind::Class) | (Kind::Interface, Kind::Interface)
                ),
                Op::Implements => (fk, tk) == (Kind::Class, Kind::Interface),
                _ => {
                    matches!(fk, Kind::Class | Kind::Record)
                        && matches!(
                            tk,
                            Kind::Class | Kind::Interface | Kind::Record | Kind::Enum | Kind::Union | Kind::Alias
                        )
                }
            };
            if !fits {
                let (o, a, b) = (op.as_str(), self.describe(from), self.describe(to));
                let msg = tr(
                    format!("`{o}` from {a} to {b} isn't in the table of structural relations"),
                    format!("`{o}` dari {a} ke {b} tidak ada di tabel relasi struktural"),
                );
                self.error("E407", span, msg);
                ok = false;
            }
        } else if let Some(msg) = self.end_rule(op, from, to) {
            self.error("E405", span, msg);
            ok = false;
        }
        for (dir, _) in &r.data {
            let bad = if op.is_structural() {
                Some(tr(
                    "a structural relation has no `data`",
                    "relasi struktural tidak punya `data`",
                ))
            } else if tk == Kind::Endpoint {
                Some(tr(
                    "a relation to an endpoint doesn't write `data`; its data comes from the endpoint's contract",
                    "relasi ke endpoint tidak menulis `data`; datanya diambil dari kontrak endpoint",
                ))
            } else {
                match (op, dir) {
                    (Op::Read | Op::Subscribe, Dir::Push) => Some(tr(
                        format!("`{}` only pulls", op.as_str()),
                        format!("`{}` hanya `pull`", op.as_str()),
                    )),
                    (Op::Write | Op::Publish, Dir::Pull) => Some(tr(
                        format!("`{}` only pushes", op.as_str()),
                        format!("`{}` hanya `push`", op.as_str()),
                    )),
                    _ => None,
                }
            };
            if let Some(msg) = bad {
                let p = self.rels[r.rel]
                    .props
                    .iter()
                    .find(|p| p.key.name == "data")
                    .map_or(span, |p| p.span);
                self.error("E406", p, msg);
                ok = false;
                break;
            }
        }
        ok
    }

    /// Pesan pelanggaran aturan ujung untuk `op` interaksi, atau `None`.
    fn end_rule(&self, op: Op, from: usize, to: usize) -> Option<crate::i18n::Localized> {
        let (fk, tk) = (self.kind(from), self.kind(to));
        let name = op.as_str();
        let target = self.describe(to);
        if fk == Kind::Person {
            if tk == Kind::Person {
                return Some(tr(
                    "a relation from a `person` to a `person` isn't allowed",
                    "relasi dari `person` ke `person` tidak diizinkan",
                ));
            }
            if op != Op::Use {
                return Some(tr(
                    format!("a `person` can't start a `{name}`; people use applications through `op use`"),
                    format!("`person` tidak bisa memulai `{name}`; orang memakai aplikasi lewat `op use`"),
                ));
            }
            if !(tk == Kind::System || self.container_role(to) == Some(ContainerRole::App)) {
                return Some(tr(
                    format!(
                        "a `person` only uses a `system`, a container with `role app`, or something inside one, not {target}"
                    ),
                    format!(
                        "`person` hanya memakai `system`, container ber-`role app`, atau elemen di dalamnya, bukan {target}"
                    ),
                ));
            }
            return None;
        }
        let endpoint = (tk == Kind::Endpoint)
            .then(|| self.info[to].protocol.as_ref())
            .flatten();
        let event = matches!(endpoint, Some(Proto::Event { .. }));
        match op {
            Op::Use => {
                if tk == Kind::Endpoint {
                    return Some(tr(
                        "a relation to an endpoint uses `call` (HTTP, gRPC, GraphQL) or `publish`/`subscribe` (event)",
                        "relasi ke endpoint memakai `call` (HTTP, gRPC, GraphQL) atau `publish`/`subscribe` (event)",
                    ));
                }
                if self.is_storage(to) || self.is_queue(to) {
                    return Some(tr(
                        format!(
                            "`use` can't point to storage or a queue; use `read`, `write`, `publish`, or `subscribe` to {target}"
                        ),
                        format!(
                            "`use` tidak boleh menunjuk penyimpanan atau antrian; pakai `read`, `write`, `publish`, atau `subscribe` ke {target}"
                        ),
                    ));
                }
            }
            Op::Call => {
                if tk == Kind::Person {
                    return Some(tr(
                        "`call` can't point to a `person`",
                        "`call` tidak bisa menunjuk `person`",
                    ));
                }
                if event {
                    return Some(tr(
                        "an event endpoint is reached with `publish` or `subscribe`, not `call`",
                        "endpoint event dipanggil dengan `publish` atau `subscribe`, bukan `call`",
                    ));
                }
                if self.is_storage(to) || self.is_queue(to) {
                    return Some(tr(
                        format!("`call` can't point to storage or a queue {target}"),
                        format!("`call` tidak boleh menunjuk penyimpanan atau antrian {target}"),
                    ));
                }
            }
            Op::Read | Op::Write => {
                if !self.is_storage(to) {
                    return Some(tr(
                        format!(
                            "`{name}` only points to storage (a container with `role database`, `storage`, or `cache`, or its contents), not {target}"
                        ),
                        format!(
                            "`{name}` hanya menunjuk penyimpanan (container ber-`role database`, `storage`, atau `cache`, atau isinya), bukan {target}"
                        ),
                    ));
                }
            }
            Op::Publish | Op::Subscribe => {
                let queue = tk == Kind::Container && self.info[to].container_role == Some(ContainerRole::Queue);
                if !(queue || event) {
                    return Some(tr(
                        format!(
                            "`{name}` only points to a container with `role queue` or an event endpoint, not {target}"
                        ),
                        format!(
                            "`{name}` hanya menunjuk container ber-`role queue` atau endpoint event, bukan {target}"
                        ),
                    ));
                }
            }
            _ => {}
        }
        None
    }

    /// Relasi infra (SPEC §13.5, E704).
    fn check_infra_relation(&mut self, r: &RelInfo) -> bool {
        let span = self.rels[r.rel].id.span;
        let (fk, tk) = (self.kind(r.from), self.kind(r.to));
        let end_ok = |k: Kind| matches!(k, Kind::Infra | Kind::Deploy);
        if !end_ok(fk) || !end_ok(tk) {
            self.error(
                "E704",
                span,
                tr(
                    "both ends of a relation in an environment must be `infra` or `deploy`",
                    "ujung relasi di environment harus `infra` atau `deploy`",
                ),
            );
            return false;
        }
        if fk != Kind::Infra && tk != Kind::Infra {
            self.error("E704", span, tr("a relation in an environment needs at least one `infra` end; relations between deploys are derived from the software model", "relasi di environment butuh minimal satu ujung `infra`; relasi antar-deploy diturunkan dari model software"));
            return false;
        }
        if !matches!(r.op, Op::Use | Op::Call) {
            self.error(
                "E704",
                span,
                tr(
                    "a relation in an environment can only be `op use` or `op call`",
                    "relasi di environment hanya boleh `op use` atau `op call`",
                ),
            );
            return false;
        }
        let env_of = |a: &Self, i: usize| {
            let mut cur = i;
            while let Some(p) = a.nodes[cur].parent {
                cur = p;
            }
            cur
        };
        if env_of(self, r.from) != env_of(self, r.to) {
            self.error(
                "E704",
                span,
                tr(
                    "both ends of an infra relation must be in the same environment",
                    "kedua ujung relasi infra harus di environment yang sama",
                ),
            );
            return false;
        }
        true
    }
}
