//! Integration tests for parsing source code into ASTs.

#![cfg(all(feature = "reporting", feature = "parser"))]

mod common;

use common::*;
use indoc::indoc;
use num::BigUint;
use wright::{
    ast::{
        AstNode,
        decl::{ItemKind, Visibility, function::FunctionModifierKind},
        expr::{ArrayLiteral, BinaryOperation, ExprKind, UnaryOperation},
        literal::Literal,
        ty::{AtomicTyVariant, Type},
    },
    parser::{parse_expr, parse_type},
};

// ---------------------------------------------------------------------------------------------------------------------
// Items
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn empty_file() {
    let file = parse_ok("");
    assert!(file.items.is_empty());

    let file = parse_ok("  // just a comment\n /* and another */ \n");
    assert!(file.items.is_empty());
}

#[test]
fn hello_world_example() {
    let file = parse_ok(include_str!("../../examples/hello-world.wr"));
    assert_eq!(file.items.len(), 2);
    assert!(matches!(file.items[0].kind, ItemKind::Import(_)));
    assert!(matches!(file.items[1].kind, ItemKind::Function(_)));
}

#[test]
fn imports() {
    let file = parse_ok("use wright::terminal_interface; use a :: b as /* old */ c; pub use x;");

    let ItemKind::Import(first) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(first.imported_item.head.as_str(), "wright");
    assert_eq!(first.imported_item.tail[0].as_str(), "terminal_interface");
    assert!(first.imported_as.is_none());
    assert_eq!(first.matching_source.as_str(), "use wright::terminal_interface;");

    let ItemKind::Import(second) = &file.items[1].kind else {
        panic!()
    };
    assert_eq!(second.imported_item.full_path.as_str(), "a :: b");
    assert_eq!(second.imported_as.as_ref().unwrap().as_str(), "c");

    assert!(file.items[2].is_public());
    assert!(!file.items[0].is_public());
}

#[test]
fn constants() {
    let file = parse_ok("const A: u8 = 1; pub const B = A + 1;");

    let ItemKind::Const(a) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(a.name.as_str(), "A");
    assert_eq!(sty(a.ty.as_ref().unwrap()), "u8");
    assert_eq!(sexpr(&a.value), "1");

    let ItemKind::Const(b) = &file.items[1].kind else {
        panic!()
    };
    assert!(b.ty.is_none());
    assert_eq!(sexpr(&b.value), "(+ A 1)");
}

#[test]
fn type_aliases() {
    let file = parse_ok(
        "type Bytes = [u8]; pub type Opaque; type Pair<T> = Tuple<T, T>; type Map<K, V,>= Tree<K, V>;",
    );

    let ItemKind::TypeAlias(bytes) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(bytes.new_type_name.as_str(), "Bytes");
    assert_eq!(sty(bytes.target_type.as_ref().unwrap()), "[u8]");

    let ItemKind::TypeAlias(opaque) = &file.items[1].kind else {
        panic!()
    };
    assert!(opaque.target_type.is_none());

    let ItemKind::TypeAlias(pair) = &file.items[2].kind else {
        panic!()
    };
    assert_eq!(pair.generics[0].as_str(), "T");
    assert_eq!(sty(pair.target_type.as_ref().unwrap()), "Tuple<T, T>");

    // `>=` after generic parameters gets split into `>` and `=`.
    let ItemKind::TypeAlias(map) = &file.items[3].kind else {
        panic!()
    };
    assert_eq!(map.generics.len(), 2);
    assert_eq!(sty(map.target_type.as_ref().unwrap()), "Tree<K, V>");
}

