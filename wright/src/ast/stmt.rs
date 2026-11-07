//! AST models for statements and blocks.

use super::{
    AstNode,
    expr::{BinaryOperation, Binding, Expr},
    ty::Type,
};
use crate::source_tracking::fragment::Fragment;

/// A block of statements, optionally ending in a tail expression that gives the block its value.
///
/// i.e. `{ let x = 1; x + 1 }`
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The source of the whole block, including the braces.
    pub matching_source: Fragment,

    /// The statements in the block, in order.
    pub stmts: Vec<Stmt>,

    /// The final expression of the block (without a trailing semicolon), which is the value of the block.
    pub tail: Option<Box<Expr>>,
}

impl AstNode for Block {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}

/// A statement inside a [Block].
#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    /// The source of the statement, including any trailing semicolon.
    pub matching_source: Fragment,

    /// What kind of statement this is.
    pub kind: StmtKind,
}

impl AstNode for Stmt {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}

/// The different kinds of [Stmt]s.
#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// A `let` or `var` variable declaration.
    Let(LetStmt),
    /// An assignment, such as `x = 1` or `x += 1`.
    Assign(AssignStmt),
    /// An expression evaluated for its side effects, such as `f();` or `if c { ... }`.
    Expr(Expr),
    /// A `return` statement, with an optional value.
    Return(Option<Expr>),
    /// A `break` statement.
    Break,
    /// A `continue` statement.
    Continue,
}

/// A `let` (immutable) or `var` (mutable) variable declaration.
///
/// i.e. `let x: u8 = 1;`
#[derive(Debug, Clone, PartialEq)]
pub struct LetStmt {
    /// Was this declared with `var` (mutable) rather than `let` (immutable)?
    pub mutable: bool,

    /// The name being bound.
    pub binding: Binding,

    /// The declared type, if any.
    pub ty: Option<Type>,

    /// The initial value, if any.
    pub value: Option<Expr>,
}

/// An assignment, such as `x = 1` or `x += 1`.
#[derive(Debug, Clone, PartialEq)]
pub struct AssignStmt {
    /// The place being assigned to.
    pub target: Expr,

    /// For compound assignments (such as `+=`), the operation applied. [None] for plain `=` assignments.
    pub op: Option<BinaryOperation>,

    /// The source of the assignment operator.
    pub op_source: Fragment,

    /// The value being assigned.
    pub value: Expr,
}
