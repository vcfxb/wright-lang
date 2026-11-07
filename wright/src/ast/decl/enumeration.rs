//! Enum declarations, such as `enum Color { Red, Green, Blue }`.

use crate::ast::{AstNode, expr::Expr, identifier::Identifier};
use crate::source_tracking::fragment::Fragment;

/// An enumeration declaration. Enums in wright are a set of named values with no associated data -- see
/// [UnionDecl](super::union::UnionDecl) for tagged unions.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// The name of the enum.
    pub name: Identifier,

    /// The variants of the enum, in order.
    pub variants: Vec<EnumVariant>,
}

/// A variant of an [EnumDecl], such as `Red` or `Red = 1`.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumVariant {
    /// Full matching source of the variant.
    pub matching_source: Fragment,

    /// The name of the variant.
    pub name: Identifier,

    /// The explicit discriminant value of the variant, if specified.
    pub discriminant: Option<Expr>,
}

impl AstNode for EnumVariant {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}
