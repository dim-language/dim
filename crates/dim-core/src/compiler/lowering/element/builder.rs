//! Perakitan elemen hasil analisis (SPEC §16).

use super::ElementTree;
use crate::compiler::lowering::{code::code_form, endpoint, types::TypeResolver};
use crate::model::Kind;
use crate::model::{Base, Code, Component, Container, ContainerRole, Element, Person, Source, System};

pub(crate) fn build(types: &mut TypeResolver<'_>, order: &[usize]) -> Vec<Element> {
    for &i in order {
        if types.tree.symbols.kind(i) == Kind::Alias {
            types.alias_type(i);
        }
    }
    order.iter().filter_map(|&i| element(types, i)).collect()
}

impl ElementTree<'_> {
    fn base(&self, i: usize) -> Base {
        let n = &self.symbols.nodes[i];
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
            parent: n.parent.map(|p| self.symbols.nodes[p].path.clone()),
            name: n.name.as_ref().map(|t| t.value.clone()).unwrap_or_default(),
            description: info.description.clone(),
            tags: info.tags.clone(),
            source,
            verify: info.verify.clone(),
            meta: info.meta.clone(),
        }
    }
}

fn element(types: &mut TypeResolver<'_>, i: usize) -> Option<Element> {
    let kind = types.tree.symbols.kind(i);
    let base = types.tree.base(i);
    Some(match kind {
        Kind::Person => Element::Person(Person { base }),
        Kind::System => Element::System(System {
            base,
            external: types.tree.info[i].external.is_some(),
        }),
        Kind::Container => {
            let info = &types.tree.info[i];
            Element::Container(Container {
                base,
                role: info.container_role.unwrap_or(ContainerRole::Service),
                paradigms: info.paradigms.clone(),
                techs: info.techs.clone(),
                external: types.tree.is_external(i),
                prefix: info.prefix.as_ref().map(|(p, _)| p.clone()),
                auth: info.auth.as_ref().map(|(a, _)| a.clone()),
                rates: info.rates.iter().map(|(r, _)| r.clone()).collect(),
            })
        }
        Kind::Component => {
            let info = &types.tree.info[i];
            Element::Component(Component {
                base,
                paradigms: info.paradigms.clone(),
                techs: info.techs.clone(),
                prefix: info.prefix.as_ref().map(|(p, _)| p.clone()),
                auth: info.auth.as_ref().map(|(a, _)| a.clone()),
                rates: info.rates.iter().map(|(r, _)| r.clone()).collect(),
            })
        }
        Kind::Endpoint => Element::Endpoint(endpoint::endpoint(types, i, base)?),
        k if k.is_code() => Element::Code(Code {
            base,
            form: code_form(types, i)?,
        }),
        _ => return None,
    })
}
