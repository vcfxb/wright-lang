//! Constant declarations, such as `const MAX: u8 = 255;`.

use crate::ast::{expr::Expr, identifier::Identifier, ty::Type};
use crate::source_tracking::fragment::Fragment;

/// A constant declaration in wright source code.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// The name of the constant.
    pub name: Identifier,

    /// The declared type of the constant, if specified.
    pub ty: Option<Type>,

    /// The value of the constant.
    pub value: Expr,
}
