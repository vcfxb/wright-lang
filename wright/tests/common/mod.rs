//! Helpers shared by the parser integration tests.

#![allow(dead_code)]

use std::sync::Arc;
use termcolor::Buffer;
use wright::{
    ast::{
        SourceFile,
        expr::{ArrayLiteral, Binding, Expr, ExprKind},
        literal::Literal,
        stmt::{Block, StmtKind},
        ty::Type,
    },
    parser::{Parsed, parse_expr, parse_source_file, parse_type},
    source_tracking::{SourceMap, SourceRef, filename::FileName, source::Source},
};

/// Make a source from a string.
pub fn source(text: &str) -> SourceRef {
    Arc::new(Source::new_from_string(FileName::None, text.to_owned()))
}

/// Parse a source file.
pub fn parse(text: &str) -> Parsed<SourceFile> {
    parse_source_file(source(text))
}

/// Get the messages of all the diagnostics from a parse.
pub fn messages<T>(parsed: &Parsed<T>) -> Vec<String> {
    parsed
        .diagnostics
        .iter()
        .map(|d| d.0.message.clone())
        .collect()
}

/// Parse a source file, asserting there are no diagnostics at all.
pub fn parse_ok(text: &str) -> SourceFile {
    let parsed = parse(text);
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics for {text:?}:\n{}",
        render_parsed(&parsed)
    );
    parsed.ast
}

/// Parse a source file and get the messages of its diagnostics.
pub fn errors(text: &str) -> Vec<String> {
    messages(&parse(text))
}

/// Parse an expression, asserting there are no diagnostics.
pub fn expr(text: &str) -> Expr {
    let parsed = parse_expr(source(text));
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics for {text:?}:\n{}",
        render_parsed(&parsed)
    );
    parsed.ast
}

/// Parse a type, asserting there are no diagnostics.
pub fn ty(text: &str) -> Type {
    let parsed = parse_type(source(text));
    assert!(
        parsed.diagnostics.is_empty(),
        "unexpected diagnostics for {text:?}:\n{}",
        render_parsed(&parsed)
    );
    parsed.ast
}

/// Render all the diagnostics of a parse to a string, without colors.
pub fn render_parsed<T>(parsed: &Parsed<T>) -> String {
    let map = SourceMap::new();
    map.add_ref(parsed.syntax_tree.source().clone());

    let mut buffer = Buffer::no_color();

    for diagnostic in &parsed.diagnostics {
        diagnostic
            .write(&map, &mut buffer, &Default::default())
            .unwrap();
    }

    String::from_utf8(buffer.into_inner()).unwrap()
}

/// Render the diagnostics produced by parsing some source.
pub fn render(text: &str) -> String {
    render_parsed(&parse(text))
}

/// Format an expression as an s-expression, which makes it easy to check the structure of expressions in tests.
pub fn sexpr(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Literal(lit) => match lit {
            Literal::Integer(i) => i.value.to_string(),
            Literal::Float(f) => format!("{:?}", f.value),
            Literal::Boolean(b) => b.value.to_string(),
            Literal::String(s) => format!("{:?}", s.value),
            Literal::FormatString(s) => format!("`{}`", s.value),
            Literal::Char(c) => format!("{:?}", c.value),
        },
        ExprKind::Path(path) => path.full_path.as_str().to_owned(),
        ExprKind::Record(record) => {
            let fields: Vec<String> = record
                .fields
                .iter()
                .map(|f| format!("{}: {}", f.name.as_str(), sexpr(&f.value)))
                .collect();
            format!("(record {} {})", record.name.full_path.as_str(), fields.join(" "))
        }
        ExprKind::Array(ArrayLiteral::List(items)) => {
            let items: Vec<String> = items.iter().map(sexpr).collect();
            format!("[{}]", items.join(" "))
        }
        ExprKind::Array(ArrayLiteral::Repeat { value, count }) => {
            format!("[{}; {}]", sexpr(value), sexpr(count))
        }
        ExprKind::Paren(inner) => format!("(paren {})", sexpr(inner)),
        ExprKind::Block(block) => sblock(block),
        ExprKind::If(if_expr) => match &if_expr.else_branch {
            Some(else_branch) => format!(
                "(if {} {} {})",
                sexpr(&if_expr.condition),
                sblock(&if_expr.then_block),
                sexpr(else_branch)
            ),
            None => format!("(if {} {})", sexpr(&if_expr.condition), sblock(&if_expr.then_block)),
        },
        ExprKind::While(w) => format!("(while {} {})", sexpr(&w.condition), sblock(&w.body)),
        ExprKind::Loop(l) => format!("(loop {})", sblock(&l.body)),
        ExprKind::For(f) => {
            let binding = match &f.binding {
                Binding::Named(name) => name.as_str(),
                Binding::Wildcard(_) => "_",
            };
            format!("(for {binding} {} {})", sexpr(&f.iterable), sblock(&f.body))
        }
        ExprKind::Call(call) => {
            let mut parts = vec![sexpr(&call.callee)];
            parts.extend(call.args.iter().map(sexpr));
            format!("(call {})", parts.join(" "))
        }
        ExprKind::Index(index) => format!("(index {} {})", sexpr(&index.base), sexpr(&index.index)),
        ExprKind::Field(field) => format!("(. {} {})", sexpr(&field.base), field.field.as_str()),
        ExprKind::Unary(unary) => format!("({} {})", unary.op.symbol(), sexpr(&unary.operand)),
        ExprKind::Binary(binary) => {
            format!("({} {} {})", binary.op.symbol(), sexpr(&binary.lhs), sexpr(&binary.rhs))
        }
        ExprKind::Cast(cast) => format!("(as {} {})", sexpr(&cast.expr), sty(&cast.ty)),
        ExprKind::Range(range) => format!(
            "({} {} {})",
            if range.inclusive { "..=" } else { ".." },
            sexpr(&range.start),
            sexpr(&range.end)
        ),
        ExprKind::Error => "<error>".to_owned(),
    }
}

