//! Tagged union declarations, such as `union Shape { circle: Circle | square: Square | none }`.

use crate::ast::{AstNode, identifier::Identifier, ty::Type};
use crate::source_tracking::fragment::Fragment;

/// A tagged union declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct UnionDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// The name of the union.
    pub name: Identifier,

    /// Generic type parameters, such as the `T` in `union Option<T> { some: T | none }`.
    pub generics: Vec<Identifier>,

    /// The variants of the union, in order.
    pub variants: Vec<UnionVariant>,
}

/// A variant of a [UnionDecl], such as `some: T` or `none`.
#[derive(Debug, Clone, PartialEq)]
pub struct UnionVariant {
    /// Full matching source of the variant.
    pub matching_source: Fragment,

    /// The name of the variant.
    pub name: Identifier,

    /// The type of data held by this variant, if any.
    pub ty: Option<Type>,
}

impl AstNode for UnionVariant {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}
