//! Rule arsitektur (SPEC §15): `forbid`, `require`, dan `allow` yang dicek terhadap model.
//!
//! Dua tahap. [`Analyzer::compile_rules`] memvalidasi rule dan mengubah setiap selector menjadi
//! himpunan elemen; error di sini membuat model gagal seperti error lain. [`Analyzer::check_rules`]
//! baru jalan kalau model valid, dan pelanggarannya (E071–E074) tidak menghapus output model.

use std::collections::{HashMap, HashSet, VecDeque};

use super::{Analyzer, EdgeData, STRUCTURAL_OPS};
use crate::ast::{Attribute, Kind, Path, Rule, RuleStmt, Selector, Stmt, Target, Value};
use crate::diag::Span;
use crate::model::Dir;

/// Himpunan elemen, diindeks dengan indeks node analyzer.
type Set = Vec<bool>;

pub(super) struct CompiledRule {
    /// `rule `id` (nama)`, siap dipakai di awal pesan pelanggaran.
    label: String,
    checks: Vec<Check>,
    allows: Vec<Allow>,
}

enum Check {
    Forbid {
        from: Set,
        to: Set,
        ops: Option<Vec<String>>,
        payloads: Option<Vec<String>>,
    },
    Data {
        payloads: Vec<String>,
        to: Set,
    },
    Cycle(Kind),
    Require {
        from: Set,
        to: Set,
        ops: Option<Vec<String>>,
        tech: Option<Vec<String>>,
        tags: Option<Vec<String>>,
    },
}

struct Allow {
    from: Set,
    to: Set,
    span: Span,
}

enum Filter {
    Ui,
    External,
    Shape(String),
    Tags(Vec<String>),
    Tech(Vec<String>),
}

