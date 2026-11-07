//! Abstract syntax trees related to declarations (items) in source code.

use super::{AstNode, DocComment};
use crate::source_tracking::fragment::Fragment;

pub mod constant;
pub mod enumeration;
pub mod function;
pub mod implementation;
pub mod import;
pub mod module;
pub mod record;
pub mod type_alias;
pub mod union;

/// A declaration, such as a function, record, or import, along with its documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Outer doc comments (`///` and `/** */`) documenting this item.
    pub docs: Vec<DocComment>,

    /// The visibility of this item.
    pub visibility: Visibility,

    /// The declaration itself.
    pub kind: ItemKind,
}

impl Item {
    /// Is this item public?
    pub fn is_public(&self) -> bool {
        matches!(self.visibility, Visibility::Public(_))
    }
}

impl AstNode for Item {
    fn matching_source(&self) -> &Fragment {
        self.kind.matching_source()
    }
}

/// The visibility of an [Item] or record field.
#[derive(Debug, Clone, PartialEq)]
pub enum Visibility {
    /// Not visible outside of the enclosing module (the default).
    Private,
    /// Marked with `pub`. The fragment contains the `pub` keyword.
    Public(Fragment),
}

/// The different kinds of [Item]s.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub enum ItemKind {
    Import(import::ImportDecl),
    Const(constant::ConstDecl),
    TypeAlias(type_alias::TypeAlias),
    Function(function::FunctionDecl),
    Record(record::RecordDecl),
    Enum(enumeration::EnumDecl),
    Union(union::UnionDecl),
    Impl(implementation::ImplDecl),
    Module(module::ModuleDecl),
}

impl ItemKind {
    /// Get the source of the whole declaration (including any `pub` keyword, but not doc comments).
    pub fn matching_source(&self) -> &Fragment {
        match self {
            ItemKind::Import(decl) => &decl.matching_source,
            ItemKind::Const(decl) => &decl.matching_source,
            ItemKind::TypeAlias(decl) => &decl.matching_source,
            ItemKind::Function(decl) => &decl.matching_source,
            ItemKind::Record(decl) => &decl.matching_source,
            ItemKind::Enum(decl) => &decl.matching_source,
            ItemKind::Union(decl) => &decl.matching_source,
            ItemKind::Impl(decl) => &decl.matching_source,
            ItemKind::Module(decl) => &decl.matching_source,
        }
    }

    /// Get a short description of this kind of item, such as "function" or "record", for use in diagnostics.
    pub const fn describe(&self) -> &'static str {
        match self {
            ItemKind::Import(_) => "import",
            ItemKind::Const(_) => "constant",
            ItemKind::TypeAlias(_) => "type alias",
            ItemKind::Function(_) => "function",
            ItemKind::Record(_) => "record",
            ItemKind::Enum(_) => "enum",
            ItemKind::Union(_) => "union",
            ItemKind::Impl(_) => "impl block",
            ItemKind::Module(_) => "module",
        }
    }
}
