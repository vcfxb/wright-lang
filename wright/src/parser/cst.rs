//! The concrete syntax tree (CST) and the parser that produces it.
//!
//! The parser itself is generated at build time by [lelwel] from the grammar in `src/parser/wright.llw` and
//! included here. This module implements the [ParserCallbacks] trait that the generated code relies on for:
//! - Tokenization (delegated to [crate::lexer], see `lexer.rs` in this module).
//! - Creating [Diagnostic]s for syntax errors.
//! - The semantic predicates (`?N`) and actions (`#N`) referenced by the grammar.
//!
//! The CST is lossless -- every token from the source (including whitespace and comments) is in it. It's mostly
//! useful as an intermediate step to the [AST](crate::ast), but is also exposed via [SyntaxTree] for tooling such as
//! formatters that need every token.
//!
//! [lelwel]: https://crates.io/crates/lelwel

// The generated code doesn't document or derive everything this crate usually requires.
#![allow(
    missing_docs,
    missing_debug_implementations,
    missing_copy_implementations,
    clippy::all,
    unused_qualifications
)]

use crate::lexer::token::TokenTy as Token;
use crate::source_tracking::{SourceRef, fragment::Fragment};
use crate::terminal_interface::reporting::{Diagnostic, Highlight};
use std::fmt;

include!(concat!(env!("OUT_DIR"), "/generated.rs"));

/// Context carried through a parse and used by the semantic predicates and actions.
#[derive(Debug)]
pub struct ParseContext {
    /// The source being parsed. Used to create [Fragment]s for [Diagnostic]s.
    source: SourceRef,

    /// The number of tokens that have been split in two (see [Parser::split_leading_gt]).
    split_count: usize,

    /// A stack tracking whether record literals (`Name { field: value }`) are allowed in the current expression
    /// context. They are not allowed directly in the header of an `if`, `while`, or `for` (since `if x { ... }` would
    /// be ambiguous), but nesting the expression in parentheses, brackets, or a block allows them again.
    record_literals_allowed: Vec<bool>,
}

impl ParseContext {
    /// Create a new [ParseContext] for parsing the given source.
    fn new(source: SourceRef) -> Self {
        ParseContext {
            source,
            split_count: 0,
            record_literals_allowed: Vec::new(),
        }
    }

    /// Are record literals allowed in the current context?
    fn record_literals_allowed(&self) -> bool {
        self.record_literals_allowed.last().copied().unwrap_or(true)
    }
}

/// Describe a token for use in a diagnostic message.
fn describe_token(token: Token, text: &str) -> String {
    match token {
        Token::EOF | Token::EOFExpr | Token::EOFTy => "end of input".to_owned(),
        Token::Identifier => format!("identifier `{text}`"),
        Token::IntegerLiteral => format!("integer literal `{text}`"),
        Token::FloatLiteral => format!("float literal `{text}`"),
        Token::StringLiteral | Token::FormatStringLiteral => "string literal".to_owned(),
        Token::CharLiteral => format!("character literal {text}"),
        _ if text.starts_with(|c: char| c.is_ascii_alphabetic()) => format!("keyword `{text}`"),
        _ => format!("`{text}`"),
    }
}

/// Groups of tokens that commonly appear together in the "expected" lists of syntax errors, which are collapsed
/// into a single description when every token in the group is expected. Order matters -- earlier groups are
/// collapsed first.
const EXPECTED_GROUPS: &[(&str, &[&str])] = &[
    (
        "a statement",
        &[
            "'let'",
            "'var'",
            "'return'",
            "'break'",
            "'continue'",
            "'@'",
            "'!'",
            "<character literal>",
            "<float literal>",
            "<format string literal>",
            "<identifier>",
            "<integer literal>",
            "'false'",
            "'for'",
            "'if'",
            "'loop'",
            "'true'",
            "'while'",
            "'['",
            "'{'",
            "'('",
            "'-'",
            "'*'",
            "<string literal>",
            "'~'",
        ],
    ),
    (
        "an expression",
        &[
            "'@'",
            "'!'",
            "<character literal>",
            "<float literal>",
            "<format string literal>",
            "<identifier>",
            "<integer literal>",
            "'false'",
            "'for'",
            "'if'",
            "'loop'",
            "'true'",
            "'while'",
            "'['",
            "'{'",
            "'('",
            "'-'",
            "'*'",
            "<string literal>",
            "'~'",
        ],
    ),
    (
        "a type",
        &[
            "'@'",
            "<identifier>",
            "'['",
            "'func'",
            "'bool'",
            "'char'",
            "'u8'",
            "'i8'",
            "'u16'",
            "'i16'",
            "'u32'",
            "'i32'",
            "'u64'",
            "'i64'",
            "'f32'",
            "'f64'",
        ],
    ),
    (
        "an item",
        &[
            "'const'", "'enum'", "'func'", "'impl'", "'mod'", "'naked'", "'pub'", "'pure'",
            "'record'", "'type'", "'union'", "'unsafe'", "'use'",
        ],
    ),
    (
        "an operator",
        &[
            "'*'", "'/'", "'%'", "'+'", "'-'", "'<<'", "'>>'", "'&'", "'^'", "'|'", "'=='", "'!='",
            "'<'", "'<='", "'>'", "'>='", "'&&'", "'||'", "'..'", "'..='", "'as'",
        ],
    ),
    (
        "an assignment",
        &[
            "'='", "'+='", "'-='", "'*='", "'/='", "'%='", "'^='", "'&='", "'|='", "'<<='", "'>>='",
        ],
    ),
];

