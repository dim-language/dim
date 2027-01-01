//! State shared by the Exact adapters. Compilation owns the two model snapshots.
use super::{compilation::Compilation, persistence::Job, Project};
use std::collections::HashMap;

/// The editor's data source.
pub struct DimEditor {
    pub(super) project: Project,
    /// Whether `project` was read from storage (the first frame shows the example before it is).
    pub(super) loaded: bool,
    /// Goes up whenever the project changes other than by typing; the view and the map follow it.
    pub(super) rev: u64,
    pub(super) jobs: HashMap<String, Job>,
    pub(super) compilation: Compilation,
}

impl Default for DimEditor {
    fn default() -> Self {
        DimEditor {
            project: Project::example(),
            loaded: false,
            rev: 0,
            jobs: HashMap::new(),
            compilation: Compilation::default(),
        }
    }
}
