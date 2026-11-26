//! Deployment (SPEC §13): environment, node, infra, `deploy`, `omit`, dan relasi infra.

use crate::i18n::tr;
use std::collections::HashMap;

use super::Analyzer;
use super::relations::RelInfo;
use super::resolve::Lookup;
use crate::ast::{Kind, Path};
use crate::diag::Span;
use crate::model::{Deploy, DeployNode, DeploymentElement, Environment, Infra, InfraRole, Relation};

enum Target {
    Container(usize),
    /// Container-nya dihapus `remove` yang ditulis setelah statement ini; statement-nya ikut hilang.
    Dropped,
    Failed,
}

impl Analyzer<'_> {
    fn container_target(&mut self, path: &Path, seq: u64, what: &str) -> Target {
        let lookup = self.lookup(None, path);
        if let Lookup::Found(c) = lookup {
            self.refs.push((path.span, c));
        }
        match lookup {
            Lookup::Found(c) if self.kind(c) == Kind::Container => {
                if self.is_external(c) {
                    let shown = &self.nodes[c].path;
                    let msg = tr(
                        format!("`{shown}` is external, so it isn't deployed or omitted"),
                        format!("`{shown}` eksternal, jadi tidak di-deploy atau di-omit"),
                    );
                    self.error("E701", path.span, msg);
                    Target::Failed
                } else {
                    Target::Container(c)
                }
            }
            Lookup::Found(c) => {
                let (shown, kind) = (&self.nodes[c].path, self.kind(c).as_str());
                let msg = tr(
                    format!("`{what}` must point to a container, not `{shown}` ({kind})"),
                    format!("`{what}` harus menunjuk container, bukan `{shown}` ({kind})"),
                );
                self.error("E702", path.span, msg);
                Target::Failed
            }
            Lookup::Removed(c) if self.nodes[c].removed.is_some_and(|at| seq < at) => Target::Dropped,
            Lookup::Removed(c) => {
                let shown = &self.nodes[c].path;
                let msg = tr(
                    format!("`{shown}` was already removed with `remove`"),
                    format!("`{shown}` sudah dihapus dengan `remove`"),
                );
                self.error("E208", path.span, msg);
                Target::Failed
            }
            other => {
                self.report_lookup(other);
                Target::Failed
            }
        }
    }

    /// Path di dalam environment, tanpa id environment-nya.
    fn env_path(&self, idx: usize) -> String {
        let path = &self.nodes[idx].path;
        path.split_once('.').map_or(path.clone(), |(_, rest)| rest.to_string())
    }

    fn env_parent(&self, idx: usize) -> Option<String> {
        let p = self.nodes[idx].parent?;
        (self.kind(p) != Kind::Environment).then(|| self.env_path(p))
    }

    pub(crate) fn build_environments(&mut self, rels: &[RelInfo]) -> Vec<Environment> {
        let containers: Vec<usize> = self
            .software_order()
            .into_iter()
            .filter(|&i| self.kind(i) == Kind::Container)
            .collect();
        let envs: Vec<usize> = self.envs.iter().copied().filter(|&e| self.live(e)).collect();
        let mut out = Vec::new();
        for e in envs {
            let mut elements = Vec::new();
            let mut deployed: HashMap<usize, Span> = HashMap::new();
            for d in self.descendants(e) {
                let info = &self.info[d];
                let name = self.nodes[d].name.as_ref().map(|t| t.value.clone()).unwrap_or_default();
                match self.kind(d) {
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
                        let Some(path) = self.nodes[d].deploy.clone() else {
                            continue;
                        };
                        let seq = self.nodes[d].seq;
                        match self.container_target(&path, seq, "deploy") {
                            Target::Container(c) => {
                                deployed.entry(c).or_insert(path.span);
                                let info = &self.info[d];
                                elements.push(DeploymentElement::Deploy(Deploy {
                                    id: self.env_path(d),
                                    parent: self.env_parent(d).unwrap_or_default(),
                                    container: self.nodes[c].path.clone(),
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
            let omits: Vec<(Path, u64, Span)> = self.nodes[e]
                .omits
                .iter()
                .map(|o| (o.path.clone(), o.seq, o.span))
                .collect();
            for (path, seq, span) in omits {
                if let Target::Container(c) = self.container_target(&path, seq, "omit") {
                    omitted.push((c, span));
                }
            }
            let env_name = self.nodes[e].id.name.clone();
            let env_span = self.nodes[e].id.span;
            for &c in &containers {
                if self.is_external(c) {
                    continue;
                }
                let is_omitted = omitted.iter().find(|(o, _)| *o == c);
                match (deployed.contains_key(&c), is_omitted) {
                    (false, None) => {
                        let shown = &self.nodes[c].path;
                        let msg = tr(
                            format!("container `{shown}` is neither deployed nor omitted in environment `{env_name}`"),
                            format!("container `{shown}` belum di-`deploy` atau di-`omit` di environment `{env_name}`"),
                        );
                        self.error("E701", env_span, msg);
                    }
                    (true, Some((_, span))) => {
                        let shown = &self.nodes[c].path;
                        let msg = tr(
                            format!("container `{shown}` is both deployed and omitted in environment `{env_name}`"),
                            format!("container `{shown}` di-`deploy` sekaligus di-`omit` di environment `{env_name}`"),
                        );
                        self.error("E701", *span, msg);
                    }
                    _ => {}
                }
            }
            let mut relations = Vec::new();
            for r in rels.iter().filter(|r| self.rels[r.rel].env) {
                let mut root = r.from;
                while let Some(p) = self.nodes[root].parent {
                    root = p;
                }
                if root != e {
                    continue;
                }
                let rel = &self.rels[r.rel];
                relations.push(Relation {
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
            let info = &self.info[e];
            out.push(Environment {
                id: env_name,
                name: self.nodes[e].name.as_ref().map(|t| t.value.clone()).unwrap_or_default(),
                description: info.description.clone(),
                tags: info.tags.clone(),
                meta: info.meta.clone(),
                elements,
                relations,
                omitted: omitted.iter().map(|(c, _)| self.nodes[*c].path.clone()).collect(),
            });
        }
        out
    }
}