/// Turn the message generated by lelwel for a syntax error (such as `invalid syntax, expected one of: 'a', 'b'`)
/// into a description of what was expected (such as `` `a` or `b` ``). Large groups of related tokens are collapsed
/// into descriptions like "an expression".
fn describe_expected(message: &str) -> String {
    let list = message.strip_prefix("invalid syntax, ").unwrap_or(message);
    let list = list
        .strip_prefix("expected one of: ")
        .or_else(|| list.strip_prefix("expected: "))
        .unwrap_or(list);

    let all_items: Vec<&str> = list.split(", ").collect();
    let mut items: Vec<&str> = all_items.clone();
    let mut descriptions: Vec<String> = Vec::new();

    // Groups overlap (`-` is both an expression start and an operator), so check each group against the original
    // list rather than what's left after collapsing earlier groups. Skip groups that an earlier group entirely
    // covered though (every expression start is also a statement start).
    for (description, group) in EXPECTED_GROUPS {
        if group.iter().all(|item| all_items.contains(item))
            && group.iter().any(|item| items.contains(item))
        {
            items.retain(|item| !group.contains(item));
            descriptions.push((*description).to_owned());
        }
    }

    descriptions.extend(items.into_iter().map(|item| {
        match item {
            "<end of file>" => "end of input".to_owned(),
            // Quoted token symbols like `'('` become `` `(` ``.
            quoted if quoted.len() > 2 && quoted.starts_with('\'') && quoted.ends_with('\'') => {
                format!("`{}`", &quoted[1..quoted.len() - 1])
            }
            // Token classes like `<identifier>` become `identifier`.
            class => class
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_owned(),
        }
    }));

    match descriptions.as_slice() {
        [] => "something else".to_owned(),
        [one] => one.clone(),
        [first, second] => format!("{first} or {second}"),
        [init @ .., last] => format!("{}, or {last}", init.join(", ")),
    }
}

impl<'a> Parser<'a> {
    /// Split the current token if it's a `>>`, `>=`, or `>>=` (in that order of preference), leaving a `>` as the
    /// current token followed by the rest of the original token.
    fn split_leading_gt(&mut self) {
        let rest = match self.current {
            Token::GtGt => Token::Gt,
            Token::GtEq => Token::Eq,
            Token::GtGtEq => Token::GtEq,
            _ => return,
        };

        let span = self.cst.data.spans[self.pos].clone();
        let split = span.start + 1;

        self.tokens[self.pos] = Token::Gt;
        self.tokens.insert(self.pos + 1, rest);
        self.cst.data.spans[self.pos] = span.start..split;
        self.cst.data.spans.insert(self.pos + 1, split..span.end);
        self.current = Token::Gt;
        self.context.split_count += 1;
    }

    /// Run at the end of an entry point rule, before the generated code checks that all tokens were consumed.
    ///
    /// The generated code compares the final position to the number of tokens from *before* parsing, which doesn't
    /// account for tokens inserted by [Parser::split_leading_gt]. To keep that check accurate, consume any remaining
    /// tokens here (the same way the generated code would) and then offset the position by the number of splits.
    fn finish_entry(&mut self, diags: &mut Vec<Diagnostic>) {
        if self.context.split_count == 0 {
            return;
        }

        if self.pos < self.tokens.len() {
            self.close_error_node(diags);
            self.error(diags, err![self, "invalid syntax, expected: <end of file>"]);
            let error_tree = self.open(diags);

            while self.pos < self.tokens.len() {
                let token = self.tokens[self.pos];
                self.cst.data.advance(token, Self::is_skipped(token));
                self.pos += 1;
            }

            self.cst.data.close(error_tree, Rule::Error);
        }

        self.pos -= self.context.split_count;
    }

    /// Is the next non-skipped token after the current one a token that closes a generic list?
    fn next_closes_generics(&self) -> bool {
        matches!(self.peek(1), Token::Gt | Token::GtGt | Token::GtEq | Token::GtGtEq)
    }

