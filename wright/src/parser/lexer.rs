//! The bridge between wright's [Lexer] and the generated parser.
//!
//! The generated parser wants all the tokens of the source up front as parallel vectors of token types and byte
//! spans. This module runs the [Lexer] over a source to produce those, and reports lexical errors (unknown
//! characters, unterminated literals and comments) as [Diagnostic]s along the way.
//!
//! Erroneous tokens are normalized so the parser can still make sense of them:
//! - Unterminated literals become regular literals (so `"abc` still parses as a string literal).
//! - Unterminated block comments become regular block comments (which the parser skips).
//! - Unknown characters become [TokenTy::Error] tokens (which the parser always skips).
//!
//! This is also where the nesting depth of the source is limited (see [MAX_NESTING_DEPTH]). The generated parser is
//! recursive, so extremely deeply nested source code could otherwise overflow the stack. Once the estimated nesting
//! depth exceeds the limit, an error is reported and every token after that point becomes a [TokenTy::Error].
//!
//! (This file has to be named `lexer.rs` to sit next to the grammar -- lelwel generates a template lexer otherwise.)

use super::MAX_NESTING_DEPTH;
use crate::lexer::{Lexer, token::TokenTy};
use crate::source_tracking::{SourceRef, fragment::Fragment};
use crate::terminal_interface::reporting::{Diagnostic, Highlight};
use std::ops::Range;

/// Lex an entire source into token types and their byte ranges in the source, pushing diagnostics for any lexical
/// errors.
pub(crate) fn tokenize(
    source: &SourceRef,
    diags: &mut Vec<Diagnostic>,
) -> (Vec<TokenTy>, Vec<Range<usize>>) {
    // Rough guess at the number of tokens to save on re-allocations.
    let capacity = source.source().len() / 3;
    let mut tokens: Vec<TokenTy> = Vec::with_capacity(capacity);
    let mut spans: Vec<Range<usize>> = Vec::with_capacity(capacity);

    // Track a run of consecutive unknown characters so they can be reported in a single diagnostic.
    let mut unknown_run: Option<Range<usize>> = None;

    let mut nesting = NestingEstimate::default();
    let mut too_deep = false;

    for token in Lexer::new(source.clone()) {
        let span = token.fragment.range.clone();

        // Once the source is nested too deeply, skip everything else.
        if too_deep {
            tokens.push(if token.variant.is_trivia() {
                token.variant
            } else {
                TokenTy::Error
            });
            spans.push(span);
            continue;
        }

        if nesting.push(token.variant) > MAX_NESTING_DEPTH {
            too_deep = true;

            diags.push(
                Diagnostic::error()
                    .with_message("source code is nested too deeply")
                    .with_highlights([Highlight::primary(token.fragment.clone(), "parsing stopped here")])
                    .with_notes([
                        format!(
                            "the wright parser supports up to {MAX_NESTING_DEPTH} levels of nesting, which includes                              delimiters, `else if` chains, and chains of operators in a single expression"
                        ),
                        "try splitting this code up using more variables or functions".to_owned(),
                    ]),
            );

            tokens.push(TokenTy::Error);
            spans.push(span);
            continue;
        }

        if token.variant != TokenTy::Unknown
            && let Some(run) = unknown_run.take()
        {
            diags.push(unknown_characters(source, run));
        }

        let variant = match token.variant {
            TokenTy::Unknown => {
                unknown_run = Some(match unknown_run.take() {
                    Some(run) => run.start..span.end,
                    None => span.clone(),
                });

                TokenTy::Error
            }

            TokenTy::UnterminatedBlockComment => {
                diags.push(
                    Diagnostic::error()
                        .with_message("unterminated block comment")
                        .with_highlights([Highlight::primary(
                            starting_at(&token.fragment, 2),
                            "comment starts here and is never closed",
                        )])
                        .with_notes(["block comments nest -- every `/*` needs a matching `*/`"]),
                );

                TokenTy::BlockComment
            }

            TokenTy::UnterminatedStringLiteral => {
                diags.push(unterminated_literal(&token.fragment, "string", '"'));
                TokenTy::StringLiteral
            }

            TokenTy::UnterminatedFormatStringLiteral => {
                diags.push(unterminated_literal(&token.fragment, "format string", '`'));
                TokenTy::FormatStringLiteral
            }

            TokenTy::UnterminatedCharLiteral => {
                diags.push(unterminated_literal(&token.fragment, "character", '\''));
                TokenTy::CharLiteral
            }

            other => other,
        };

        tokens.push(variant);
        spans.push(span);
    }

    if let Some(run) = unknown_run {
        diags.push(unknown_characters(source, run));
    }

    (tokens, spans)
}

