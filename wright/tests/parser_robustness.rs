//! Robustness tests for the parser: it should never panic, should always produce a lossless syntax tree, and should
//! only ever produce valid fragments of source code, no matter what input it's given.

#![cfg(all(feature = "reporting", feature = "parser"))]

mod common;

use common::*;
use rayon::prelude::*;
use wright::{
    ast::decl::ItemKind,
    parser::{
        Parsed,
        cst::{Node, NodeRef, SyntaxTree},
        parse_expr, parse_source_file, parse_type,
    },
};

/// A sample program that uses every construct the parser supports.
const KITCHEN_SINK: &str = include_str!("samples/kitchen_sink.wr");

/// Check that the tokens of a syntax tree cover the source exactly once, in order.
fn assert_lossless(tree: &SyntaxTree, text: &str) {
    fn collect_tokens(tree: &SyntaxTree, node: NodeRef, out: &mut Vec<std::ops::Range<usize>>) {
        match tree.get(node) {
            Node::Token(..) => out.push(tree.span(node)),
            Node::Rule(..) => {
                for child in tree.children(node) {
                    collect_tokens(tree, child, out);
                }
            }
        }
    }

    let mut spans = Vec::new();
    collect_tokens(tree, SyntaxTree::ROOT, &mut spans);

    let mut cursor = 0;

    for span in spans {
        assert_eq!(span.start, cursor, "gap or overlap in syntax tree for {text:?}");
        cursor = span.end;
    }

    assert_eq!(cursor, text.len(), "syntax tree does not cover all of {text:?}");
}

/// Check that a parse result is well formed.
fn check<T: std::fmt::Debug>(parsed: &Parsed<T>, text: &str) {
    assert_lossless(&parsed.syntax_tree, text);

    // The debug representation of fragments prints `<invalid>` if they're out of bounds or not on char boundaries.
    let debug = format!("{:?}", parsed.ast);
    assert!(!debug.contains("<invalid>"), "invalid fragment in AST for {text:?}");

    // Every diagnostic's labels should also be valid fragments.
    for diagnostic in &parsed.diagnostics {
        for label in &diagnostic.0.labels {
            assert!(
                text.get(label.range.clone()).is_some(),
                "invalid diagnostic label range {:?} for {text:?}",
                label.range
            );
        }
    }

    // Diagnostics should render without errors.
    render_parsed(parsed);
}

/// Parse some text with every entry point and check all of the results.
fn check_all_entry_points(text: &str) {
    check(&parse_source_file(source(text)), text);
    check(&parse_expr(source(text)), text);
    check(&parse_type(source(text)), text);
}

/// A tiny deterministic pseudo-random number generator (xorshift), so the fuzz tests are reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

#[test]
fn kitchen_sink_parses_cleanly() {
    let file = parse_ok(KITCHEN_SINK);

    assert_eq!(file.docs.len(), 2);

    let kinds: Vec<&str> = file.items.iter().map(|item| item.kind.describe()).collect();
    for expected in [
        "import",
        "constant",
        "type alias",
        "record",
        "enum",
        "union",
        "impl block",
        "module",
        "function",
    ] {
        assert!(kinds.contains(&expected), "kitchen sink is missing a {expected}");
    }

    assert!(
        file.items
            .iter()
            .any(|item| matches!(&item.kind, ItemKind::Module(m) if m.items.is_some()))
    );
    assert!(
        file.items
            .iter()
            .any(|item| matches!(&item.kind, ItemKind::Module(m) if m.items.is_none()))
    );

    check(&parse_source_file(source(KITCHEN_SINK)), KITCHEN_SINK);
}

#[test]
fn every_prefix_of_kitchen_sink() {
    let boundaries: Vec<usize> = KITCHEN_SINK
        .char_indices()
        .map(|(i, _)| i)
        .chain([KITCHEN_SINK.len()])
        .collect();

    boundaries.par_iter().for_each(|end| {
        let text = &KITCHEN_SINK[..*end];
        check(&parse_source_file(source(text)), text);
    });
}

#[test]
fn every_suffix_of_kitchen_sink() {
    let boundaries: Vec<usize> = KITCHEN_SINK.char_indices().map(|(i, _)| i).collect();

    boundaries.par_iter().for_each(|start| {
        let text = &KITCHEN_SINK[*start..];
        check(&parse_source_file(source(text)), text);
    });
}

