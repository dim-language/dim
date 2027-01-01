//! Aturan ujung relasi software dan deployment (SPEC §9.4, §13.5).

use super::Rel;
use super::RelInfo;
use crate::compiler::lowering::endpoint::Proto;
use crate::compiler::lowering::{element::Info, values::err};
use crate::diag::Diagnostic;
use crate::domain::relation::policy::{End, InfraViolation, Violation, check_infra};
use crate::i18n::tr;
use crate::model::ElementId;
use crate::model::Kind;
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

    fn end(&self, idx: usize) -> End<'_> {
        End {
            id: ElementId(&self.symbols.nodes[idx].path),
            kind: self.symbols.kind(idx),
            role: self.container_role(idx),
            event: matches!(self.info[idx].protocol, Some(Proto::Event { .. })),
        }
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
        let tk = self.symbols.kind(to);
        let span = self.declaration.id.span;
        let mut ok = true;
        if let Err(reason) = self.end(from).check(op, self.end(to)) {
            let name = op.as_str();
            let target = self.describe(to);
            let (code, message) = match reason {
                Violation::Deployment => (
                    "E405",
                    tr(
                        "a software relation can't point to a deployment element",
                        "relasi software tidak bisa menunjuk elemen deployment",
                    ),
                ),
                Violation::Recursion => (
                    "E403",
                    tr(
                        "a relation to itself is only allowed for recursion: a `call` from a `function` or `method`",
                        "relasi ke diri sendiri hanya boleh untuk rekursi: `call` dari `function` atau `method`",
                    ),
                ),
                Violation::Nested => (
                    "E404",
                    tr(
                        "a relation between an element and its ancestor or descendant always disappears when zooming out",
                        "relasi antara elemen dan leluhur atau keturunannya selalu hilang saat zoom keluar",
                    ),
                ),
                Violation::Structural => {
                    let (o, a, b) = (name, self.describe(from), target);
                    (
                        "E407",
                        tr(
                            format!("`{o}` from {a} to {b} isn't in the table of structural relations"),
                            format!("`{o}` dari {a} ke {b} tidak ada di tabel relasi struktural"),
                        ),
                    )
                }
                Violation::People => (
                    "E405",
                    tr(
                        "a relation from a `person` to a `person` isn't allowed",
                        "relasi dari `person` ke `person` tidak diizinkan",
                    ),
                ),
                Violation::PersonOp => (
                    "E405",
                    tr(
                        format!("a `person` can't start a `{name}`; people use applications through `op use`"),
                        format!("`person` tidak bisa memulai `{name}`; orang memakai aplikasi lewat `op use`"),
                    ),
                ),
                Violation::PersonTarget => (
                    "E405",
                    tr(
                        format!(
                            "a `person` only uses a `system`, a container with `role app`, or something inside one, not {target}"
                        ),
                        format!(
                            "`person` hanya memakai `system`, container ber-`role app`, atau elemen di dalamnya, bukan {target}"
                        ),
                    ),
                ),
                Violation::EndpointOp => (
                    "E405",
                    tr(
                        "a relation to an endpoint uses `call` (HTTP, gRPC, GraphQL) or `publish`/`subscribe` (event)",
                        "relasi ke endpoint memakai `call` (HTTP, gRPC, GraphQL) atau `publish`/`subscribe` (event)",
                    ),
                ),
                Violation::StorageUse => (
                    "E405",
                    tr(
                        format!(
                            "`use` can't point to storage or a queue; use `read`, `write`, `publish`, or `subscribe` to {target}"
                        ),
                        format!(
                            "`use` tidak boleh menunjuk penyimpanan atau antrian; pakai `read`, `write`, `publish`, atau `subscribe` ke {target}"
                        ),
                    ),
                ),
                Violation::CallPerson => (
                    "E405",
                    tr(
                        "`call` can't point to a `person`",
                        "`call` tidak bisa menunjuk `person`",
                    ),
                ),
                Violation::PersonEndpoint => (
                    "E405",
                    tr(
                        "a `person` cannot target an endpoint directly",
                        "`person` tidak boleh menunjuk endpoint secara langsung",
                    ),
                ),
                Violation::StorageCall => (
                    "E405",
                    tr(
                        format!("`call` can't point to storage or a queue {target}"),
                        format!("`call` tidak boleh menunjuk penyimpanan atau antrian {target}"),
                    ),
                ),
                Violation::NotStorage => (
                    "E405",
                    tr(
                        format!(
                            "`{name}` only points to storage (a container with `role database`, `storage`, or `cache`, or its contents), not {target}"
                        ),
                        format!(
                            "`{name}` hanya menunjuk penyimpanan (container ber-`role database`, `storage`, atau `cache`, atau isinya), bukan {target}"
                        ),
                    ),
                ),
                Violation::NotQueue => (
                    "E405",
                    tr(
                        format!(
                            "`{name}` only points to a container with `role queue` or an event endpoint, not {target}"
                        ),
                        format!(
                            "`{name}` hanya menunjuk container ber-`role queue` atau endpoint event, bukan {target}"
                        ),
                    ),
                ),
            };
            err(self.diags, code, span, message);
            if matches!(reason, Violation::Deployment | Violation::Recursion | Violation::Nested) {
                return false;
            }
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

    /// Relasi infra (SPEC §13.5, E704).
    fn check_infra_relation(&mut self, r: &RelInfo) -> bool {
        let span = self.declaration.id.span;
        let (fk, tk) = (self.symbols.kind(r.from), self.symbols.kind(r.to));
        let environment = |mut i: usize| {
            while let Some(parent) = self.symbols.nodes[i].parent {
                i = parent;
            }
            i
        };
        let message = match check_infra(fk, r.op, tk, environment(r.from) == environment(r.to)) {
            Ok(()) => return true,
            Err(InfraViolation::InvalidEnd) => tr(
                "both ends of a relation in an environment must be `infra` or `deploy`",
                "ujung relasi di environment harus `infra` atau `deploy`",
            ),
            Err(InfraViolation::DeployPair) => tr(
                "a relation in an environment needs at least one `infra` end; \
                     relations between deploys are derived from the software model",
                "relasi di environment butuh minimal satu ujung `infra`; \
                     relasi antar-deploy diturunkan dari model software",
            ),
            Err(InfraViolation::Operation) => tr(
                "a relation in an environment can only be `op use` or `op call`",
                "relasi di environment hanya boleh `op use` atau `op call`",
            ),
            Err(InfraViolation::DifferentEnvironments) => tr(
                "both ends of an infra relation must be in the same environment",
                "kedua ujung relasi infra harus di environment yang sama",
            ),
        };
        err(self.diags, "E704", span, message);
        false
    }
}
