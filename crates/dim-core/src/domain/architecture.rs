//! Architecture policies over resolved models. No syntax or diagnostic state.
use crate::model::{Element, Model, ModelIndex, Relation, Rule};
use std::collections::HashSet;

pub(crate) const DEPTHS: &[&str] = &["system", "container", "component", "code"];
pub(crate) const STATUSES: &[&str] = &["proposed", "accepted", "deprecated", "rejected", "superseded"];

pub(crate) enum StableIdProblem<'a> {
    Duplicate(&'a str),
    Invalid,
}

impl Element {
    pub fn stable_id(&self) -> Option<&str> {
        self.base().meta.as_ref()?.get("stableId")?.as_str()
    }
}

impl Model {
    pub(crate) fn stable_id_problems(&self) -> impl Iterator<Item = (&Element, StableIdProblem<'_>)> {
        let mut seen = HashSet::new();
        self.elements.iter().filter_map(move |element| {
            element.base().meta.as_ref()?.get("stableId")?;
            match element.stable_id() {
                Some(id) if !id.is_empty() && id.trim() == id => {
                    (!seen.insert(id)).then_some((element, StableIdProblem::Duplicate(id)))
                }
                _ => Some((element, StableIdProblem::Invalid)),
            }
        })
    }
}

pub(crate) enum Violation<'a> {
    Cycle(&'a str, &'a str, crate::model::Cycle<'a>),
    Denied(&'a Relation, &'a str),
}

impl Rule {
    pub(crate) fn violations<'a>(&'a self, model: &'a Model, index: &ModelIndex<'_>) -> Vec<Violation<'a>> {
        match self {
            Self::Acyclic { message } => model
                .container_cycles()
                .into_iter()
                .map(|(id, cycle)| Violation::Cycle(id, message, cycle))
                .collect(),
            Self::Deny {
                from,
                to,
                except,
                op,
                message,
            } => {
                let from = from.matcher(model, index);
                let to = to.matcher(model, index);
                let except = except.as_ref().map(|s| s.matcher(model, index));
                model
                    .relations
                    .iter()
                    .filter(|r| {
                        op.is_none_or(|o| o == r.op)
                            && from(&r.from)
                            && to(&r.to)
                            && !except.as_ref().is_some_and(|s| s(&r.from))
                    })
                    .map(|r| Violation::Denied(r, message))
                    .collect()
            }
        }
    }
}

pub(crate) fn valid_date(s: &str) -> bool {
    let d: Vec<_> = s.split('-').collect();
    if d.len() != 3
        || d[0].len() != 4
        || d[1].len() != 2
        || d[2].len() != 2
        || !d.iter().all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let y = d[0].parse::<u32>().unwrap();
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let max = match d[1] {
        "02" => {
            if leap {
                29
            } else {
                28
            }
        }
        "04" | "06" | "09" | "11" => 30,
        "01" | "03" | "05" | "07" | "08" | "10" | "12" => 31,
        _ => 0,
    };
    y > 0 && (1..=max).contains(&d[2].parse::<u32>().unwrap())
}