/// A conservative, token-level estimate of how deeply nested the parser's recursion (and the resulting syntax trees)
/// will be. This over-estimates rather than under-estimates, since it's used to keep the parser from overflowing the
/// stack.
///
/// The estimate is the number of open delimiters (`(`, `[`, `{`), plus a "chain" count for each open delimiter. The
/// chain count is the number of operators (and other tokens that nest, such as `.`, `else`, `->`, and the closing
/// delimiters of calls and index expressions) since the last `;` or `,` inside that delimiter.
#[derive(Debug, Default)]
struct NestingEstimate {
    /// The chain counts for each open delimiter. The first entry is for the top level (no delimiter).
    chains: Vec<usize>,
    /// The current total estimate.
    total: usize,
}

impl NestingEstimate {
    /// Update the estimate with the next token and return the new estimate.
    fn push(&mut self, token: TokenTy) -> usize {
        use TokenTy::*;

        if self.chains.is_empty() {
            self.chains.push(0);
        }

        match token {
            LeftParen | LeftBracket | LeftCurly => {
                self.chains.push(0);
                self.total += 1;
            }

            RightParen | RightBracket | RightCurly => {
                // Never pop the top level, even if the delimiters are unbalanced.
                if self.chains.len() > 1 {
                    let chain = self.chains.pop().unwrap_or(0);
                    self.total -= chain + 1;
                }

                // Calls and index expressions nest in the syntax tree like postfix operators.
                if token != RightCurly {
                    self.bump();
                }
            }

            Semi | Comma => {
                let chain = self.chains.last_mut().map(std::mem::take).unwrap_or(0);
                self.total -= chain;
            }

            Plus | PlusEq | Star | StarEq | Div | DivEq | Xor | XorEq | Mod | ModEq | Bang
            | BangEq | Minus | MinusEq | SingleArrow | Eq | EqEq | DoubleArrow | Lt | LtEq
            | LtLt | LtLtEq | Gt | GtEq | GtGt | GtGtEq | And | AndEq | AndAnd | Or | OrEq
            | OrOr | Dot | DotDot | DotDotEq | At | Tilde | KwAs | KwElse => self.bump(),

            _ => {}
        }

        self.total
    }

    /// Add one to the chain count of the innermost delimiter.
    fn bump(&mut self) {
        if let Some(chain) = self.chains.last_mut() {
            *chain += 1;
            self.total += 1;
        }
    }
}

/// Get the first `bytes` bytes of a fragment (or the whole thing if it's shorter).
fn starting_at(fragment: &Fragment, bytes: usize) -> Fragment {
    let mut start = fragment.clone();
    let mut len = bytes.min(start.len());

    while !start.as_str().is_char_boundary(len) {
        len += 1;
    }

    start.retain(len);
    start
}

/// Create a diagnostic for an unterminated quoted literal.
fn unterminated_literal(fragment: &Fragment, kind: &str, quote: char) -> Diagnostic {
    Diagnostic::error()
        .with_message(format!("unterminated {kind} literal"))
        .with_highlights([Highlight::primary(
            starting_at(fragment, 1),
            format!("{kind} literal starts here and is missing a closing {quote}"),
        )])
}

