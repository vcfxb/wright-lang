//! Record declarations, such as `record Point { x: i32, y: i32 }`.

use super::Visibility;
use crate::ast::{AstNode, identifier::Identifier, ty::Type};
use crate::source_tracking::fragment::Fragment;

/// A record (struct) declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// The name of the record.
    pub name: Identifier,

    /// Generic type parameters, such as the `T` in `record Wrapper<T> { inner: T }`.
    pub generics: Vec<Identifier>,

    /// The fields of the record, in order.
    pub fields: Vec<RecordField>,
}

/// A field of a [RecordDecl], such as `pub x: i32`.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordField {
    /// Full matching source of the field.
    pub matching_source: Fragment,

    /// The visibility of the field.
    pub visibility: Visibility,

    /// The name of the field.
    pub name: Identifier,

    /// The type of the field.
    pub ty: Type,
}

impl AstNode for RecordField {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}
