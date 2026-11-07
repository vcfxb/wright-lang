//! Implementation blocks, such as `impl Point { func origin() -> Point { ... } }`.

use super::Item;
use crate::ast::{identifier::Identifier, ty::Type};
use crate::source_tracking::fragment::Fragment;

/// An `impl` block, which associates items (functions, constants, and type aliases) with a type.
#[derive(Debug, Clone, PartialEq)]
pub struct ImplDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// Generic type parameters, such as the `T` in `impl<T> Wrapper<T> { ... }`.
    pub generics: Vec<Identifier>,

    /// The type the items are associated with.
    pub target: Type,

    /// The items in the block. The parser only allows functions, constants, and type aliases here.
    pub items: Vec<Item>,
}