#[test]
fn functions() {
    let file = parse_ok(indoc! {"
        func empty() {}
        pub pure unsafe func add<T>(a: T, b: T,) -> T { a + b }
        func declared_only(x: @u8);
        naked func n() -> func(u8) -> bool { f }
    "});

    let ItemKind::Function(empty) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(empty.name.as_str(), "empty");
    assert!(empty.params.is_empty() && empty.return_ty.is_none() && empty.modifiers.is_empty());
    assert_eq!(sblock(empty.body.as_ref().unwrap()), "{}");

    let ItemKind::Function(add) = &file.items[1].kind else {
        panic!()
    };
    assert!(file.items[1].is_public());
    assert!(add.has_modifier(FunctionModifierKind::Pure));
    assert!(add.has_modifier(FunctionModifierKind::Unsafe));
    assert!(!add.has_modifier(FunctionModifierKind::Naked));
    assert_eq!(add.generics.len(), 1);
    assert_eq!(add.params.len(), 2);
    assert_eq!(add.params[1].name.as_str(), "b");
    assert_eq!(add.params[1].matching_source.as_str(), "b: T");
    assert_eq!(sty(add.return_ty.as_ref().unwrap()), "T");
    assert_eq!(sblock(add.body.as_ref().unwrap()), "{(+ a b)}");
    assert_eq!(
        add.matching_source.as_str(),
        "pub pure unsafe func add<T>(a: T, b: T,) -> T { a + b }"
    );

    let ItemKind::Function(declared) = &file.items[2].kind else {
        panic!()
    };
    assert!(declared.body.is_none());
    assert_eq!(sty(&declared.params[0].ty), "@u8");

    let ItemKind::Function(n) = &file.items[3].kind else {
        panic!()
    };
    assert!(n.has_modifier(FunctionModifierKind::Naked));
    assert_eq!(sty(n.return_ty.as_ref().unwrap()), "func(u8) -> bool");
}

#[test]
fn records() {
    let file = parse_ok(
        "record Point { x: i32, pub y: i32, } record Empty {} pub record Wrapper<T> { inner: T }",
    );

    let ItemKind::Record(point) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(point.name.as_str(), "Point");
    assert_eq!(point.fields.len(), 2);
    assert_eq!(point.fields[0].visibility, Visibility::Private);
    assert!(matches!(point.fields[1].visibility, Visibility::Public(_)));
    assert_eq!(sty(&point.fields[1].ty), "i32");

    let ItemKind::Record(empty) = &file.items[1].kind else {
        panic!()
    };
    assert!(empty.fields.is_empty());

    let ItemKind::Record(wrapper) = &file.items[2].kind else {
        panic!()
    };
    assert_eq!(wrapper.generics[0].as_str(), "T");
}

#[test]
fn enums_and_unions() {
    let file = parse_ok("enum Color { Red, Green = 2, Blue, } union Option<T> { some: T | none }");

    let ItemKind::Enum(color) = &file.items[0].kind else {
        panic!()
    };
    let names: Vec<_> = color.variants.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(names, ["Red", "Green", "Blue"]);
    assert!(color.variants[0].discriminant.is_none());
    assert_eq!(sexpr(color.variants[1].discriminant.as_ref().unwrap()), "2");

    let ItemKind::Union(option) = &file.items[1].kind else {
        panic!()
    };
    assert_eq!(option.generics.len(), 1);
    assert_eq!(option.variants.len(), 2);
    assert_eq!(sty(option.variants[0].ty.as_ref().unwrap()), "T");
    assert!(option.variants[1].ty.is_none());
}

#[test]
fn impls_and_modules() {
    let file = parse_ok(indoc! {"
        impl<T> Wrapper<T> {
            const SIZE: u64 = 8;
            pub func get(self: @Wrapper<T>) -> @T { @self.inner }
        }

        mod outline;

        /// An inline module.
        pub mod inline {
            //! Inner docs for the module.
            func f() {}
            mod nested { }
        }
    "});

    let ItemKind::Impl(imp) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(imp.generics.len(), 1);
    assert_eq!(sty(&imp.target), "Wrapper<T>");
    assert_eq!(imp.items.len(), 2);
    assert!(imp.items[1].is_public());

    let ItemKind::Module(outline) = &file.items[1].kind else {
        panic!()
    };
    assert_eq!(outline.name.as_str(), "outline");
    assert!(outline.items.is_none());

    let ItemKind::Module(inline) = &file.items[2].kind else {
        panic!()
    };
    assert_eq!(file.items[2].docs[0].text, " An inline module.");
    assert_eq!(inline.inner_docs[0].text, " Inner docs for the module.");
    let items = inline.items.as_ref().unwrap();
    assert_eq!(items.len(), 2);
    assert!(matches!(&items[1].kind, ItemKind::Module(m) if m.items.as_ref().unwrap().is_empty()));
}

#[test]
fn doc_comments() {
    let file = parse_ok(indoc! {"
        //! File docs.
        /*! More file docs. */

        /// First line.
        /// Second line.
        func documented() {}

        // Not a doc comment.
        /** Block doc. */
        record R {}

        func undocumented() {}
    "});

    assert_eq!(file.docs.len(), 2);
    assert_eq!(file.docs[0].text, " File docs.");
    assert_eq!(file.docs[1].text, " More file docs. ");

    let docs: Vec<_> = file.items[0].docs.iter().map(|d| d.text.as_str()).collect();
    assert_eq!(docs, [" First line.", " Second line."]);
    assert_eq!(file.items[0].docs[0].matching_source().as_str(), "/// First line.");

    assert_eq!(file.items[1].docs[0].text, " Block doc. ");
    assert!(file.items[2].docs.is_empty());
}

// ---------------------------------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn atomic_types() {
    for (source, variant) in [
        ("bool", AtomicTyVariant::Bool),
        ("char", AtomicTyVariant::Char),
        ("u8", AtomicTyVariant::U8),
        ("i8", AtomicTyVariant::I8),
        ("u16", AtomicTyVariant::U16),
        ("i16", AtomicTyVariant::I16),
        ("u32", AtomicTyVariant::U32),
        ("i32", AtomicTyVariant::I32),
        ("u64", AtomicTyVariant::U64),
        ("i64", AtomicTyVariant::I64),
        ("f32", AtomicTyVariant::F32),
        ("f64", AtomicTyVariant::F64),
    ] {
        let parsed = ty(source);
        assert_eq!(parsed.downcast_primitive().unwrap().variant, variant);
        assert_eq!(parsed.matching_source().as_str(), source);
        assert_eq!(variant.keyword(), source);
    }
}

#[test]
fn compound_types() {
    let cases = [
        ("@u64", "@u64"),
        ("@@ u8", "@@u8"),
        ("MyType", "MyType"),
        ("std::collections::Map", "std::collections::Map"),
        (
            "MyType<i8, @@@i8, OtherType<ThirdType>, >",
            "MyType<i8, @@@i8, OtherType<ThirdType>>",
        ),
        ("Vec<Vec<u8>>", "Vec<Vec<u8>>"),
        ("A<B<C<D>>>", "A<B<C<D>>>"),
        ("A<B<C>> ", "A<B<C>>"),
        ("[u8]", "[u8]"),
        ("[u8; 4]", "[u8; 4]"),
        ("[[f32; 4]; N * 2]", "[[f32; 4]; (* N 2)]"),
        ("func()", "func()"),
        ("func(u8, @T,) -> func() -> bool", "func(u8, @T) -> func() -> bool"),
    ];

    for (source, expected) in cases {
        assert_eq!(sty(&ty(source)), expected, "parsing {source:?}");
    }
}

#[test]
fn nested_generic_matching_source() {
    let parsed = ty("Vec<Vec<T>>");
    let outer = parsed.downcast_named().unwrap();
    assert_eq!(outer.matching_source.as_str(), "Vec<Vec<T>>");
    let inner = outer.generic_tys[0].downcast_named().unwrap();
    assert_eq!(inner.matching_source.as_str(), "Vec<T>");
}

#[test]
fn generic_closers_in_statements() {
    // `>>=` and `>=` right after generic arguments need to be split up.
    let file = parse_ok("func f() { let a: Vec<Vec<u8>>= v; let b: Vec<u8>= w; a >>= 1; }");
    let ItemKind::Function(f) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(
        sblock(f.body.as_ref().unwrap()),
        "{(let a: Vec<Vec<u8>> = v) (let b: Vec<u8> = w) (>>= a 1)}"
    );
}

// ---------------------------------------------------------------------------------------------------------------------
// Expressions
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn precedence_and_associativity() {
    let cases = [
        ("1 + 2 * 3", "(+ 1 (* 2 3))"),
        ("1 * 2 + 3", "(+ (* 1 2) 3)"),
        ("1 - 2 - 3", "(- (- 1 2) 3)"),
        ("a / b % c", "(% (/ a b) c)"),
        ("a << 1 + 2", "(<< a (+ 1 2))"),
        ("a & b ^ c | d", "(| (^ (& a b) c) d)"),
        ("a == b && c != d || e", "(|| (&& (== a b) (!= c d)) e)"),
        ("a < b + 1", "(< a (+ b 1))"),
        ("a | b == c", "(== (| a b) c)"),
        ("a || b && c", "(|| a (&& b c))"),
        ("0..n + 1", "(.. 0 (+ n 1))"),
        ("1..=100", "(..= 1 100)"),
        ("-a * b", "(* (- a) b)"),
        ("-a.b", "(- (. a b))"),
        ("!f(x)", "(! (call f x))"),
        ("*p + 1", "(+ (* p) 1)"),
        ("@x.y", "(@ (. x y))"),
        ("~-!a", "(~ (- (! a)))"),
        ("-x as u8", "(as (- x) u8)"),
        ("a as u8 as u16", "(as (as a u8) u16)"),
        ("a + b as u64", "(+ a (as b u64))"),
        ("(1 + 2) * 3", "(* (paren (+ 1 2)) 3)"),
    ];

    for (source, expected) in cases {
        assert_eq!(s(source), expected, "parsing {source:?}");
    }
}

#[test]
fn postfix_chains() {
    assert_eq!(s("a.b.c"), "(. (. a b) c)");
    assert_eq!(s("f(1)(2)"), "(call (call f 1) 2)");
    assert_eq!(s("a.b(1, 2,)[i].c"), "(. (index (call (. a b) 1 2) i) c)");
    assert_eq!(s("std::io::println(\"hi\")"), "(call std::io::println \"hi\")");
    assert_eq!(s("f()"), "(call f)");
    assert_eq!(s("x as Vec<u8> < y"), "(< (as x Vec<u8>) y)");
}

#[test]
fn literals() {
    assert_eq!(s("1_000"), "1000");
    assert_eq!(s("0xFF"), "255");
    assert_eq!(s("0b1010_1010"), "170");
    assert_eq!(s("0o777"), "511");
    assert_eq!(s("1.5"), "1.5");
    assert_eq!(s("2.5e-3"), "0.0025");
    assert_eq!(s("1e3"), "1000.0");
    assert_eq!(s("true"), "true");
    assert_eq!(s("false"), "false");
    assert_eq!(s(r#""a\tb\n""#), r#""a\tb\n""#);
    assert_eq!(s(r#""\x41\u{1F600}\\\"\0""#), "\"A😀\\\\\\\"\\0\"");
    assert_eq!(s("'a'"), "'a'");
    assert_eq!(s(r"'\''"), r"'\''");
    assert_eq!(s(r"'\u{e9}'"), "'é'");
    assert_eq!(s("'😀'"), "'😀'");
    assert_eq!(s(r"`a {b} \``"), "`a {b} ``");

    let big = expr("340282366920938463463374607431768211456");
    let ExprKind::Literal(Literal::Integer(int)) = big.kind else {
        panic!()
    };
    assert_eq!(int.value, BigUint::from(u128::MAX) + 1u32);
}

#[test]
fn record_literals() {
    assert_eq!(s("Point { x: 1, y: 2 }"), "(record Point x: 1 y: 2)");
    assert_eq!(s("Point { x, y: y + 1, }"), "(record Point x: x y: (+ y 1))");
    assert_eq!(s("a::B {}"), "(record a::B )");

    let parsed = expr("P { x }");
    let ExprKind::Record(record) = parsed.kind else {
        panic!()
    };
    assert!(record.fields[0].shorthand);
}

#[test]
fn record_literals_in_conditions() {
    // Record literals are not allowed directly in `if`/`while`/`for` headers, so the braces start the body.
    assert_eq!(s("if x { y }"), "(if x {y})");
    assert_eq!(s("while x { y }"), "(while x {y})");
    assert_eq!(s("for i in xs { i }"), "(for i xs {i})");

    // But they're fine if parenthesized, or nested inside other delimiters.
    assert_eq!(s("if (P { x: 1 }).x { y }"), "(if (. (paren (record P x: 1)) x) {y})");
    assert_eq!(s("if f(P { x: 1 }) { y }"), "(if (call f (record P x: 1)) {y})");
    assert_eq!(s("if { P {} } { y }"), "(if {(record P )} {y})");
    assert_eq!(s("while xs[P {}] { y }"), "(while (index xs (record P )) {y})");

    // And the restriction doesn't leak out of the header.
    assert_eq!(s("if x { P { a: 1 } }"), "(if x {(record P a: 1)})");
}

#[test]
fn arrays() {
    assert_eq!(s("[]"), "[]");
    assert_eq!(s("[1, 2, 3,]"), "[1 2 3]");
    assert_eq!(s("[0; 16]"), "[0; 16]");
    assert_eq!(s("[[1, 2]; n]"), "[[1 2]; n]");

    let parsed = expr("[a; b]");
    assert!(matches!(parsed.kind, ExprKind::Array(ArrayLiteral::Repeat { .. })));
}

#[test]
fn control_flow() {
    assert_eq!(s("if a { 1 } else { 2 }"), "(if a {1} {2})");
    assert_eq!(s("if a { 1 } else if b { 2 } else { 3 }"), "(if a {1} (if b {2} {3}))");
    assert_eq!(s("loop { break; }"), "(loop {(break)})");
    assert_eq!(
        s("while i < 10 { i += 1; continue; }"),
        "(while (< i 10) {(+= i 1) (continue)})"
    );
    assert_eq!(s("for _ in 0..10 {}"), "(for _ (.. 0 10) {})");
    assert_eq!(s("{ let x = 1; x }"), "{(let x = 1) x}");
}

#[test]
fn matching_sources() {
    let parsed = expr("  a.b(c)  +  1 ");
    assert_eq!(parsed.matching_source.as_str(), "a.b(c)  +  1");

    let ExprKind::Binary(binary) = &parsed.kind else {
        panic!()
    };
    assert_eq!(binary.op, BinaryOperation::Add);
    assert_eq!(binary.op_source.as_str(), "+");
    assert_eq!(binary.lhs.matching_source.as_str(), "a.b(c)");

    let parsed = expr("-x");
    let ExprKind::Unary(unary) = &parsed.kind else {
        panic!()
    };
    assert_eq!(unary.op, UnaryOperation::Negate);
    assert_eq!(unary.op_source.as_str(), "-");
}

// ---------------------------------------------------------------------------------------------------------------------
// Statements
// ---------------------------------------------------------------------------------------------------------------------

/// Parse the body of a function and format it as an s-expression.
fn body(stmts: &str) -> String {
    let text = format!("func f() {{ {stmts} }}");
    let file = parse_ok(&text);
    let ItemKind::Function(f) = &file.items[0].kind else {
        panic!()
    };
    sblock(f.body.as_ref().unwrap())
}

#[test]
fn statements() {
    assert_eq!(body("let x = 1;"), "{(let x = 1)}");
    assert_eq!(body("var x: u8;"), "{(var x: u8)}");
    assert_eq!(body("let _ = f();"), "{(let _ = (call f))}");
    assert_eq!(body("return;"), "{(return)}");
    assert_eq!(body("return x + 1;"), "{(return (+ x 1))}");
    assert_eq!(body("f(); g()"), "{(call f); (call g)}");
    assert_eq!(body("f(); g();"), "{(call f); (call g);}");
}

#[test]
fn assignments() {
    let ops = ["", "+", "-", "*", "/", "%", "^", "&", "|", "<<", ">>"];

    for op in ops {
        assert_eq!(body(&format!("x {op}= 1;")), format!("{{({op}= x 1)}}"));
    }

    assert_eq!(body("a.b[c] = d"), "{(= (index (. a b) c) d)}");
    assert_eq!(body("*p = 1;"), "{(= (* p) 1)}");
}

#[test]
fn block_like_statements() {
    // Block-like expressions don't need semicolons, and end the statement (so `*p` here is a new statement).
    assert_eq!(body("if c {} *p = 1;"), "{(if c {}); (= (* p) 1)}");
    assert_eq!(body("while c {} loop {} x"), "{(while c {}); (loop {}); x}");
    assert_eq!(body("{ a } (b)"), "{{a}; (paren b)}");
    // The last block-like expression is the tail of the block.
    assert_eq!(body("if a { 1 } else { 2 }"), "{(if a {1} {2})}");
    // A semicolon after a block-like expression is fine too.
    assert_eq!(body("if a {};"), "{(if a {});}");
}

// ---------------------------------------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------------------------------------

#[test]
fn missing_semicolons() {
    assert_eq!(errors("func f() { a b }"), ["expected `;` after expression"]);
    assert_eq!(errors("func f() { a = 1 b }"), ["expected `;` after assignment"]);
    assert!(errors("func f() { a; b }").is_empty());
}

#[test]
fn invalid_literals() {
    assert_eq!(errors(r#"const A = "\q";"#), ["unknown character escape `\\q`"]);
    assert_eq!(errors(r#"const A = "\x80";"#), ["out of range hex escape"]);
    assert_eq!(errors(r#"const A = "\x4";"#), ["invalid hex escape"]);
    assert_eq!(errors(r#"const A = "\u{110000}";"#), ["invalid unicode escape"]);
    assert_eq!(errors(r#"const A = "\u{}";"#), ["invalid unicode escape"]);
    assert_eq!(errors(r#"const A = "\u1234";"#), ["invalid unicode escape"]);
    assert_eq!(errors(r#"const A = "\u{1234";"#), ["invalid unicode escape"]);
    assert_eq!(errors("const A = '';"), ["empty character literal"]);
    assert_eq!(errors("const A = 'ab';"), ["character literal may only contain one character"]);
    assert_eq!(errors("const A = 1e999;"), ["float literal is out of range"]);
}

#[test]
fn lexical_errors() {
    assert_eq!(
        errors("const A = \"abc"),
        [
            "unterminated string literal",
            "syntax error: expected `;`, found end of input"
        ]
    );
    assert_eq!(
        errors("const A = 'a"),
        [
            "unterminated character literal",
            "syntax error: expected `;`, found end of input"
        ]
    );
    assert_eq!(errors("/* /* */"), ["unterminated block comment"]);
    assert_eq!(errors("const A = 1 §§ ;"), ["unexpected characters \"§§\" in source"]);
}

#[test]
fn semantic_syntax_errors() {
    assert_eq!(errors("func f() { 1 = x; }"), ["invalid assignment target"]);
    assert_eq!(errors("func f() { f() += x; }"), ["invalid assignment target"]);
    assert!(errors("func f() { (*p).x = 1; (a) = 2; }").is_empty());

    assert_eq!(errors("const A = a < b < c;"), ["comparison operators cannot be chained"]);
    assert!(errors("const A = (a < b) < c;").is_empty());
    assert_eq!(errors("const A = a..b..c;"), ["ranges cannot be chained"]);
}

#[test]
fn duplicates() {
    assert_eq!(errors("record R { a: u8, a: u8 }"), ["field `a` is declared more than once"]);
    assert_eq!(errors("enum E { A, B, A }"), ["variant `A` is declared more than once"]);
    assert_eq!(errors("union U { a | a: u8 }"), ["variant `a` is declared more than once"]);
    assert_eq!(errors("func f(a: u8, a: u8) {}"), ["parameter `a` is declared more than once"]);
    assert_eq!(
        errors("func f<T, T>() {}"),
        ["generic parameter `T` is declared more than once"]
    );
    assert_eq!(errors("pure pure func f() {}"), ["duplicate `pure` modifier"]);
    assert_eq!(
        errors("const P = Point { x: 1, x: 2 };"),
        ["field initializer `x` is declared more than once"]
    );
}

#[test]
fn item_placement_errors() {
    assert_eq!(
        errors("impl T { use x; record R {} }"),
        [
            "import declarations are not allowed in impl blocks",
            "record declarations are not allowed in impl blocks",
        ]
    );
    assert_eq!(errors("func f() {}\n/// dangling"), ["doc comment is not followed by an item"]);
    assert_eq!(
        errors("func f() {}\n//! late inner docs"),
        ["inner doc comment is not at the start of a file or module"]
    );
}

#[test]
fn warnings_are_not_errors() {
    let parsed = parse("/// dangling");
    assert_eq!(parsed.diagnostics.len(), 1);
    assert!(!parsed.has_errors());
    assert!(parsed.into_result().is_ok());

    let parsed = parse("func");
    assert!(parsed.has_errors());
    assert!(parsed.into_result().is_err());
}

#[test]
fn syntax_error_messages() {
    assert_eq!(errors("func f( {}"), ["syntax error: expected identifier or `)`, found `{`"]);
    assert_eq!(
        errors("func f() { let = 3; }"),
        ["syntax error: expected identifier or `_`, found `=`"]
    );
    assert_eq!(
        errors("func f() { x + ; }"),
        ["syntax error: expected an expression, found `;`"]
    );
    assert_eq!(
        errors("record R { a: u8 b: u8 }"),
        ["syntax error: expected `,` or `}`, found identifier `b`"]
    );
    assert_eq!(
        errors("42"),
        ["syntax error: expected an item or end of input, found integer literal `42`"]
    );
    assert_eq!(
        errors("func f() {"),
        ["syntax error: expected a statement or `}`, found end of input"]
    );
}

#[test]
fn recovery_keeps_later_items() {
    let parsed = parse(indoc! {"
        func broken( { let = ; }
        record R { a: u8 b: u8 }
        § garbage $ here
        func fine(x: u8) -> u8 { x }
    "});

    assert!(parsed.has_errors());
    let names: Vec<String> = parsed
        .ast
        .items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Function(f) => f.name.as_str().to_owned(),
            ItemKind::Record(r) => r.name.as_str().to_owned(),
            _ => panic!(),
        })
        .collect();
    assert_eq!(names, ["broken", "R", "fine"]);

    let ItemKind::Function(fine) = &parsed.ast.items[2].kind else {
        panic!()
    };
    assert_eq!(sblock(fine.body.as_ref().unwrap()), "{x}");
}

#[test]
fn error_nodes_in_ast() {
    let parsed = parse("const A: = ;");
    let ItemKind::Const(a) = &parsed.ast.items[0].kind else {
        panic!()
    };
    assert!(a.ty.as_ref().is_none_or(Type::is_error));
    assert!(a.value.is_error());

    let parsed = parse("func () {}");
    let ItemKind::Function(f) = &parsed.ast.items[0].kind else {
        panic!()
    };
    assert!(f.name.is_missing());

    let parsed = parse_expr(source("1 +"));
    let ExprKind::Binary(binary) = &parsed.ast.kind else {
        panic!()
    };
    assert!(binary.rhs.is_error());

    let parsed = parse_type(source("Vec<"));
    assert!(parsed.has_errors());
    assert_eq!(sty(&parsed.ast), "Vec<<error>>");
}

#[test]
fn trailing_input_after_entry_point() {
    let parsed = parse_expr(source("1 + 2 )"));
    assert_eq!(messages(&parsed), ["syntax error: expected end of input, found `)`"]);
    assert_eq!(sexpr(&parsed.ast), "(+ 1 2)");

    // Make sure the token splitting for generics doesn't break end of input detection.
    let parsed = parse_type(source("A<B<C>> x"));
    assert_eq!(messages(&parsed), ["syntax error: expected end of input, found identifier `x`"]);
    let parsed = parse_type(source("A<B<C>>"));
    assert!(parsed.diagnostics.is_empty());
}

#[test]
fn diagnostics_are_sorted_by_location() {
    let parsed = parse("const A = '';\nconst B = \"\\q\" §;\nconst C = a < b < c;");
    let starts: Vec<usize> = parsed
        .diagnostics
        .iter()
        .map(|d| d.0.labels[0].range.start)
        .collect();
    let mut sorted = starts.clone();
    sorted.sort();
    assert_eq!(starts, sorted);
    assert_eq!(starts.len(), 4);
}

#[test]
fn rendered_diagnostics() {
    assert_eq!(
        render("func main() {\n    let x = \"\\q\";\n    1 = x\n}\n"),
        indoc! {r#"
            error: unknown character escape `\q`
              ┌─ <NO_NAME>:2:14
              │
            2 │     let x = "\q";
              │              ^^
              │
              = valid escapes are `\n`, `\r`, `\t`, `\0`, `\\`, `\'`, `\"`, `\``, `\xNN`, and `\u{NNNN}`

            error: invalid assignment target
              ┌─ <NO_NAME>:3:5
              │
            3 │     1 = x
              │     ^ cannot assign to this expression
              │
              = only variables, fields, index expressions, and dereferences can be assigned to

        "#}
    );
}
