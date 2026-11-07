//! Module declarations, such as `mod math;` or `mod math { ... }`.

use super::Item;
use crate::ast::{DocComment, identifier::Identifier};
use crate::source_tracking::fragment::Fragment;

/// A module declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// The name of the module.
    pub name: Identifier,

    /// Inner doc comments (`//!` and `/*! */`) at the start of an inline module's body.
    pub inner_docs: Vec<DocComment>,

    /// The items of an inline module (`mod name { ... }`), or [None] for a module declared to be in another file
    /// (`mod name;`).
    pub items: Option<Vec<Item>>,
}
