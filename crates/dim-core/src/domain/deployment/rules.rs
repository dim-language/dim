//! Deployment (SPEC §13): environment, node, infra, `deploy`, `omit`, dan relasi infra.

use crate::ast::{Kind, Path};
use crate::diag::{Diagnostic, Span};
use crate::domain::relation::RelInfo;
use crate::domain::values::err;
use crate::domain::{element::ElementTree, relation::Rel};
use crate::i18n::tr;
use crate::model::{Deploy, DeployNode, DeploymentElement, Environment, Infra, InfraRole, Relation};
use crate::resolution::{Lookup, References};
use std::collections::HashMap;

enum Target {
    Container(usize),
    /// Container-nya dihapus `remove` yang ditulis setelah statement ini; statement-nya ikut hilang.
    Dropped,
    Failed,
}

pub(crate) struct DeploymentRules<'a> {
    pub tree: ElementTree<'a>,
    pub rels: &'a [Rel],
    pub refs: &'a mut References,
    pub diags: &'a mut Vec<Diagnostic>,
}

impl DeploymentRules<'_> {
    fn container_target(&mut self, path: &Path, seq: u64, what: &str) -> Target {
        let lookup = self.tree.symbols.lookup(None, path);
        if let Lookup::Found(c) = lookup {
            self.refs.record(path.span, c);
        }
        match lookup {
            Lookup::Found(c) if self.tree.symbols.kind(c) == Kind::Container => {
                if self.tree.is_external(c) {
                    let shown = &self.tree.symbols.nodes[c].path;
                    let msg = tr(
                        format!("`{shown}` is external, so it isn't deployed or omitted"),
                        format!("`{shown}` eksternal, jadi tidak di-deploy atau di-omit"),
                    );
                    err(self.diags, "E701", path.span, msg);
                    Target::Failed
                } else {
                    Target::Container(c)
                }
            }
            Lookup::Found(c) => {
                let (shown, kind) = (&self.tree.symbols.nodes[c].path, self.tree.symbols.kind(c).as_str());
                let msg = tr(
                    format!("`{what}` must point to a container, not `{shown}` ({kind})"),
                    format!("`{what}` harus menunjuk container, bukan `{shown}` ({kind})"),
                );
                err(self.diags, "E702", path.span, msg);
                Target::Failed
            }
            Lookup::Removed(c) if self.tree.symbols.nodes[c].removed.is_some_and(|at| seq < at) => Target::Dropped,
            Lookup::Removed(c) => {
                let shown = &self.tree.symbols.nodes[c].path;
                let msg = tr(
                    format!("`{shown}` was already removed with `remove`"),
                    format!("`{shown}` sudah dihapus dengan `remove`"),
                );
                err(self.diags, "E208", path.span, msg);
                Target::Failed
            }
            other => {
                self.tree.symbols.report_lookup(other, self.diags);
                Target::Failed
            }
        }
    }

    /// Path di dalam environment, tanpa id environment-nya.
    fn env_path(&self, idx: usize) -> String {
        let path = &self.tree.symbols.nodes[idx].path;
        path.split_once('.').map_or(path.clone(), |(_, rest)| rest.to_string())
    }

    fn env_parent(&self, idx: usize) -> Option<String> {
        let p = self.tree.symbols.nodes[idx].parent?;
        (self.tree.symbols.kind(p) != Kind::Environment).then(|| self.env_path(p))
    }

    pub(crate) fn build_environments(&mut self, rels: &[RelInfo]) -> Vec<Environment> {
        let containers: Vec<usize> = self
            .tree
            .symbols
            .software_order()
            .into_iter()
            .filter(|&i| self.tree.symbols.kind(i) == Kind::Container)
            .collect();
        let envs: Vec<usize> = self
            .tree
            .symbols
            .envs
            .iter()
            .copied()
            .filter(|&e| self.tree.symbols.live(e))
            .collect();
        let mut out = Vec::new();
        for e in envs {
            let mut elements = Vec::new();
            let mut deployed: HashMap<usize, Span> = HashMap::new();
            for d in self.tree.symbols.descendants(e) {
                let info = &self.tree.info[d];
                let name = self.tree.symbols.nodes[d]
                    .name
                    .as_ref()
                    .map(|t| t.value.clone())
                    .unwrap_or_default();
                match self.tree.symbols.kind(d) {
                    Kind::Node => elements.push(DeploymentElement::Node(DeployNode {
                        id: self.env_path(d),
                        parent: self.env_parent(d),
                        name,
                        description: info.description.clone(),
                        techs: info.techs.clone(),
                        tags: info.tags.clone(),
                        meta: info.meta.clone(),
                    })),
                    Kind::Infra => elements.push(DeploymentElement::Infra(Infra {
                        id: self.env_path(d),
                        parent: self.env_parent(d).unwrap_or_default(),
                        name,
                        role: info.infra_role.unwrap_or(InfraRole::LoadBalancer),
                        description: info.description.clone(),
                        techs: info.techs.clone(),
                        tags: info.tags.clone(),
                        meta: info.meta.clone(),
                    })),
                    Kind::Deploy => {
                        let Some(path) = self.tree.symbols.nodes[d].deploy.clone() else {
                            continue;
                        };
                        let seq = self.tree.symbols.nodes[d].seq;
                        match self.container_target(&path, seq, "deploy") {
                            Target::Container(c) => {
                                deployed.entry(c).or_insert(path.span);
                                let info = &self.tree.info[d];
                                elements.push(DeploymentElement::Deploy(Deploy {
                                    id: self.env_path(d),
                                    parent: self.env_parent(d).unwrap_or_default(),
                                    container: self.tree.symbols.nodes[c].path.clone(),
                                    replicas: info.replicas.unwrap_or(1),
                                    description: info.description.clone(),
                                    tags: info.tags.clone(),
                                    meta: info.meta.clone(),
                                }));
                            }
                            Target::Dropped | Target::Failed => {}
                        }
                    }
                    _ => {}
                }
            }
            let mut omitted: Vec<(usize, Span)> = Vec::new();
            let omits: Vec<(Path, u64, Span)> = self.tree.symbols.nodes[e]
                .omits
                .iter()
                .map(|o| (o.path.clone(), o.seq, o.span))
                .collect();
            for (path, seq, span) in omits {
                if let Target::Container(c) = self.container_target(&path, seq, "omit") {
                    omitted.push((c, span));
                }
            }
            let env_name = self.tree.symbols.nodes[e].id.name.clone();
            let env_span = self.tree.symbols.nodes[e].id.span;
            for &c in &containers {
                if self.tree.is_external(c) {
                    continue;
                }
                let is_omitted = omitted.iter().find(|(o, _)| *o == c);
                match (deployed.contains_key(&c), is_omitted) {
                    (false, None) => {
                        let shown = &self.tree.symbols.nodes[c].path;
                        let msg = tr(
                            format!("container `{shown}` is neither deployed nor omitted in environment `{env_name}`"),
                            format!("container `{shown}` belum di-`deploy` atau di-`omit` di environment `{env_name}`"),
                        );
                        err(self.diags, "E701", env_span, msg);
                    }
                    (true, Some((_, span))) => {
                        let shown = &self.tree.symbols.nodes[c].path;
                        let msg = tr(
                            format!("container `{shown}` is both deployed and omitted in environment `{env_name}`"),
                            format!("container `{shown}` di-`deploy` sekaligus di-`omit` di environment `{env_name}`"),
                        );
                        err(self.diags, "E701", *span, msg);
                    }
                    _ => {}
                }
            }
            let mut relations = Vec::new();
            for r in rels.iter().filter(|r| self.rels[r.rel].env) {
                let mut root = r.from;
                while let Some(p) = self.tree.symbols.nodes[root].parent {
                    root = p;
                }
                if root != e {
                    continue;
                }
                let rel = &self.rels[r.rel];
                relations.push(Relation {
                    runtime: None,
                    id: rel.id.name.clone(),
                    from: self.env_path(r.from),
                    to: self.env_path(r.to),
                    op: r.op,
                    category: r.op.category(),
                    label: rel.label.as_ref().map(|t| t.value.clone()),
                    data: Vec::new(),
                    techs: r.techs.clone(),
                    description: r.description.clone(),
                    tags: r.tags.clone(),
                    meta: r.meta.clone(),
                });
            }
            let info = &self.tree.info[e];
            out.push(Environment {
                id: env_name,
                name: self.tree.symbols.nodes[e]
                    .name
                    .as_ref()
                    .map(|t| t.value.clone())
                    .unwrap_or_default(),
                description: info.description.clone(),
                tags: info.tags.clone(),
                meta: info.meta.clone(),
                elements,
                relations,
                omitted: omitted
                    .iter()
                    .map(|(c, _)| self.tree.symbols.nodes[*c].path.clone())
                    .collect(),
            });
        }
        out
    }
}