    fn push_record_literals_allowed(&mut self, allowed: bool) {
        self.context.record_literals_allowed.push(allowed);
    }

    fn pop_record_literals_allowed(&mut self) {
        self.context.record_literals_allowed.pop();
    }
}

impl<'a> ParserCallbacks<'a> for Parser<'a> {
    type Diagnostic = Diagnostic;
    type Context = ParseContext;

    fn create_tokens(
        context: &mut Self::Context,
        _source: &'a str,
        diags: &mut Vec<Self::Diagnostic>,
    ) -> (Vec<Token>, Vec<Span>) {
        super::lexer::tokenize(&context.source, diags)
    }

    fn create_diagnostic(&self, span: Span, message: String) -> Self::Diagnostic {
        let fragment = Fragment {
            source: self.context.source.clone(),
            range: span.clone(),
        };

        let expected = describe_expected(&message);
        let found = describe_token(self.current, &self.cst.source[span]);

        Diagnostic::error()
            .with_message(format!("syntax error: expected {expected}, found {found}"))
            .with_highlights([Highlight::primary(fragment, format!("unexpected {found}"))])
    }

    fn predicate_param_list_1(&self) -> bool {
        self.peek(1) != Token::RightParen
    }

    fn predicate_record_body_1(&self) -> bool {
        self.peek(1) != Token::RightCurly
    }

    fn predicate_enum_body_1(&self) -> bool {
        self.peek(1) != Token::RightCurly
    }

    fn predicate_generic_params_1(&self) -> bool {
        !self.next_closes_generics()
    }

    fn predicate_named_ty_1(&self) -> bool {
        true
    }

    fn predicate_generic_args_1(&self) -> bool {
        !self.next_closes_generics()
    }

    fn predicate_func_ty_1(&self) -> bool {
        self.peek(1) != Token::RightParen
    }

    fn predicate_path_expr_1(&self) -> bool {
        self.context.record_literals_allowed()
    }

    fn predicate_record_lit_fields_1(&self) -> bool {
        self.peek(1) != Token::RightCurly
    }

    fn predicate_arg_list_1(&self) -> bool {
        self.peek(1) != Token::RightParen
    }

    fn predicate_array_expr_1(&self) -> bool {
        self.peek(1) != Token::RightBracket
    }

    fn action_generic_close_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.split_leading_gt();
    }

    // Delimited contexts allow record literals again.

    fn action_block_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(true);
    }

    fn action_block_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_record_lit_fields_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(true);
    }

    fn action_record_lit_fields_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_arg_list_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(true);
    }

    fn action_arg_list_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_index_inner_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(true);
    }

    fn action_index_inner_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_paren_expr_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(true);
    }

    fn action_paren_expr_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_array_expr_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(true);
    }

    fn action_array_expr_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    // Control flow headers disallow record literals.

    fn action_if_expr_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(false);
    }

    fn action_if_expr_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_while_expr_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(false);
    }

    fn action_while_expr_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }

    fn action_for_expr_1(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.push_record_literals_allowed(false);
    }

    fn action_for_expr_2(&mut self, _diags: &mut Vec<Self::Diagnostic>) {
        self.pop_record_literals_allowed();
    }
}

/// Which grammar rule to start parsing from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntryPoint {
    /// A whole source file (the grammar's start rule).
    SourceFile,
    /// A single expression.
    Expr,
    /// A single type signature.
    Ty,
}

/// Run the generated parser over a source, starting from the given [EntryPoint].
pub(crate) fn parse(
    source: &SourceRef,
    entry: EntryPoint,
    diags: &mut Vec<Diagnostic>,
) -> SyntaxTree {
    let text: &str = source.source().as_str();
    let parser = Parser::new_with_context(text, diags, ParseContext::new(source.clone()));

    let cst: Cst<'_> = match entry {
        EntryPoint::SourceFile => parser.parse_rule(
            |p, d| {
                p.rule_source_file(d);
                p.finish_entry(d);
            },
            diags,
            Rule::SourceFile,
        ),

        // These mirror the generated `parse_expr` and `parse_ty` functions for `part` rules, with the extra call to
        // `finish_entry`.
        EntryPoint::Expr => {
            let mut parser = parser;
            parser.end_of_input = Token::EOFExpr;

            parser.parse_rule(
                |p, d| {
                    p.rule_expr(d);
                    p.finish_entry(d);
                },
                diags,
                Rule::Part,
            )
        }

        EntryPoint::Ty => {
            let mut parser = parser;
            parser.end_of_input = Token::EOFTy;

            parser.parse_rule(
                |p, d| {
                    p.rule_ty(d);
                    p.finish_entry(d);
                },
                diags,
                Rule::Part,
            )
        }
    };

    SyntaxTree {
        source: source.clone(),
        data: cst.into_data(),
    }
}

