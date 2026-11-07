//! [Path]s are used in import statements, and can take the place of an [Identifier] in many places.

use super::{AstNode, identifier::Identifier};
use crate::source_tracking::fragment::Fragment;

/// A double-colon separated path/reference to a module/function. This can be used in an `import` declaration and
/// some other places. [Path]s with length of 1 are just [Identifier]s -- [Identifier]s can be considered paths in some
/// instances.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    /// The [Fragment] of source code containing the full source of this path (including the double-colon separators).
    pub full_path: Fragment,

    /// The first (left-most) identifier in this [Path]. This can also be considered the "root" of the path --
    /// the module that the following item/identifier can be found in.
    pub head: Identifier,

    /// The rest of the [Path], following the first separator.
    pub tail: Vec<Identifier>,
}

impl Path {
    /// Iterate over all the segments of this path, starting with [Path::head].
    pub fn segments(&self) -> impl Iterator<Item = &Identifier> {
        std::iter::once(&self.head).chain(self.tail.iter())
    }

    /// Get the last segment of this path (the name of the item it refers to).
    pub fn last(&self) -> &Identifier {
        self.tail.last().unwrap_or(&self.head)
    }

    /// If this path is a single identifier, get it.
    pub fn as_identifier(&self) -> Option<&Identifier> {
        self.tail.is_empty().then_some(&self.head)
    }
}

impl AstNode for Path {
    fn matching_source(&self) -> &Fragment {
        &self.full_path
    }
}