/// Create a diagnostic for a run of characters that are not recognized by the lexer.
fn unknown_characters(source: &SourceRef, range: Range<usize>) -> Diagnostic {
    let fragment = Fragment {
        source: source.clone(),
        range,
    };

    let text = fragment.as_str();
    let plural = text.chars().nth(1).is_some();

    let message = if plural {
        format!("unexpected characters {text:?} in source")
    } else {
        format!("unexpected character {text:?} in source")
    };

    Diagnostic::error()
        .with_message(message)
        .with_highlights([Highlight::primary(
            fragment,
            "not valid in wright source code",
        )])
}

#[cfg(test)]
mod tests {
    use super::tokenize;
    use crate::lexer::token::TokenTy;
    use crate::source_tracking::{filename::FileName, source::Source};
    use std::sync::Arc;

    fn run(text: &'static str) -> (Vec<TokenTy>, usize) {
        let source = Arc::new(Source::new_from_static_str(FileName::None, text));
        let mut diags = Vec::new();
        let (tokens, spans) = tokenize(&source, &mut diags);
        assert_eq!(tokens.len(), spans.len());

        // Spans must cover the source exactly, in order.
        let mut cursor = 0;
        for span in spans {
            assert_eq!(span.start, cursor);
            cursor = span.end;
        }
        assert_eq!(cursor, text.len());

        (tokens, diags.len())
    }

    #[test]
    fn clean_source_has_no_diagnostics() {
        let (tokens, diags) = run("func main() { /* hi */ }");
        assert_eq!(diags, 0);
        assert!(tokens.contains(&TokenTy::BlockComment));
    }

    #[test]
    fn unknown_characters_are_coalesced() {
        let (tokens, diags) = run("a §§§ b ¶");
        assert_eq!(diags, 2);
        assert_eq!(tokens.iter().filter(|t| **t == TokenTy::Error).count(), 4);
    }

    #[test]
    fn nesting_limit() {
        use crate::parser::MAX_NESTING_DEPTH;

        let ok = format!("{}{}", "(".repeat(MAX_NESTING_DEPTH), ")".repeat(MAX_NESTING_DEPTH));
        let (_, diags) = run(Box::leak(ok.into_boxed_str()));
        assert_eq!(diags, 0);

        let too_deep =
            format!("{}x{}", "(".repeat(MAX_NESTING_DEPTH + 1), ")".repeat(MAX_NESTING_DEPTH + 1));
        let (tokens, diags) = run(Box::leak(too_deep.into_boxed_str()));
        assert_eq!(diags, 1);
        // Everything from the first `(` past the limit onwards is skipped.
        assert_eq!(tokens.iter().filter(|t| **t == TokenTy::Error).count(), MAX_NESTING_DEPTH + 3);

        // Separate statements don't add up.
        let statements = "a + b;".repeat(MAX_NESTING_DEPTH * 2);
        let (_, diags) = run(Box::leak(statements.into_boxed_str()));
        assert_eq!(diags, 0);

        // But long chains of operators do.
        let chain = format!("{}1", "1 + ".repeat(MAX_NESTING_DEPTH + 1));
        let (_, diags) = run(Box::leak(chain.into_boxed_str()));
        assert_eq!(diags, 1);
    }

    #[test]
    fn unterminated_tokens_are_normalized() {
        let (tokens, diags) = run("\"abc");
        assert_eq!((tokens, diags), (vec![TokenTy::StringLiteral], 1));

        let (tokens, diags) = run("/* abc");
        assert_eq!((tokens, diags), (vec![TokenTy::BlockComment], 1));

        let (tokens, diags) = run("'a");
        assert_eq!((tokens, diags), (vec![TokenTy::CharLiteral], 1));

        let (tokens, diags) = run("`a");
        assert_eq!((tokens, diags), (vec![TokenTy::FormatStringLiteral], 1));
    }
}
