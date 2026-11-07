//! Function declarations, such as `func add(a: u8, b: u8) -> u8 { a + b }`.

use crate::ast::{AstNode, identifier::Identifier, stmt::Block, ty::Type};
use crate::source_tracking::fragment::Fragment;

/// A function declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDecl {
    /// Full matching source of the declaration.
    pub matching_source: Fragment,

    /// Modifiers such as `pure` or `unsafe`, in source order. The parser rejects duplicates.
    pub modifiers: Vec<FunctionModifier>,

    /// The name of the function.
    pub name: Identifier,

    /// Generic type parameters, such as the `T` in `func id<T>(t: T) -> T`.
    pub generics: Vec<Identifier>,

    /// The function's parameters, in order.
    pub params: Vec<Param>,

    /// The declared return type, if any.
    pub return_ty: Option<Type>,

    /// The body of the function. Functions declared without a body (`func f();`) have [None].
    pub body: Option<Block>,
}

impl FunctionDecl {
    /// Does this function have the given modifier?
    pub fn has_modifier(&self, kind: FunctionModifierKind) -> bool {
        self.modifiers.iter().any(|modifier| modifier.kind == kind)
    }
}

/// A modifier on a [FunctionDecl].
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionModifier {
    /// The source of the modifier keyword.
    pub matching_source: Fragment,

    /// Which modifier it is.
    pub kind: FunctionModifierKind,
}

impl AstNode for FunctionModifier {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}

/// The kinds of [FunctionModifier]s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FunctionModifierKind {
    /// `pure` -- the function has no side effects.
    Pure,
    /// `unsafe` -- the function has invariants the compiler cannot check.
    Unsafe,
    /// `naked` -- the function has no prologue or epilogue generated for it.
    Naked,
}

impl FunctionModifierKind {
    /// Get the keyword for this modifier.
    pub const fn keyword(self) -> &'static str {
        match self {
            FunctionModifierKind::Pure => "pure",
            FunctionModifierKind::Unsafe => "unsafe",
            FunctionModifierKind::Naked => "naked",
        }
    }
}

/// A parameter of a [FunctionDecl], such as `a: u8`.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// Full matching source of the parameter.
    pub matching_source: Fragment,

    /// The name of the parameter.
    pub name: Identifier,

    /// The type of the parameter.
    pub ty: Type,
}

impl AstNode for Param {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}