/// Format a block as an s-expression.
pub fn sblock(block: &Block) -> String {
    let mut parts: Vec<String> = block
        .stmts
        .iter()
        .map(|stmt| match &stmt.kind {
            StmtKind::Let(let_stmt) => {
                let binding = match &let_stmt.binding {
                    Binding::Named(name) => name.as_str().to_owned(),
                    Binding::Wildcard(_) => "_".to_owned(),
                };
                let keyword = if let_stmt.mutable { "var" } else { "let" };
                let ty = let_stmt
                    .ty
                    .as_ref()
                    .map(|t| format!(": {}", sty(t)))
                    .unwrap_or_default();
                let value = let_stmt
                    .value
                    .as_ref()
                    .map(|v| format!(" = {}", sexpr(v)))
                    .unwrap_or_default();
                format!("({keyword} {binding}{ty}{value})")
            }
            StmtKind::Assign(assign) => format!(
                "({}= {} {})",
                assign.op.map(|op| op.symbol()).unwrap_or(""),
                sexpr(&assign.target),
                sexpr(&assign.value)
            ),
            StmtKind::Expr(expr) => format!("{};", sexpr(expr)),
            StmtKind::Return(Some(value)) => format!("(return {})", sexpr(value)),
            StmtKind::Return(None) => "(return)".to_owned(),
            StmtKind::Break => "(break)".to_owned(),
            StmtKind::Continue => "(continue)".to_owned(),
        })
        .collect();

    if let Some(tail) = &block.tail {
        parts.push(sexpr(tail));
    }

    format!("{{{}}}", parts.join(" "))
}

/// Format a type as an s-expression.
pub fn sty(ty: &Type) -> String {
    match ty {
        Type::Atomic(atomic) => atomic.variant.keyword().to_owned(),
        Type::Reference(reference) => format!("@{}", sty(&reference.target_ty)),
        Type::Named(named) if named.generic_tys.is_empty() => {
            named.name.full_path.as_str().to_owned()
        }
        Type::Named(named) => {
            let generics: Vec<String> = named.generic_tys.iter().map(sty).collect();
            format!("{}<{}>", named.name.full_path.as_str(), generics.join(", "))
        }
        Type::Array(array) => match &array.length {
            Some(length) => format!("[{}; {}]", sty(&array.element_ty), sexpr(length)),
            None => format!("[{}]", sty(&array.element_ty)),
        },
        Type::Function(function) => {
            let params: Vec<String> = function.param_tys.iter().map(sty).collect();
            match &function.return_ty {
                Some(ret) => format!("func({}) -> {}", params.join(", "), sty(ret)),
                None => format!("func({})", params.join(", ")),
            }
        }
        Type::Error(_) => "<error>".to_owned(),
    }
}

/// Parse an expression and format it as an s-expression.
pub fn s(text: &str) -> String {
    sexpr(&expr(text))
}
