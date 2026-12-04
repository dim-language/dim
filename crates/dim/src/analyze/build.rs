//! Perakitan elemen dan relasi hasil analisis (SPEC §16).

use std::collections::HashMap;

use super::Analyzer;
use super::relations::RelInfo;
use crate::ast::Kind;
use crate::model::{
    Base, Code, Component, Container, ContainerRole, Element, Endpoint, Person, Relation, Source, System,
};

impl Analyzer<'_> {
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
}
