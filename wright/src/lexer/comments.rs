//! Implementation of comment token lexing.
//!
//! Comments are produced as tokens (rather than being discarded) so that the syntax tree produced by the parser is
//! lossless. The parser skips over them.

use super::{Lexer, token::TokenTy};

/// The pattern that begins any single line comments (including doc comments).
pub const SINGLE_LINE_COMMENT_PREFIX: &str = "//";

/// The pattern that starts any multi-line comments (including doc comments).
pub const MULTI_LINE_COMMENT_START: &str = "/*";

/// The pattern that ends any multi-line comments (including doc comments).
pub const MULTI_LINE_COMMENT_END: &str = "*/";

/// Attempt to match a single line comment from the start of the [Lexer::remaining] fragment.
///
/// Returns [None] if there is no single line comment at the start of the remaining source. Otherwise returns the
/// number of bytes in the comment (not including the line ending) and the kind of comment:
/// - `/// ...` is a [TokenTy::OuterDocComment] (documents the following item).
/// - `//! ...` is a [TokenTy::InnerDocComment] (documents the enclosing item).
/// - Anything else (including `//// ...`) is a plain [TokenTy::LineComment].
///
/// Generally I'm trying to follow the [rust comment spec] here.
///
/// [rust comment spec]: https://doc.rust-lang.org/reference/comments.html
pub fn try_match_single_line_comment(lexer: &Lexer) -> Option<(usize, TokenTy)> {
    let rest = lexer
        .remaining
        .as_str()
        .strip_prefix(SINGLE_LINE_COMMENT_PREFIX)?;

    let variant = if rest.starts_with('/') && !rest.starts_with("//") {
        TokenTy::OuterDocComment
    } else if rest.starts_with('!') {
        TokenTy::InnerDocComment
    } else {
        TokenTy::LineComment
    };

    // Consume until a newline, carriage return, or the end of the source fragment.
    let body_len = rest.find(['\r', '\n']).unwrap_or(rest.len());

    Some((SINGLE_LINE_COMMENT_PREFIX.len() + body_len, variant))
}

/// Attempt to match a block comment from the start of the [Lexer::remaining] fragment.
///
/// Returns [None] if there is no block comment at the start of the remaining source. Otherwise returns the number of
/// bytes in the comment and its kind:
/// - `/** ... */` is a [TokenTy::OuterBlockDocComment].
/// - `/*! ... */` is a [TokenTy::InnerBlockDocComment].
/// - `/**/`, `/***/`, `/*** ... */`, and anything else are plain [TokenTy::BlockComment]s.
/// - A comment that is not closed before the end of the source is a [TokenTy::UnterminatedBlockComment].
///
/// Block comments nest, so `/* /* */ */` is a single comment.
pub fn try_match_block_comment(lexer: &Lexer) -> Option<(usize, TokenTy)> {
    let source = lexer.remaining.as_str();

    if !source.starts_with(MULTI_LINE_COMMENT_START) {
        return None;
    }

    // Handle corner cases here so we don't have to below.
    // These are both considered empty non-documenting comments.
    if source.starts_with("/***/") {
        return Some((5, TokenTy::BlockComment));
    }

    if source.starts_with("/**/") {
        return Some((4, TokenTy::BlockComment));
    }

    let after_start = &source[MULTI_LINE_COMMENT_START.len()..];
    let is_outer_doc = after_start.starts_with('*') && !after_start.starts_with("**");
    let is_inner_doc = after_start.starts_with('!');

    // Walk the bytes tracking nesting depth. All the delimiters are ASCII so byte-wise scanning is safe for UTF-8.
    let bytes = source.as_bytes();
    let mut depth: usize = 1;
    let mut index: usize = MULTI_LINE_COMMENT_START.len();

    while index < bytes.len() {
        match (bytes[index], bytes.get(index + 1)) {
            (b'/', Some(b'*')) => {
                depth += 1;
                index += 2;
            }

            (b'*', Some(b'/')) => {
                depth -= 1;
                index += 2;

                if depth == 0 {
                    let variant = if is_outer_doc {
                        TokenTy::OuterBlockDocComment
                    } else if is_inner_doc {
                        TokenTy::InnerBlockDocComment
                    } else {
                        TokenTy::BlockComment
                    };

                    return Some((index, variant));
                }
            }

            _ => index += 1,
        }
    }

    // We ran out of source before closing the comment.
    Some((source.len(), TokenTy::UnterminatedBlockComment))
}

#[cfg(test)]
mod tests {
    use super::Lexer;
    use crate::lexer::token::TokenTy;

    fn single(source: &'static str) -> (TokenTy, String) {
        let mut lexer = Lexer::new_test(source);
        let token = lexer.next_token().unwrap();
        (token.variant, token.fragment.as_str().to_owned())
    }

    #[test]
    fn single_line_comment() {
        let mut lexer = Lexer::new_test("// test comment \nx");
        let token = lexer.next_token().unwrap();
        assert_eq!(token.variant, TokenTy::LineComment);
        assert_eq!(token.fragment.as_str(), "// test comment ");
        assert_eq!(lexer.next_token().unwrap().variant, TokenTy::Whitespace);
        assert_eq!(lexer.next_token().unwrap().variant, TokenTy::Identifier);
    }

    #[test]
    fn doc_comment_kinds() {
        assert_eq!(single("/// outer").0, TokenTy::OuterDocComment);
        assert_eq!(single("//! inner").0, TokenTy::InnerDocComment);
        assert_eq!(single("//// not a doc").0, TokenTy::LineComment);
        assert_eq!(single("/** outer */").0, TokenTy::OuterBlockDocComment);
        assert_eq!(single("/*! inner */").0, TokenTy::InnerBlockDocComment);
        assert_eq!(single("/*** not a doc */").0, TokenTy::BlockComment);
        assert_eq!(single("/**/").0, TokenTy::BlockComment);
        assert_eq!(single("/***/").0, TokenTy::BlockComment);
    }

    #[test]
    fn nested_block_comment() {
        let (variant, text) = single("/* a /* b */ c */ rest");
        assert_eq!(variant, TokenTy::BlockComment);
        assert_eq!(text, "/* a /* b */ c */");
    }

    #[test]
    fn unterminated_block_comment() {
        let (variant, text) = single("/* a /* b */ c");
        assert_eq!(variant, TokenTy::UnterminatedBlockComment);
        assert_eq!(text, "/* a /* b */ c");
    }

    #[test]
    fn comment_with_unicode() {
        let (variant, text) = single("/* ☃ — ✓ */x");
        assert_eq!(variant, TokenTy::BlockComment);
        assert_eq!(text, "/* ☃ — ✓ */");
    }
}