impl<'a> Analyzer<'a, '_> {
    pub(super) fn compile_rules(&mut self) -> Vec<CompiledRule> {
        let rules = std::mem::take(&mut self.rules);
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for rule in rules {
            if !seen.insert(rule.id.name.as_str()) {
                self.error(
                    "E070",
                    rule.id.span,
                    format!("id rule `{}` sudah dipakai", rule.id.name),
                );
                continue;
            }
            if let Some(r) = self.compile_rule(rule) {
                out.push(r);
            }
        }
        out
    }

    fn compile_rule(&mut self, rule: &'a Rule) -> Option<CompiledRule> {
        let label = match &rule.name {
            Some(n) => format!("rule `{}` ({})", rule.id.name, n.value),
            None => format!("rule `{}`", rule.id.name),
        };
        let mut r = CompiledRule {
            label,
            checks: Vec::new(),
            allows: Vec::new(),
        };
        let mut ok = true;
        let mut seen_attrs = HashSet::new();
        for stmt in &rule.body {
            match stmt {
                RuleStmt::Attribute(a) => {
                    if a.key.name != "description" {
                        self.error(
                            "E030",
                            a.key.span,
                            format!(
                                "atribut `{}` tidak dikenal di `rule` (yang dikenal: description)",
                                a.key.name
                            ),
                        );
                    } else if !seen_attrs.insert("description") {
                        self.error("E033", a.key.span, "atribut `description` ditulis lebih dari sekali");
                    } else {
                        self.one_string(a);
                    }
                }
                RuleStmt::Forbid { from, to, conds, .. } => {
                    let from = self.select(from);
                    let to = self.select(to);
                    let conds = self.conditions(conds, "forbid", &["op", "data"]);
                    match (from, to, conds) {
                        (Some(from), Some(to), Some(mut c)) => r.checks.push(Check::Forbid {
                            from,
                            to,
                            ops: c.remove("op"),
                            payloads: c.remove("data"),
                        }),
                        _ => ok = false,
                    }
                }
                RuleStmt::ForbidData { payloads, to, .. } => match self.select(to) {
                    Some(to) => r.checks.push(Check::Data {
                        payloads: payloads.iter().map(|p| p.value.clone()).collect(),
                        to,
                    }),
                    None => ok = false,
                },
                RuleStmt::ForbidCycle { kind, .. } => r.checks.push(Check::Cycle(*kind)),
                RuleStmt::Require { from, to, expect, span } => {
                    let from = self.select(from);
                    let to = self.select(to);
                    let conds = self.conditions(expect, "require", &["op", "tech", "tags"]);
                    if conds.as_ref().is_some_and(HashMap::is_empty) {
                        self.error(
                            "E032",
                            *span,
                            "`require` butuh minimal satu syarat, mis. `{ tech \"HTTPS\" }`",
                        );
                        ok = false;
                        continue;
                    }
                    match (from, to, conds) {
                        (Some(from), Some(to), Some(mut c)) => r.checks.push(Check::Require {
                            from,
                            to,
                            ops: c.remove("op"),
                            tech: c.remove("tech"),
                            tags: c.remove("tags"),
                        }),
                        _ => ok = false,
                    }
                }
                RuleStmt::Allow { from, to, reason, span } => {
                    if reason.is_none() {
                        self.error(
                            "E032",
                            *span,
                            "`allow` wajib menulis alasannya, mis. `allow a -> b \"diganti di Q1\"`",
                        );
                    }
                    let from = self.subtree_of(from);
                    let to = self.subtree_of(to);
                    match (from, to) {
                        (Some(from), Some(to)) if reason.is_some() => r.allows.push(Allow { from, to, span: *span }),
                        _ => ok = false,
                    }
                }
            }
        }
        if r.checks.is_empty() && ok {
            self.warning(
                "W051",
                rule.id.span,
                format!("rule `{}` tidak punya `forbid` atau `require`", rule.id.name),
            );
        }
        ok.then_some(r)
    }

    /// Isi blok `forbid`/`require`: atribut dengan satu atau lebih nilai, dibaca sebagai "salah satu dari".
    fn conditions(&mut self, body: &[Stmt], what: &str, known: &[&str]) -> Option<HashMap<&'static str, Vec<String>>> {
        let mut out: HashMap<&'static str, Vec<String>> = HashMap::new();
        let mut ok = true;
        for stmt in body {
            let Stmt::Attribute(a) = stmt else {
                self.error("E034", stmt.span(), format!("blok `{what}` hanya berisi atribut"));
                ok = false;
                continue;
            };
            let Some(&key) = known.iter().find(|k| **k == a.key.name) else {
                self.error(
                    "E030",
                    a.key.span,
                    format!(
                        "atribut `{}` tidak dikenal di `{what}` (yang dikenal: {})",
                        a.key.name,
                        known.join(", ")
                    ),
                );
                ok = false;
                continue;
            };
            let key: &'static str = match key {
                "op" => "op",
                "data" => "data",
                "tech" => "tech",
                _ => "tags",
            };
            if out.contains_key(key) {
                self.error("E033", a.key.span, format!("atribut `{key}` ditulis lebih dari sekali"));
                ok = false;
                continue;
            }
            let values = if key == "op" { self.idents(a) } else { self.strings(a) };
            match values {
                Some(v) => {
                    out.insert(key, v);
                }
                None => ok = false,
            }
        }
        ok.then_some(out)
    }

    fn idents(&mut self, a: &Attribute) -> Option<Vec<String>> {
        let all: Option<Vec<String>> = a
            .values
            .iter()
            .map(|v| match v {
                Value::Ident(i) => Some(i.name.clone()),
                _ => None,
            })
            .collect();
        match all {
            Some(v) if !v.is_empty() => Some(v),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!("atribut `{}` butuh satu atau lebih nama (tanpa kutip)", a.key.name),
                );
                None
            }
        }
    }

    fn live(&self, i: usize) -> bool {
        self.nodes[i].removed.is_none()
    }

    fn resolve_live(&mut self, path: &Path) -> Option<usize> {
        let node = self.resolve(path, None)?;
        if !self.live(node) {
            let msg = format!("`{}` sudah dihapus dengan `remove`", self.nodes[node].path);
            self.error("E020", path.span, msg);
            return None;
        }
        Some(node)
    }

    /// Elemen di `path` beserta semua keturunannya.
    fn subtree_of(&mut self, path: &Path) -> Option<Set> {
        let node = self.resolve_live(path)?;
        Some(
            (0..self.nodes.len())
                .map(|i| self.live(i) && (i == node || self.is_ancestor(node, i)))
                .collect(),
        )
    }

    /// Himpunan elemen yang dicakup selector: elemen yang cocok dengan target dan filter
    /// (disebut jangkar), ditambah semua keturunannya; lalu dibalik kalau ada `not`.
    fn select(&mut self, sel: &Selector) -> Option<Set> {
        let n = self.nodes.len();
        let candidates: Set = match &sel.target {
            Target::Any(_) => (0..n).map(|i| self.live(i)).collect(),
            Target::Kind(k, _) => (0..n).map(|i| self.live(i) && self.nodes[i].kind == *k).collect(),
            Target::Path(p) => self.subtree_of(p)?,
        };
        let mut filters = Vec::new();
        let mut ok = true;
        for f in &sel.filters {
            match self.filter(f) {
                Some(f) => filters.push(f),
                None => ok = false,
            }
        }
        if !ok {
            return None;
        }
        let anchors: Set = (0..n)
            .map(|i| candidates[i] && filters.iter().all(|f| self.passes(i, f)))
            .collect();
        Some(
            (0..n)
                .map(|i| {
                    let inside = anchors[i] || self.ancestors(i).any(|p| anchors[p]);
                    self.live(i) && inside != sel.negated
                })
                .collect(),
        )
    }

    fn filter(&mut self, a: &Attribute) -> Option<Filter> {
        Some(match a.key.name.as_str() {
            "ui" => self.flag(a).then_some(Filter::Ui)?,
            "external" => self.flag(a).then_some(Filter::External)?,
            "shape" => Filter::Shape(self.one_ident(a)?.name),
            "tags" => Filter::Tags(self.strings(a)?),
            "tech" => Filter::Tech(self.strings(a)?),
            other => {
                self.error(
                    "E030",
                    a.key.span,
                    format!("filter `{other}` tidak dikenal (yang dikenal: ui, external, shape, tags, tech)"),
                );
                return None;
            }
        })
    }

    fn passes(&self, i: usize, f: &Filter) -> bool {
        let n = &self.nodes[i];
        match f {
            Filter::Ui => n.ui,
            Filter::External => n.external,
            Filter::Shape(s) => n.shape == *s,
            Filter::Tags(t) => t.iter().any(|t| n.tags.contains(t)),
            Filter::Tech(t) => n.tech.as_ref().is_some_and(|x| t.contains(x)),
        }
    }

    fn ancestors(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.nodes[i].parent, |&p| self.nodes[p].parent)
    }

    // -----------------------------------------------------------------------
    // Evaluasi
    // -----------------------------------------------------------------------

    pub(super) fn check_rules(&mut self, rules: &[CompiledRule], edges: &[EdgeData]) {
        let edges: Vec<&EdgeData> = edges.iter().filter(|e| !e.removed).collect();
        for rule in rules {
            let mut used = vec![false; rule.allows.len()];
            for check in &rule.checks {
                self.check(rule, check, &edges, &mut used);
            }
            for (allow, used) in rule.allows.iter().zip(used) {
                if !used {
                    self.warning(
                        "W050",
                        allow.span,
                        "`allow` ini tidak lagi mengecualikan pelanggaran apa pun; hapus kalau sudah tidak perlu",
                    );
                }
            }
        }
    }

    /// Indeks `allow` pertama yang mengecualikan `edge`, dan tandai terpakai.
    fn exempt(rule: &CompiledRule, edge: &EdgeData, used: &mut [bool]) -> bool {
        match rule.allows.iter().position(|a| a.from[edge.from] && a.to[edge.to]) {
            Some(i) => {
                used[i] = true;
                true
            }
            None => false,
        }
    }

    fn rel_text(&self, e: &EdgeData) -> String {
        format!("`{} -> {}`", self.nodes[e.from].path, self.nodes[e.to].path)
    }

    fn check(&mut self, rule: &CompiledRule, check: &Check, edges: &[&EdgeData], used: &mut [bool]) {
        match check {
            Check::Forbid {
                from,
                to,
                ops,
                payloads,
            } => {
                for e in edges {
                    let hit = from[e.from]
                        && to[e.to]
                        && ops.as_ref().is_none_or(|o| o.contains(&e.op))
                        && payloads
                            .as_ref()
                            .is_none_or(|p| e.data.iter().any(|d| d.payload.iter().any(|x| p.contains(x))));
                    if hit && !Self::exempt(rule, e, used) {
                        let msg = format!("melanggar {}: relasi {} dilarang", rule.label, self.rel_text(e));
                        self.error("E071", e.span, msg);
                    }
                }
            }
            Check::Data { payloads, to } => {
                for e in edges {
                    let hit = e.data.iter().find_map(|d| {
                        let (src, dst) = match d.dir {
                            Dir::Push => (e.from, e.to),
                            Dir::Pull => (e.to, e.from),
                        };
                        let payload = d.payload.iter().find(|x| payloads.contains(x))?;
                        (to[dst] && !to[src]).then(|| (payload.clone(), src, dst))
                    });
                    let Some((payload, src, dst)) = hit else { continue };
                    if !Self::exempt(rule, e, used) {
                        let msg = format!(
                            "melanggar {}: data `{payload}` mengalir dari `{}` ke `{}` lewat relasi {}",
                            rule.label,
                            self.nodes[src].path,
                            self.nodes[dst].path,
                            self.rel_text(e)
                        );
                        self.error("E072", e.span, msg);
                    }
                }
            }
            Check::Cycle(kind) => self.check_cycle(rule, *kind, edges, used),
            Check::Require {
                from,
                to,
                ops,
                tech,
                tags,
            } => {
                for e in edges {
                    if !(from[e.from] && to[e.to]) {
                        continue;
                    }
                    let mut missing = Vec::new();
                    if let Some(o) = ops
                        && !o.contains(&e.op)
                    {
                        missing.push(format!("`op {}`", o.join("` atau `op ")));
                    }
                    if let Some(t) = tech
                        && !e.tech.as_ref().is_some_and(|x| t.contains(x))
                    {
                        missing.push(format!("`tech \"{}\"`", t.join("\"` atau `tech \"")));
                    }
                    if let Some(t) = tags
                        && !t.iter().any(|t| e.tags.contains(t))
                    {
                        missing.push(format!("`tags \"{}\"`", t.join("\"` atau `tags \"")));
                    }
                    if !missing.is_empty() && !Self::exempt(rule, e, used) {
                        let msg = format!(
                            "melanggar {}: relasi {} wajib punya {}",
                            rule.label,
                            self.rel_text(e),
                            missing.join(" dan ")
                        );
                        self.error("E074", e.span, msg);
                    }
                }
            }
        }
    }

    /// Elemen itu sendiri atau leluhur terdekatnya yang berjenis `kind`.
    fn lift_to(&self, i: usize, kind: Kind) -> Option<usize> {
        std::iter::once(i)
            .chain(self.ancestors(i))
            .find(|&n| self.nodes[n].kind == kind)
    }

    /// Siklus di antara elemen berjenis `kind`, dihitung dari relasi interaksi setelah di-lift.
    /// Relasi yang dikecualikan `allow` tidak ikut membentuk graf.
    fn check_cycle(&mut self, rule: &CompiledRule, kind: Kind, edges: &[&EdgeData], used: &mut [bool]) {
        // Sisi graf: (asal, tujuan, relasi pertama yang membentuknya).
        let mut graph: Vec<(usize, usize, &EdgeData)> = Vec::new();
        let mut allowed: Vec<(usize, usize, usize)> = Vec::new();
        for e in edges.iter().filter(|e| !STRUCTURAL_OPS.contains(&e.op.as_str())) {
            let (Some(a), Some(b)) = (self.lift_to(e.from, kind), self.lift_to(e.to, kind)) else {
                continue;
            };
            if a == b {
                continue;
            }
            match rule.allows.iter().position(|x| x.from[e.from] && x.to[e.to]) {
                Some(i) => allowed.push((a, b, i)),
                None if !graph.iter().any(|&(x, y, _)| x == a && y == b) => graph.push((a, b, e)),
                None => {}
            }
        }
        // `allow` terpakai kalau tanpanya sisi itu akan menutup siklus.
        for &(a, b, i) in &allowed {
            if self.path_between(&graph, b, a).is_some() {
                used[i] = true;
            }
        }
        let mut reported: HashSet<usize> = HashSet::new();
        for &(a, b, e) in &graph {
            if reported.contains(&a) {
                continue;
            }
            let Some(back) = self.path_between(&graph, b, a) else {
                continue;
            };
            let mut cycle = vec![a];
            cycle.extend(back);
            reported.extend(cycle.iter().copied());
            let text = cycle
                .iter()
                .map(|&n| self.nodes[n].path.as_str())
                .collect::<Vec<_>>()
                .join(" -> ");
            let msg = format!("melanggar {}: siklus antar-{} `{text}`", rule.label, kind.as_str());
            self.error("E073", e.span, msg);
        }
    }

    /// Jalur terpendek `from` → `to` di graf, termasuk kedua ujungnya.
    fn path_between(&self, graph: &[(usize, usize, &EdgeData)], from: usize, to: usize) -> Option<Vec<usize>> {
        let mut prev: HashMap<usize, usize> = HashMap::new();
        let mut queue = VecDeque::from([from]);
        let mut seen = HashSet::from([from]);
        while let Some(n) = queue.pop_front() {
            if n == to {
                let mut path = vec![to];
                let mut cur = to;
                while let Some(&p) = prev.get(&cur) {
                    path.push(p);
                    cur = p;
                }
                path.reverse();
                return Some(path);
            }
            for &(a, b, _) in graph {
                if a == n && seen.insert(b) {
                    prev.insert(b, n);
                    queue.push_back(b);
                }
            }
        }
        None
    }
}
