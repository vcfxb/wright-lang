//! AST models for expressions in wright source code.

use super::{AstNode, identifier::Identifier, literal::Literal, path::Path, stmt::Block, ty::Type};
use crate::source_tracking::fragment::Fragment;

/// An expression in wright source code.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// The source code of the whole expression.
    pub matching_source: Fragment,

    /// What kind of expression this is.
    pub kind: ExprKind,
}

impl Expr {
    /// Is this an [ExprKind::Error]?
    pub fn is_error(&self) -> bool {
        matches!(self.kind, ExprKind::Error)
    }

    /// Is this a "block-like" expression -- one that ends with a block (`{ ... }`) and so does not need a
    /// semicolon after it when used as a statement?
    pub fn is_block_like(&self) -> bool {
        matches!(
            self.kind,
            ExprKind::Block(_)
                | ExprKind::If(_)
                | ExprKind::While(_)
                | ExprKind::Loop(_)
                | ExprKind::For(_)
        )
    }

    /// Is this a "place" expression -- one that refers to a location in memory that can be assigned to?
    /// These are paths, field accesses, index expressions, dereferences, and parenthesized place expressions.
    pub fn is_place(&self) -> bool {
        match &self.kind {
            ExprKind::Path(_) | ExprKind::Field(_) | ExprKind::Index(_) => true,
            ExprKind::Unary(unary) => unary.op == UnaryOperation::Dereference,
            ExprKind::Paren(inner) => inner.is_place(),
            // Don't report errors on top of errors.
            ExprKind::Error => true,
            _ => false,
        }
    }
}

impl AstNode for Expr {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}

/// The different kinds of [Expr]s.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// A literal value, such as `1`, `"hi"`, or `true`.
    Literal(Literal),
    /// A path to a variable or item, such as `x` or `std::io::println`.
    Path(Path),
    /// A record literal, such as `Point { x: 1, y: 2 }`.
    Record(RecordLiteral),
    /// An array literal, such as `[1, 2, 3]` or `[0; 16]`.
    Array(ArrayLiteral),
    /// A parenthesized expression, such as `(a + b)`.
    Paren(Box<Expr>),
    /// A block expression, such as `{ let x = 1; x + 1 }`.
    Block(Block),
    /// An `if` expression, possibly with `else` branches.
    If(IfExpr),
    /// A `while` loop.
    While(WhileExpr),
    /// An infinite `loop`.
    Loop(LoopExpr),
    /// A `for` loop.
    For(ForExpr),
    /// A function call, such as `f(1, 2)`.
    Call(CallExpr),
    /// An index expression, such as `a[i]`.
    Index(IndexExpr),
    /// A field access, such as `point.x`.
    Field(FieldExpr),
    /// A unary operation, such as `-x` or `!done`.
    Unary(UnaryExpr),
    /// A binary operation, such as `a + b` or `x && y`.
    Binary(BinaryExpr),
    /// A type cast, such as `x as u64`.
    Cast(CastExpr),
    /// A range, such as `0..10` or `1..=100`.
    Range(RangeExpr),
    /// An expression that could not be parsed. The parser will have emitted an error for it.
    Error,
}

/// A record literal, such as `Point { x: 1, y: 2 }`.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordLiteral {
    /// The name of the record type being constructed.
    pub name: Path,

    /// The field initializers, in source order.
    pub fields: Vec<FieldInit>,
}

/// A field initializer in a [RecordLiteral], such as the `x: 1` in `Point { x: 1 }`.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldInit {
    /// The source of this field initializer.
    pub matching_source: Fragment,

    /// The name of the field.
    pub name: Identifier,

    /// The value of the field. For shorthand initializers (`Point { x }`) this is a path expression referring to the
    /// variable with the same name as the field.
    pub value: Expr,

    /// Was this written using the shorthand `Point { x }` syntax?
    pub shorthand: bool,
}

impl AstNode for FieldInit {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}

/// An array literal.
#[derive(Debug, Clone, PartialEq)]
pub enum ArrayLiteral {
    /// A list of elements, such as `[1, 2, 3]`.
    List(Vec<Expr>),

    /// A value repeated some number of times, such as `[0; 16]`.
    Repeat {
        /// The value to repeat.
        value: Box<Expr>,
        /// The number of times to repeat it.
        count: Box<Expr>,
    },
}

/// An `if` expression.
#[derive(Debug, Clone, PartialEq)]
pub struct IfExpr {
    /// The condition being tested.
    pub condition: Box<Expr>,

    /// The block run when the condition is true.
    pub then_block: Block,

    /// The `else` branch, if there is one. This is always an [ExprKind::If] (for `else if`), an [ExprKind::Block],
    /// or an [ExprKind::Error].
    pub else_branch: Option<Box<Expr>>,
}

/// A `while` loop.
#[derive(Debug, Clone, PartialEq)]
pub struct WhileExpr {
    /// The condition checked before every iteration.
    pub condition: Box<Expr>,

