//! [Identifier]s are used throughout wright as variable names, type names, function names, etc.
//! Their modeling is pretty simple, and is defined here.
//!
//! [Identifier]: https://en.wikipedia.org/wiki/Identifier

use super::AstNode;
use crate::source_tracking::fragment::Fragment;

/// Identifiers are used as names for variables, functions, modules, etc.
/// These are defined using [Fragment]s of source code, which will contain the identifier itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Identifier {
    /// The fragment of source code containing the identifier.
    ///
    /// This is empty if the identifier is [missing](Identifier::is_missing).
    pub fragment: Fragment,
}

impl Identifier {
    /// Get the identifier as a string.
    pub fn as_str(&self) -> &str {
        self.fragment.as_str()
    }

    /// Was this identifier missing from the source code?
    ///
    /// The parser produces missing identifiers (with empty fragments, located where the identifier was expected)
    /// when recovering from syntax errors.
    pub fn is_missing(&self) -> bool {
        self.fragment.is_empty()
    }
}

impl AstNode for Identifier {
    fn matching_source(&self) -> &Fragment {
        &self.fragment
    }
}
