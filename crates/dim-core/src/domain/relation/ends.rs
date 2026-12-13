//! Aturan ujung relasi software dan deployment (SPEC §9.4, §13.5).

use super::Rel;
use super::RelInfo;
use crate::ast::Kind;
use crate::diag::Diagnostic;
use crate::domain::endpoint::Proto;
use crate::domain::{element::Info, values::err};
use crate::i18n::tr;
use crate::model::{ContainerRole, Dir, Op};
use crate::resolution::SymbolTable;

pub(super) struct EndRules<'a> {
    pub symbols: &'a SymbolTable,
    pub info: &'a [Info],
    pub declaration: &'a Rel,
    pub diags: &'a mut Vec<Diagnostic>,
}

impl EndRules<'_> {
    pub(super) fn check(&mut self, rel: &RelInfo) -> bool {
        if self.declaration.env {
            self.check_infra_relation(rel)
        } else {
            self.check_ends(rel)
        }
    }

    fn container_role(&self, idx: usize) -> Option<ContainerRole> {
        self.symbols
            .ancestor_or_self(idx, Kind::Container)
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
        format!(
            "`{}` ({})",
            self.symbols.nodes[idx].path,
            self.symbols.kind(idx).as_str()
        )
    }

    /// Aturan ujung relasi software (SPEC §9.4, §7.5, §9.5).
    fn check_ends(&mut self, r: &RelInfo) -> bool {
        let (from, to, op) = (r.from, r.to, r.op);
        let (fk, tk) = (self.symbols.kind(from), self.symbols.kind(to));
        let span = self.declaration.id.span;
        if fk.is_deployment() || tk.is_deployment() {
            err(
                self.diags,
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
                err(
                    self.diags,
                    "E403",
                    span,
                    tr(
                        "a relation to itself is only allowed for recursion: a `call` from a `function` or `method`",
                        "relasi ke diri sendiri hanya boleh untuk rekursi: `call` dari `function` atau `method`",
                    ),
                );
                return false;
            }
        } else if self.symbols.is_ancestor(from, to) || self.symbols.is_ancestor(to, from) {
            err(
                self.diags,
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
                err(self.diags, "E407", span, msg);
                ok = false;
            }
        } else if let Some(msg) = self.end_rule(op, from, to) {
            err(self.diags, "E405", span, msg);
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
                let p = self
                    .declaration
                    .props
                    .iter()
                    .find(|p| p.key.name == "data")
                    .map_or(span, |p| p.span);
                err(self.diags, "E406", p, msg);
                ok = false;
                break;
            }
        }
        ok
    }

    /// Pesan pelanggaran aturan ujung untuk `op` interaksi, atau `None`.
    fn end_rule(&self, op: Op, from: usize, to: usize) -> Option<crate::i18n::Localized> {
        let (fk, tk) = (self.symbols.kind(from), self.symbols.kind(to));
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
        let span = self.declaration.id.span;
        let (fk, tk) = (self.symbols.kind(r.from), self.symbols.kind(r.to));
        let end_ok = |k: Kind| matches!(k, Kind::Infra | Kind::Deploy);
        if !end_ok(fk) || !end_ok(tk) {
            err(
                self.diags,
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
            err(
                self.diags,
                "E704",
                span,
                tr(
                    "a relation in an environment needs at least one `infra` end; \
                     relations between deploys are derived from the software model",
                    "relasi di environment butuh minimal satu ujung `infra`; \
                     relasi antar-deploy diturunkan dari model software",
                ),
            );
            return false;
        }
        if !matches!(r.op, Op::Use | Op::Call) {
            err(
                self.diags,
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
            while let Some(p) = a.symbols.nodes[cur].parent {
                cur = p;
            }
            cur
        };
        if env_of(self, r.from) != env_of(self, r.to) {
            err(
                self.diags,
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