/// A lossless concrete syntax tree for a [Source](crate::source_tracking::source::Source), as produced by the
/// generated parser.
///
/// Nodes are referenced using [NodeRef]s, and are either [Node::Rule]s (with children) or [Node::Token]s (leaves).
/// [SyntaxTree::ROOT] is always a [Node::Rule].
#[derive(Debug)]
pub struct SyntaxTree {
    source: SourceRef,
    data: CstData,
}

impl SyntaxTree {
    /// The root node of every [SyntaxTree].
    pub const ROOT: NodeRef = NodeRef::ROOT;

    /// The source this tree was parsed from.
    pub fn source(&self) -> &SourceRef {
        &self.source
    }

    /// Get the [Node] referenced by the given [NodeRef].
    pub fn get(&self, node: NodeRef) -> Node {
        self.data.get(node)
    }

    /// Get the [Rule] of a node if it's a rule node.
    pub fn rule(&self, node: NodeRef) -> Option<Rule> {
        match self.data.get(node) {
            Node::Rule(rule, _) => Some(rule),
            Node::Token(..) => None,
        }
    }

    /// Get the [Token] type of a node if it's a token node.
    pub fn token(&self, node: NodeRef) -> Option<Token> {
        match self.data.get(node) {
            Node::Token(token, _) => Some(token),
            Node::Rule(..) => None,
        }
    }

    /// Get an iterator over the direct children of a node. Token nodes have no children.
    pub fn children(&self, node: NodeRef) -> CstChildren<'_> {
        self.data.children(node)
    }

    /// Get the byte range in the source covered by a node.
    ///
    /// For rule nodes, this is from the start of their first token to the end of their last. Rule nodes without any
    /// tokens (possible when the parser recovers from errors) have an empty range where they would be.
    pub fn span(&self, node: NodeRef) -> std::ops::Range<usize> {
        self.data.span(node)
    }

    /// Get a [Fragment] of the source covered by a node (see [SyntaxTree::span]).
    pub fn fragment(&self, node: NodeRef) -> Fragment {
        Fragment {
            source: self.source.clone(),
            range: self.span(node),
        }
    }

    /// Get the source text covered by a node (see [SyntaxTree::span]).
    pub fn text(&self, node: NodeRef) -> &str {
        &self.source.source().as_str()[self.span(node)]
    }
}

impl fmt::Display for SyntaxTree {
    /// Print the tree with one node per line, indented by depth. Each line has the rule or token kind and the byte
    /// range it covers, and tokens also include their source text.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Use an explicit stack rather than recursion, since syntax trees can be very deep.
        let mut stack: Vec<(NodeRef, usize)> = vec![(Self::ROOT, 0)];

        while let Some((node, depth)) = stack.pop() {
            let indent = "    ".repeat(depth);
            let span = self.span(node);

            match self.get(node) {
                Node::Rule(rule, _) => {
                    writeln!(f, "{indent}{rule:?} [{span:?}]")?;
                    let children: Vec<NodeRef> = self.children(node).collect();
                    stack.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
                }

                Node::Token(token, _) => {
                    writeln!(f, "{indent}{token:?} {:?} [{span:?}]", self.text(node))?;
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::describe_expected;

    #[test]
    fn expected_single_token() {
        assert_eq!(describe_expected("invalid syntax, expected: ';'"), "`;`");
        assert_eq!(describe_expected("invalid syntax, expected: <identifier>"), "identifier");
        assert_eq!(describe_expected("invalid syntax, expected: <end of file>"), "end of input");
    }

    #[test]
    fn expected_lists() {
        assert_eq!(describe_expected("invalid syntax, expected one of: ',', '}'"), "`,` or `}`");
        assert_eq!(
            describe_expected("invalid syntax, expected one of: ',', '}', <identifier>"),
            "`,`, `}`, or identifier"
        );
    }

    #[test]
    fn expected_groups_collapse() {
        let expression_starts = "'@', '!', <character literal>, <float literal>, <format string literal>, \
            <identifier>, <integer literal>, 'false', 'for', 'if', 'loop', 'true', 'while', '[', '{', '(', '-', '*', \
            <string literal>, '~'";

        assert_eq!(
            describe_expected(&format!("invalid syntax, expected one of: {expression_starts}")),
            "an expression"
        );

        assert_eq!(
            describe_expected(&format!(
                "invalid syntax, expected one of: {expression_starts}, ';'"
            )),
            "an expression or `;`"
        );

        // Statements include all the expression starts, so only "a statement" should be listed.
        assert_eq!(
            describe_expected(&format!(
                "invalid syntax, expected one of: 'let', 'var', 'return', 'break', 'continue', {expression_starts}"
            )),
            "a statement"
        );
    }
}
