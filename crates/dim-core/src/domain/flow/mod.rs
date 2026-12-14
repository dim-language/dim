pub(crate) mod model;
mod rules;
pub(crate) use rules::{FlowRules, has_branch};

use crate::ast::{Block, Ident, Text};
use crate::diag::Span;

pub(crate) struct FlowDecl {
    pub id: Ident,
    pub name: Option<Text>,
    pub body: Block,
    pub span: Span,
    pub removed: bool,
    pub removed_branches: Vec<String>,
}
