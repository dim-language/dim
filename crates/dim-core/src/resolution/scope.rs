#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Scope {
    Software,
    Environments,
    Children(usize),
}

impl Scope {
    pub(super) fn new(parent: Option<usize>, env: bool) -> Self {
        match parent {
            Some(i) => Self::Children(i),
            None if env => Self::Environments,
            None => Self::Software,
        }
    }
}
