//! Token models.

use crate::source_tracking::fragment::Fragment;

/// A token in wright source code.
#[derive(Debug, Clone)]
pub struct Token {
    /// What type of token this is.
    pub variant: TokenTy,
    /// The matching fragment of source code -- this contains the location and length data for the token.
    pub fragment: Fragment,
}

/// The different types of tokens in wright source.
///
/// This enum is also used directly as the terminal type of the generated parser (see [crate::parser]), which is why
/// every variant is field-less and the names line up with the token names in `src/parser/wright.llw`.
#[rustfmt::skip] // Turn off auto reformat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
// Allow missing docs (most of these should be self-evident).
#[allow(missing_docs)]
pub enum TokenTy {
    LeftCurly, RightCurly,
    LeftBracket, RightBracket,
    LeftParen, RightParen,

    Plus, PlusEq,
    Star, StarEq,
    Div, DivEq,
    Xor, XorEq,
    Mod, ModEq,
    Bang, BangEq,

    Minus, MinusEq, SingleArrow,
    Eq, EqEq, DoubleArrow,

    Lt, LtEq, LtLt, LtLtEq,
    Gt, GtEq, GtGt, GtGtEq,
    And, AndEq, AndAnd,
    Or, OrEq, OrOr,
    Colon, ColonEq, ColonColon,
    Dot, DotDot, DotDotEq,

    At,
    Tilde,
    Semi,
    Comma,
    Hash,
    Question,
    Dollar,

    // Not in the same group as the other ones there since it can be used at the start of identifiers.
    Underscore,

    Identifier,

    /// A non-documenting `// ...` comment.
    LineComment,
    /// A non-documenting `/* ... */` comment.
    BlockComment,

    /// A `/// ...` comment documenting the item that follows it.
    OuterDocComment,
    /// A `/** ... */` comment documenting the item that follows it.
    OuterBlockDocComment,
    /// A `//! ...` comment documenting the enclosing item (or file).
    InnerDocComment,
    /// A `/*! ... */` comment documenting the enclosing item (or file).
    InnerBlockDocComment,

    /// Indicates a block style comment without termination.
    /// Separate from the other comment variants to indicate that
    /// unterminated comments will be handled differently (they produce errors).
    UnterminatedBlockComment,

    KwRecord,
    KwType,
    KwEnum,
    KwUnion,
    KwFunc,
    KwPure,
    KwNaked,
    KwUnsafe,
    KwRepr,
    KwImpl,
    KwConstrain,
    KwConstraint,
    KwReferences,
    KwTrait,
    KwUse,
    KwAs,
    KwConst,
    KwMod,
    KwIf,
    KwElse,
    KwMatch,
    KwFor,
    KwIn,
    KwWhile,
    KwTrue,
    KwFalse,
    KwLoop,
    KwWhere,
    KwPub,
    KwReturn,
    KwBreak,
    KwContinue,

    KwLet,
    KwVar,

    // Keyword primitive types.
    KwBool,
    KwU8,
    KwI8,
    KwU16,
    KwI16,
    KwU32,
    KwI32,
    KwF32,
    KwU64,
    KwI64,
    KwF64,
    KwChar,

    IntegerLiteral,
    FloatLiteral,
    StringLiteral,
    FormatStringLiteral,
    CharLiteral,

    /// A string literal that reached the end of the source before its closing `"`.
    UnterminatedStringLiteral,
    /// A format string literal that reached the end of the source before its closing `` ` ``.
    UnterminatedFormatStringLiteral,
    /// A character literal that reached the end of the source before its closing `'`.
    UnterminatedCharLiteral,

    /// Whitespace counts as a token.
    Whitespace,

    /// Unknown character in lexer fragment.
    Unknown,

    /// End of input. Never produced by the [Lexer](crate::lexer::Lexer) -- used internally by the parser.
    EOF,

    /// End of input when parsing a single expression. Never produced by the [Lexer](crate::lexer::Lexer) -- used
    /// internally by the parser.
    EOFExpr,

    /// End of input when parsing a single type signature. Never produced by the [Lexer](crate::lexer::Lexer) --
    /// used internally by the parser.
    EOFTy,

    /// A token that could not be lexed. Never produced by the [Lexer](crate::lexer::Lexer) -- the parser converts
    /// [TokenTy::Unknown] tokens into this variant, which is always skipped during parsing.
    Error,
}

impl TokenTy {
    /// Is this token whitespace or a comment of some kind (including doc comments and unterminated comments)?
    pub const fn is_trivia(self) -> bool {
        use TokenTy::*;

        matches!(
            self,
            Whitespace
                | LineComment
                | BlockComment
                | OuterDocComment
                | OuterBlockDocComment
                | InnerDocComment
                | InnerBlockDocComment
                | UnterminatedBlockComment
        )
    }

    /// Is this token a documentation comment that documents the item following it (`///` or `/** */`)?
    pub const fn is_outer_doc_comment(self) -> bool {
        matches!(self, TokenTy::OuterDocComment | TokenTy::OuterBlockDocComment)
    }

    /// Is this token a documentation comment that documents the enclosing item (`//!` or `/*! */`)?
    pub const fn is_inner_doc_comment(self) -> bool {
        matches!(self, TokenTy::InnerDocComment | TokenTy::InnerBlockDocComment)
    }
}