    /// The body of the loop.
    pub body: Block,
}

/// An infinite `loop`.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopExpr {
    /// The body of the loop.
    pub body: Block,
}

/// A `for` loop, such as `for i in 0..10 { ... }`.
#[derive(Debug, Clone, PartialEq)]
pub struct ForExpr {
    /// The binding each element is assigned to.
    pub binding: Binding,

    /// The expression being iterated over.
    pub iterable: Box<Expr>,

    /// The body of the loop.
    pub body: Block,
}

/// A name being bound in a `let`/`var` statement or `for` loop.
#[derive(Debug, Clone, PartialEq)]
pub enum Binding {
    /// A named binding, such as `x`.
    Named(Identifier),

    /// A wildcard (`_`) that discards the value.
    Wildcard(Fragment),
}

impl AstNode for Binding {
    fn matching_source(&self) -> &Fragment {
        match self {
            Binding::Named(identifier) => &identifier.fragment,
            Binding::Wildcard(fragment) => fragment,
        }
    }
}

/// A function call, such as `f(1, 2)`.
#[derive(Debug, Clone, PartialEq)]
pub struct CallExpr {
    /// The function being called.
    pub callee: Box<Expr>,

    /// The arguments, in order.
    pub args: Vec<Expr>,
}

/// An index expression, such as `a[i]`.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexExpr {
    /// The expression being indexed.
    pub base: Box<Expr>,

    /// The index.
    pub index: Box<Expr>,
}

/// A field access, such as `point.x`.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldExpr {
    /// The expression whose field is being accessed.
    pub base: Box<Expr>,

    /// The name of the field.
    pub field: Identifier,
}

/// A unary operation, such as `-x`.
#[derive(Debug, Clone, PartialEq)]
pub struct UnaryExpr {
    /// The operation being applied.
    pub op: UnaryOperation,

    /// The source of the operator token.
    pub op_source: Fragment,

    /// The operand.
    pub operand: Box<Expr>,
}

/// The different unary operations.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum UnaryOperation {
    /// `@x` -- take a reference to `x`.
    Reference,
    /// `*x` -- dereference `x`.
    Dereference,
    /// `-x` -- arithmetic negation.
    Negate,
    /// `!x` -- boolean not.
    BooleanNot,
    /// `~x` -- bitwise not.
    BitwiseNot,
}

impl UnaryOperation {
    /// Get the symbol used for this operation in source code.
    pub const fn symbol(self) -> &'static str {
        match self {
            UnaryOperation::Reference => "@",
            UnaryOperation::Dereference => "*",
            UnaryOperation::Negate => "-",
            UnaryOperation::BooleanNot => "!",
            UnaryOperation::BitwiseNot => "~",
        }
    }
}

/// A binary operation, such as `a + b`.
#[derive(Debug, Clone, PartialEq)]
pub struct BinaryExpr {
    /// The operation being applied.
    pub op: BinaryOperation,

    /// The source of the operator token.
    pub op_source: Fragment,

    /// The left hand side.
    pub lhs: Box<Expr>,

    /// The right hand side.
    pub rhs: Box<Expr>,
}

/// The different binary operations.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
#[allow(missing_docs)]
pub enum BinaryOperation {
    Multiply,
    Divide,
    Remainder,
    Add,
    Subtract,
    ShiftLeft,
    ShiftRight,
    BitwiseAnd,
    BitwiseXor,
    BitwiseOr,
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    BooleanAnd,
    BooleanOr,
}

impl BinaryOperation {
    /// Get the symbol used for this operation in source code.
    pub const fn symbol(self) -> &'static str {
        use BinaryOperation::*;

        match self {
            Multiply => "*",
            Divide => "/",
            Remainder => "%",
            Add => "+",
            Subtract => "-",
            ShiftLeft => "<<",
            ShiftRight => ">>",
            BitwiseAnd => "&",
            BitwiseXor => "^",
            BitwiseOr => "|",
            Equal => "==",
            NotEqual => "!=",
            Less => "<",
            LessOrEqual => "<=",
            Greater => ">",
            GreaterOrEqual => ">=",
            BooleanAnd => "&&",
            BooleanOr => "||",
        }
    }

    /// Is this a comparison operation (`==`, `!=`, `<`, `<=`, `>`, `>=`)?
    pub const fn is_comparison(self) -> bool {
        use BinaryOperation::*;

        matches!(self, Equal | NotEqual | Less | LessOrEqual | Greater | GreaterOrEqual)
    }
}

/// A type cast, such as `x as u64`.
#[derive(Debug, Clone, PartialEq)]
pub struct CastExpr {
    /// The expression being cast.
    pub expr: Box<Expr>,

    /// The type it's being cast to.
    pub ty: Type,
}

/// A range, such as `0..10` or `1..=100`.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeExpr {
    /// The start of the range.
    pub start: Box<Expr>,

    /// The end of the range.
    pub end: Box<Expr>,

    /// Does the range include its end (`..=`)?
    pub inclusive: bool,
}
