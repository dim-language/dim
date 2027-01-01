//! Borrowed, fully qualified IDs from a resolved model. No path allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementId<'a>(pub &'a str);

impl<'a> ElementId<'a> {
    pub fn parent(self) -> Option<Self> {
        self.0.rsplit_once('.').map(|(parent, _)| Self(parent))
    }

    /// The full path followed by each parent path up to the root.
    pub fn lineage(self) -> impl Iterator<Item = &'a str> {
        std::iter::successors(Some(self), |id| id.parent()).map(|id| id.0)
    }

    pub fn is_within(self, root: Self) -> bool {
        self == root || self.is_descendant_of(root)
    }

    pub fn is_descendant_of(self, root: Self) -> bool {
        self.0.strip_prefix(root.0).is_some_and(|rest| rest.starts_with('.'))
    }

    pub fn is_ancestor_of(self, other: Self) -> bool {
        other.is_descendant_of(self)
    }
}

pub fn within(id: &str, root: &str) -> bool {
    ElementId(id).is_within(ElementId(root))
}

#[test]
fn paths_match_whole_segments() {
    let root = ElementId("shop.api");
    let child = ElementId("shop.api.get");
    assert_eq!(child.parent(), Some(root));
    assert!(root.is_ancestor_of(child));
    assert!(child.is_within(root));
    assert!(root.is_within(root));
    assert!(!root.is_descendant_of(root));
    assert!(!within("shop.apis", root.0));
    assert_eq!(ElementId("shop").parent(), None);
}
