//! Software relation eligibility (SPEC §7.5, §9.4). Both parsing and editing
//! supply the same resolved facts. Source spans and diagnostics stay with the caller.
use crate::model::{ContainerRole, Element, ElementId, Kind, Model, Op, Protocol};

#[derive(Clone, Copy)]
pub(crate) struct End<'a> {
    pub id: ElementId<'a>,
    pub kind: Kind,
    pub role: Option<ContainerRole>,
    pub event: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Violation {
    Deployment,
    Recursion,
    Nested,
    Structural,
    People,
    PersonOp,
    PersonTarget,
    PersonEndpoint,
    EndpointOp,
    StorageUse,
    CallPerson,
    StorageCall,
    NotStorage,
    NotQueue,
}

impl<'a> End<'a> {
    fn resolve(model: &'a Model, id: &str) -> Option<Self> {
        let e = model.element(id)?;
        let role = model.container_of(id).map(|c| c.role);
        Some(Self {
            id: ElementId(e.id()),
            kind: Kind::from_keyword(e.keyword())?,
            role,
            event: matches!(e, Element::Endpoint(ep) if matches!(ep.protocol, Protocol::Event(_))),
        })
    }

    pub(crate) fn check(self, op: Op, to: Self) -> Result<(), Violation> {
        use Kind::*;
        use Violation::*;
        let (a, b) = (self.kind, to.kind);
        if a.is_deployment() || b.is_deployment() {
            return Err(Deployment);
        }
        if self.id == to.id && !(op == Op::Call && matches!(a, Function | Method)) {
            return Err(Recursion);
        }
        if self.id.is_ancestor_of(to.id) || self.id.is_descendant_of(to.id) {
            return Err(Nested);
        }
        if op.is_structural() {
            let allowed = match op {
                Op::Inherits => matches!((a, b), (Class, Class) | (Interface, Interface)),
                Op::Implements => (a, b) == (Class, Interface),
                _ => matches!(a, Class | Record) && matches!(b, Class | Interface | Record | Enum | Union | Alias),
            };
            return allowed.then_some(()).ok_or(Structural);
        }
        // §10.8 governs the contract even inside a storage or queue container.
        if b == Endpoint {
            if a == Person {
                return Err(PersonEndpoint);
            }
            return match (to.event, op) {
                (false, Op::Call) | (true, Op::Publish | Op::Subscribe) => Ok(()),
                _ => Err(EndpointOp),
            };
        }
        if a == Person {
            return match () {
                _ if b == Person => Err(People),
                _ if op != Op::Use => Err(PersonOp),
                _ if b != System && to.role != Some(ContainerRole::App) => Err(PersonTarget),
                _ => Ok(()),
            };
        }
        let storage = matches!(
            to.role,
            Some(ContainerRole::Database | ContainerRole::Storage | ContainerRole::Cache)
        );
        let queue = to.role == Some(ContainerRole::Queue);
        match op {
            Op::Use if storage || queue => Err(StorageUse),
            Op::Call if b == Person => Err(CallPerson),
            Op::Call if storage || queue => Err(StorageCall),
            Op::Read | Op::Write if !storage => Err(NotStorage),
            Op::Publish | Op::Subscribe if !(b == Container && queue) => Err(NotQueue),
            _ => Ok(()),
        }
    }
}

impl Model {
    /// Operations allowed by the endpoints alone. The complete edit still
    /// needs validation against data, contracts and project-wide rules.
    pub fn relation_ops(&self, from: &str, to: &str) -> Vec<Op> {
        let (Some(a), Some(b)) = (End::resolve(self, from), End::resolve(self, to)) else {
            return vec![];
        };
        use Op::*;
        let mut allowed: Vec<_> = Op::ALL.iter().copied().filter(|op| a.check(*op, b).is_ok()).collect();
        // Exhaustive ordering forces new operations to declare their menu priority.
        allowed.sort_by_key(|op| match op {
            Call => 0,
            Use => 1,
            Write => 2,
            Read => 3,
            Publish => 4,
            Subscribe => 5,
            Refers => 6,
            Inherits => 7,
            Implements => 8,
            Owns => 9,
        });
        allowed
    }
}

pub(crate) enum InfraViolation {
    InvalidEnd,
    DeployPair,
    Operation,
    DifferentEnvironments,
}

pub(crate) fn check_infra(from: Kind, op: Op, to: Kind, same_environment: bool) -> Result<(), InfraViolation> {
    let valid = |k| matches!(k, Kind::Infra | Kind::Deploy);
    if !valid(from) || !valid(to) {
        Err(InfraViolation::InvalidEnd)
    } else if from != Kind::Infra && to != Kind::Infra {
        Err(InfraViolation::DeployPair)
    } else if !matches!(op, Op::Use | Op::Call) {
        Err(InfraViolation::Operation)
    } else if !same_environment {
        Err(InfraViolation::DifferentEnvironments)
    } else {
        Ok(())
    }
}
