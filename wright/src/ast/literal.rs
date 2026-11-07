//! AST node models representing literal values in source code.

use super::AstNode;
use crate::source_tracking::fragment::Fragment;
use num::BigUint;

/// Any literal value in source code.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub enum Literal {
    Integer(IntegerLiteral),
    Float(FloatLiteral),
    Boolean(BooleanLiteral),
    String(StringLiteral),
    FormatString(FormatStringLiteral),
    Char(CharLiteral),
}

impl AstNode for Literal {
    fn matching_source(&self) -> &Fragment {
        match self {
            Literal::Integer(lit) => &lit.fragment,
            Literal::Float(lit) => &lit.fragment,
            Literal::Boolean(lit) => &lit.fragment,
            Literal::String(lit) => &lit.fragment,
            Literal::FormatString(lit) => &lit.fragment,
            Literal::Char(lit) => &lit.fragment,
        }
    }
}

/// An integer literal from source. This only contains unsigned integers as writing negative numbers is considered
/// to be a combination of an integer literal with a unary negation.
#[derive(Debug, Clone, PartialEq)]
pub struct IntegerLiteral {
    /// The [Fragment] of source code containing this integer literal.
    pub fragment: Fragment,

    /// The value of the integer parsed from the matching source.
    pub value: BigUint,
}

/// A floating point literal from source, such as `1.5` or `2e-3`. Like [IntegerLiteral]s, these are never negative.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatLiteral {
    /// The [Fragment] of source code containing this float literal.
    pub fragment: Fragment,

    /// The value of the float (parsed at the highest available precision -- type checking decides whether this is
    /// an `f32` or an `f64`).
    pub value: f64,
}

/// A boolean literal from source.
#[derive(Debug, Clone, PartialEq)]
pub struct BooleanLiteral {
    /// The [Fragment] of source code containing this boolean literal.
    pub fragment: Fragment,

    /// The value of the boolean literal.
    pub value: bool,
}

/// A string literal from source, such as `"hello\n"`.
#[derive(Debug, Clone, PartialEq)]
pub struct StringLiteral {
    /// The [Fragment] of source code containing this literal (including the quotes).
    pub fragment: Fragment,

    /// The value of the string, with escape sequences processed.
    pub value: String,
}

/// A format string literal from source, such as `` `hello {name}` ``.
#[derive(Debug, Clone, PartialEq)]
pub struct FormatStringLiteral {
    /// The [Fragment] of source code containing this literal (including the backticks).
    pub fragment: Fragment,

    /// The contents of the format string, with escape sequences processed. Interpolated segments are not parsed
    /// yet, and are left in the string as written.
    pub value: String,
}

/// A character literal from source, such as `'a'` or `'\u{1F600}'`.
#[derive(Debug, Clone, PartialEq)]
pub struct CharLiteral {
    /// The [Fragment] of source code containing this literal (including the quotes).
    pub fragment: Fragment,

    /// The value of the character, with escape sequences processed.
    pub value: char,
}
