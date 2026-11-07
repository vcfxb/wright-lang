//! AST models for type signatures in wright source.

use super::{AstNode, expr::Expr};
use crate::{ast::path::Path, source_tracking::fragment::Fragment};

/// A type signature in source code.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// A primitive type such as `u8` or `bool`.
    Atomic(AtomicTy),
    /// A reference to another type, such as `@u8`.
    Reference(ReferenceTy),
    /// A type referred to by name, such as `String` or `Vec<u8>`.
    Named(NamedTy),
    /// An array or slice type, such as `[u8; 4]` or `[u8]`.
    Array(ArrayTy),
    /// A function type, such as `func(u8, u8) -> bool`.
    Function(FunctionTy),
    /// A type signature that could not be parsed. The parser will have emitted an error for it.
    ///
    /// The fragment is where the type was expected (it may be empty).
    Error(Fragment),
}

impl Type {
    /// Get the matching source for this type signature in source code.
    pub fn matching_source(&self) -> &Fragment {
        match self {
            Type::Atomic(atomic_ty) => &atomic_ty.matching_source,
            Type::Reference(reference_ty) => &reference_ty.matching_source,
            Type::Named(named_ty) => &named_ty.matching_source,
            Type::Array(array_ty) => &array_ty.matching_source,
            Type::Function(function_ty) => &function_ty.matching_source,
            Type::Error(fragment) => fragment,
        }
    }

    /// Attempt to "downcast" this to an atomic type signature if it is one.
    pub fn downcast_primitive(&self) -> Option<&AtomicTy> {
        match self {
            Type::Atomic(atomic) => Some(atomic),
            _ => None,
        }
    }

    /// Attempt to "downcast" this to a reference type signature if it is one.
    pub fn downcast_reference(&self) -> Option<&ReferenceTy> {
        match self {
            Type::Reference(reference) => Some(reference),
            _ => None,
        }
    }

    /// Attempt to "downcast" this to a named type signature if it is one.
    pub fn downcast_named(&self) -> Option<&NamedTy> {
        match self {
            Type::Named(named) => Some(named),
            _ => None,
        }
    }

    /// Attempt to "downcast" this to an array/slice type signature if it is one.
    pub fn downcast_array(&self) -> Option<&ArrayTy> {
        match self {
            Type::Array(array) => Some(array),
            _ => None,
        }
    }

    /// Attempt to "downcast" this to a function type signature if it is one.
    pub fn downcast_function(&self) -> Option<&FunctionTy> {
        match self {
            Type::Function(function) => Some(function),
            _ => None,
        }
    }

    /// Is this an [error](Type::Error) type?
    pub fn is_error(&self) -> bool {
        matches!(self, Type::Error(_))
    }
}

impl AstNode for Type {
    fn matching_source(&self) -> &Fragment {
        Type::matching_source(self)
    }
}

/// The atomic types of wright -- primitive numeric types, boolean, char, etc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum AtomicTyVariant {
    Bool,
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    F32,
    F64,
    Char,
}

impl AtomicTyVariant {
    /// Get the keyword used for this type in source code.
    pub const fn keyword(self) -> &'static str {
        use AtomicTyVariant::*;

        match self {
            Bool => "bool",
            U8 => "u8",
            I8 => "i8",
            U16 => "u16",
            I16 => "i16",
            U32 => "u32",
            I32 => "i32",
            U64 => "u64",
            I64 => "i64",
            F32 => "f32",
            F64 => "f64",
            Char => "char",
        }
    }
}

/// An atomic type signature in wright source code.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub struct AtomicTy {
    pub variant: AtomicTyVariant,
    pub matching_source: Fragment,
}

/// Source code for a reference type signature, such as `@u64`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceTy {
    /// The source code of the target type.
    pub target_ty: Box<Type>,
    /// The fragment of the whole reference.
    pub matching_source: Fragment,
}

/// A named type (such as a reference to a type from the standard libarary or a user defined struct).
///
/// i.e. `MyType<Generics>`
#[derive(Debug, Clone, PartialEq)]
pub struct NamedTy {
    /// The matching source code of the type signature.
    pub matching_source: Fragment,

    /// The name/identifier of the type.
    pub name: Path,

    /// An ordered series of generic type parameters passed to it.
    pub generic_tys: Vec<Type>,
}

/// An array type with a known length (`[T; N]`) or a slice type with an unknown length (`[T]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArrayTy {
    /// The matching source code of the type signature.
    pub matching_source: Fragment,

    /// The type of the elements of the array.
    pub element_ty: Box<Type>,

    /// The length of the array, if specified. Slice types have no length.
    pub length: Option<Box<Expr>>,
}

/// A function type signature, such as `func(u8, u8) -> bool`.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionTy {
    /// The matching source code of the type signature.
    pub matching_source: Fragment,

    /// The types of the function's parameters, in order.
    pub param_tys: Vec<Type>,

    /// The return type of the function, if it has one.
    pub return_ty: Option<Box<Type>>,
}