#[test]
fn random_mutations_of_kitchen_sink() {
    // Snippets that are likely to confuse a parser when inserted at random.
    const SNIPPETS: &[&str] = &[
        "{", "}", "(", ")", "[", "]", "<", ">", ">>", ">=", ";", ",", ":", "::", ".", "..", "=",
        "@", "*", "-", "!", "func", "if", "else", "let", "record", "impl", "pub", "\"", "'", "`",
        "/*", "*/", "//", "///", "//!", "\n", "§", "☃", "\\", "0x", "1e", "_", "as", "|",
    ];

    let chars: Vec<(usize, char)> = KITCHEN_SINK.char_indices().collect();

    (0..2_000u64).into_par_iter().for_each(|seed| {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut text = KITCHEN_SINK.to_owned();

        for _ in 0..1 + rng.below(4) {
            let (at, _) = chars[rng.below(chars.len())];
            let at = at.min(text.len());

            // Find a char boundary at or before `at` in the (possibly already mutated) text.
            let at = (0..=at).rev().find(|i| text.is_char_boundary(*i)).unwrap();

            match rng.below(3) {
                // Insert a snippet.
                0 => text.insert_str(at, SNIPPETS[rng.below(SNIPPETS.len())]),

                // Delete a run of characters.
                1 => {
                    let len = 1 + rng.below(8);
                    let end = text[at..]
                        .char_indices()
                        .nth(len)
                        .map_or(text.len(), |(i, _)| at + i);
                    text.replace_range(at..end, "");
                }

                // Swap a character for a snippet.
                _ => {
                    let end = text[at..].chars().next().map_or(at, |c| at + c.len_utf8());
                    text.replace_range(at..end, SNIPPETS[rng.below(SNIPPETS.len())]);
                }
            }
        }

        check(&parse_source_file(source(&text)), &text);
    });
}

#[test]
fn random_token_soup() {
    const VOCABULARY: &[&str] = &[
        "func", "f", "(", ")", "{", "}", "[", "]", "<", ">", ">>", ">>=", ">=", "=", "==", ";",
        ",", ":", "::", ".", "..", "..=", "+", "-", "*", "/", "%", "@", "!", "~", "&", "&&", "|",
        "||", "^", "as", "if", "else", "while", "loop", "for", "in", "let", "var", "_", "return",
        "break", "continue", "record", "enum", "union", "impl", "mod", "use", "type", "const",
        "pub", "pure", "u8", "bool", "1", "2.5", "\"s\"", "'c'", "`f`", "true", "x", "Vec",
        "/* c */", "// c\n", "/// d\n", "//! d\n", " ", "\n", "§",
    ];

    (0..3_000u64).into_par_iter().for_each(|seed| {
        let mut rng = Rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
        let len = rng.below(40);
        let text: String = (0..len)
            .map(|_| VOCABULARY[rng.below(VOCABULARY.len())])
            .collect::<Vec<_>>()
            .join(" ");

        check_all_entry_points(&text);
    });
}

#[test]
fn pathological_inputs() {
    let deep_parens = format!("const A = {}1{};", "(".repeat(500), ")".repeat(500));
    let deep_blocks = format!("func f() {}{}", "{".repeat(500), "}".repeat(501));
    let deep_generics = format!("type T = {}u8{};", "A<".repeat(200), ">".repeat(200));
    let unclosed = "(".repeat(500);
    let long_chain = format!("const A = {}1;", "1 + ".repeat(2_000));

    for text in [
        deep_parens.as_str(),
        deep_blocks.as_str(),
        deep_generics.as_str(),
        unclosed.as_str(),
        long_chain.as_str(),
        "",
        " ",
        "\u{feff}",
        "\0",
        "/*",
        "\"",
        "'",
        "`",
        ">>>>>>>>",
        "func f<>>>(",
        "type T<A>>= u8;",
    ] {
        check_all_entry_points(text);
    }

    // Inputs nested past the limit produce an error rather than overflowing the stack.
    for text in [&deep_parens, &deep_blocks, &deep_generics, &long_chain] {
        assert!(errors(text).contains(&"source code is nested too deeply".to_owned()), "{text}");
    }
}

#[test]
fn nesting_below_the_limit_is_fine() {
    let depth = 100;

    let deep_parens = format!("const A = {}1{};", "(".repeat(depth), ")".repeat(depth));
    let deep_blocks = format!("func f() {}{}", "{".repeat(depth), "}".repeat(depth));
    let deep_generics = format!("type T = {}u8{};", "A<".repeat(depth), ">".repeat(depth));
    let long_chain = format!("const A = {}1;", "1 + ".repeat(depth));
    let else_ifs = format!("func f() {{ if a {{}} {} }}", "else if a {} ".repeat(depth));

    for text in [
        deep_parens,
        deep_blocks,
        deep_generics,
        long_chain,
        else_ifs,
    ] {
        parse_ok(&text);
    }
}

#[test]
fn deeply_nested_postfix_chains() {
    // Postfix chains nest in the syntax tree (`f()()` is `(f())()`), so they count towards the limit too.
    for text in [
        format!("const A = f{};", "()".repeat(1_000)),
        format!("const A = a{};", "[0]".repeat(1_000)),
        format!("const A = a{};", ".b".repeat(1_000)),
    ] {
        assert!(errors(&text).contains(&"source code is nested too deeply".to_owned()));
        check_all_entry_points(&text);
    }
}
