//! Lowering from the lossless [SyntaxTree] to the [AST](crate::ast).
//!
//! Lowering never fails -- if the syntax tree is incomplete (because the parser recovered from syntax errors),
//! missing pieces become [ExprKind::Error], [Type::Error], or [missing identifiers](Identifier::is_missing).
//!
//! Lowering is also where checks that are awkward to express in an LL(1) grammar happen, such as:
//! - Missing semicolons between statements.
//! - Invalid escape sequences in string and character literals, and character literals with the wrong length.
//! - Invalid assignment targets (`1 = x`).
//! - Chained comparisons (`a < b < c`) and ranges (`a..b..c`).
//! - Duplicate names in the same declaration (fields, variants, parameters, generics) and duplicate modifiers.
//! - Items that aren't allowed in `impl` blocks, and doc comments that don't document anything.

use super::MAX_NESTING_DEPTH;
use super::cst::{Node, NodeRef, Rule, SyntaxTree};
use crate::ast::{
    AstNode, DocComment, SourceFile,
    decl::{
        Item, ItemKind, Visibility,
        constant::ConstDecl,
        enumeration::{EnumDecl, EnumVariant},
        function::{FunctionDecl, FunctionModifier, FunctionModifierKind, Param},
        implementation::ImplDecl,
        import::ImportDecl,
        module::ModuleDecl,
        record::{RecordDecl, RecordField},
        type_alias::TypeAlias,
        union::{UnionDecl, UnionVariant},
    },
    expr::{
        ArrayLiteral, BinaryExpr, BinaryOperation, Binding, CallExpr, CastExpr, Expr, ExprKind,
        FieldExpr, FieldInit, ForExpr, IfExpr, IndexExpr, LoopExpr, RangeExpr, RecordLiteral,
        UnaryExpr, UnaryOperation, WhileExpr,
    },
    identifier::Identifier,
    literal::{
        BooleanLiteral, CharLiteral, FloatLiteral, FormatStringLiteral, IntegerLiteral, Literal,
        StringLiteral,
    },
    path::Path,
    stmt::{AssignStmt, Block, LetStmt, Stmt, StmtKind},
    ty::{ArrayTy, AtomicTy, AtomicTyVariant, FunctionTy, NamedTy, ReferenceTy, Type},
};
use crate::lexer::token::TokenTy;
use crate::source_tracking::fragment::Fragment;
use crate::terminal_interface::reporting::{Diagnostic, Highlight};
use num::{BigUint, Num};
use std::collections::HashMap;

/// Is this rule one of the expression rules?
fn is_expr_rule(rule: Rule) -> bool {
    use Rule::*;

    matches!(
        rule,
        Expr | Literal
            | PathExpr
            | RecordExpr
            | ParenExpr
            | ArrayExpr
            | Block
            | IfExpr
            | WhileExpr
            | LoopExpr
            | ForExpr
            | CallExpr
            | IndexExpr
            | FieldExpr
            | UnaryExpr
            | BinaryExpr
            | CastExpr
            | RangeExpr
    )
}

/// Is this rule one of the type signature rules?
fn is_ty_rule(rule: Rule) -> bool {
    use Rule::*;

    matches!(rule, Ty | PrimitiveTy | ReferenceTy | NamedTy | ArrayTy | FuncTy)
}

/// Is this rule one of the declaration (item) rules?
fn is_item_rule(rule: Rule) -> bool {
    use Rule::*;

    matches!(
        rule,
        UseDecl
            | ConstDecl
            | TypeAliasDecl
            | FuncDecl
            | RecordDecl
            | EnumDecl
            | UnionDecl
            | ImplDecl
            | ModDecl
    )
}

/// Is this rule one of the statement rules?
fn is_stmt_rule(rule: Rule) -> bool {
    use Rule::*;

    matches!(rule, LetStmt | ReturnStmt | BreakStmt | ContinueStmt | ExprStmt | AssignStmt)
}

/// Lowers a [SyntaxTree] into AST nodes, collecting diagnostics along the way.
pub(crate) struct Lowerer<'t> {
    tree: &'t SyntaxTree,
    diags: &'t mut Vec<Diagnostic>,

    /// The current nesting depth of expressions, types, and blocks being lowered.
    depth: usize,

    /// Has an error been reported for exceeding [MAX_NESTING_DEPTH]? Only one is reported per tree.
    reported_too_deep: bool,
}

impl<'t> Lowerer<'t> {
    /// Create a new lowerer over the given tree.
    pub(crate) fn new(tree: &'t SyntaxTree, diags: &'t mut Vec<Diagnostic>) -> Self {
        Lowerer {
            tree,
            diags,
            depth: 0,
            reported_too_deep: false,
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Tree navigation helpers
    // -----------------------------------------------------------------------------------------------------------------

    /// Get the children of a node that aren't whitespace or comments.
    fn kids(&self, node: NodeRef) -> Vec<NodeRef> {
        self.tree
            .children(node)
            .filter(|child| !self.tree.token(*child).is_some_and(TokenTy::is_trivia))
            .collect()
    }

    /// Get the first child node with the given rule.
    fn find_rule(&self, node: NodeRef, rule: Rule) -> Option<NodeRef> {
        self.tree
            .children(node)
            .find(|child| self.tree.rule(*child) == Some(rule))
    }

    /// Get all child nodes with the given rule.
    fn find_rules(&self, node: NodeRef, rule: Rule) -> Vec<NodeRef> {
        self.tree
            .children(node)
            .filter(|child| self.tree.rule(*child) == Some(rule))
            .collect()
    }

    /// Get the first child token with the given type.
    fn find_token(&self, node: NodeRef, token: TokenTy) -> Option<NodeRef> {
        self.tree
            .children(node)
            .find(|child| self.tree.token(*child) == Some(token))
    }

    /// Get the child nodes that are expressions, in order.
    fn expr_kids(&self, node: NodeRef) -> Vec<NodeRef> {
        self.tree
            .children(node)
            .filter(|child| self.tree.rule(*child).is_some_and(is_expr_rule))
            .collect()
    }

    /// Get the first child node that is a type signature.
    fn ty_kid(&self, node: NodeRef) -> Option<NodeRef> {
        self.tree
            .children(node)
            .find(|child| self.tree.rule(*child).is_some_and(is_ty_rule))
    }

    /// Get the [Fragment] for a node.
    fn frag(&self, node: NodeRef) -> Fragment {
        self.tree.fragment(node)
    }

    /// Get an empty [Fragment] at the end of a node, used as the location of missing pieces.
    fn missing_at(&self, node: NodeRef) -> Fragment {
        let end = self.tree.span(node).end;

        Fragment {
            source: self.tree.source().clone(),
            range: end..end,
        }
    }

    /// Get the [Fragment] of the first child [Rule::Error] node if there is one, or an empty fragment at the end of
    /// the node otherwise. This is used as the location of AST error nodes.
    fn error_location(&self, node: NodeRef) -> Fragment {
        self.find_rule(node, Rule::Error)
            .map(|error| self.frag(error))
            .unwrap_or_else(|| self.missing_at(node))
    }

    /// Make an [Identifier] from the first [TokenTy::Identifier] child of a node, or a missing identifier if there
    /// isn't one.
    fn ident_kid(&self, node: NodeRef) -> Identifier {
        match self.find_token(node, TokenTy::Identifier) {
            Some(token) => Identifier {
                fragment: self.frag(token),
            },
            None => Identifier {
                fragment: self.missing_at(node),
            },
        }
    }

    /// Run a lowering function one level deeper, unless that would exceed [MAX_NESTING_DEPTH], in which case report
    /// an error (once) and return [None].
    ///
    /// The lexer bridge already limits nesting in most cases, but some constructs (such as chains of calls like
    /// `f()()()`) nest more deeply in the syntax tree than its estimate.
    fn nested<T>(&mut self, node: NodeRef, lower: impl FnOnce(&mut Self) -> T) -> Option<T> {
        if self.depth >= MAX_NESTING_DEPTH {
            if !self.reported_too_deep {
                self.reported_too_deep = true;
                self.diags.push(
                    Diagnostic::error()
                        .with_message("source code is nested too deeply")
                        .with_highlights([Highlight::primary(self.frag(node), "")])
                        .with_notes([format!(
                            "the wright parser supports up to {MAX_NESTING_DEPTH} levels of nesting"
                        )]),
                );
            }

            return None;
        }

        self.depth += 1;
        let result = lower(self);
        self.depth -= 1;
        Some(result)
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Diagnostics helpers
    // -----------------------------------------------------------------------------------------------------------------

    /// Emit an error with a single primary highlight.
    fn error(&mut self, message: impl Into<String>, at: Fragment, label: impl Into<String>) {
        self.diags.push(
            Diagnostic::error()
                .with_message(message)
                .with_highlights([Highlight::primary(at, label)]),
        );
    }

    /// Check for duplicate names in a list, emitting an error for every repeat.
    fn check_duplicates<'a>(
        &mut self,
        what: &str,
        names: impl IntoIterator<Item = &'a Identifier>,
    ) {
        let mut seen: HashMap<&str, &Identifier> = HashMap::new();

        for name in names {
            if name.is_missing() {
                continue;
            }

            if let Some(first) = seen.get(name.as_str()) {
                self.diags.push(
                    Diagnostic::error()
                        .with_message(format!(
                            "{what} `{}` is declared more than once",
                            name.as_str()
                        ))
                        .with_highlights([
                            Highlight::primary(name.fragment.clone(), "redeclared here"),
                            Highlight::secondary(first.fragment.clone(), "first declared here"),
                        ]),
                );
            } else {
                seen.insert(name.as_str(), name);
            }
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Items
    // -----------------------------------------------------------------------------------------------------------------

    /// Lower the root of a tree parsed from a whole source file.
    pub(crate) fn lower_source_file(&mut self) -> SourceFile {
        let root = SyntaxTree::ROOT;
        let (docs, items) = self.lower_item_list(root, true);

        SourceFile {
            // The root covers the whole source (the root node's span would exclude leading/trailing trivia).
            matching_source: self.tree.source().clone().as_fragment(),
            docs,
            items,
        }
    }

    /// Lower the root of a tree parsed from the expression entry point.
    pub(crate) fn lower_entry_expr(&mut self) -> Expr {
        self.expr_kid(SyntaxTree::ROOT)
    }

    /// Lower the root of a tree parsed from the type signature entry point.
    pub(crate) fn lower_entry_ty(&mut self) -> Type {
        self.ty_kid_or_error(SyntaxTree::ROOT)
    }

    /// Lower all the items that are direct children of a node, attaching outer doc comments to the items that
    /// follow them. Returns the inner doc comments found before the first item (if allowed) and the items.
    fn lower_item_list(
        &mut self,
        node: NodeRef,
        allow_inner_docs: bool,
    ) -> (Vec<DocComment>, Vec<Item>) {
        let mut inner_docs = Vec::new();
        let mut pending_docs: Vec<DocComment> = Vec::new();
        let mut items = Vec::new();

        for child in self.tree.children(node).collect::<Vec<_>>() {
            match self.tree.get(child) {
                Node::Token(token, _) if token.is_outer_doc_comment() => {
                    pending_docs.push(DocComment::from_fragment(self.frag(child)));
                }

                Node::Token(token, _) if token.is_inner_doc_comment() => {
                    if allow_inner_docs && items.is_empty() && pending_docs.is_empty() {
                        inner_docs.push(DocComment::from_fragment(self.frag(child)));
                    } else {
                        self.diags.push(
                            Diagnostic::error()
                                .with_message("inner doc comment is not at the start of a file or module")
                                .with_highlights([Highlight::primary(self.frag(child), "")])
                                .with_notes([
                                    "inner doc comments (`//!` and `/*! */`) document the file or module they're in",
                                    "use an outer doc comment (`///` or `/** */`) to document the following item",
                                ]),
                        );
                    }
                }

                Node::Rule(rule, _) if is_item_rule(rule) => {
                    let docs = std::mem::take(&mut pending_docs);
                    items.push(self.lower_item(child, rule, docs));
                }

                _ => {}
            }
        }

        // Any doc comments left over at the end of the list don't document anything.
        for doc in pending_docs {
            self.diags.push(
                Diagnostic::warning()
                    .with_message("doc comment is not followed by an item")
                    .with_highlights([Highlight::primary(
                        doc.matching_source,
                        "this documents nothing",
                    )])
                    .with_notes(["use a regular comment (`//` or `/* */`) instead"]),
            );
        }

        (inner_docs, items)
    }

    /// Lower a declaration node.
    fn lower_item(&mut self, node: NodeRef, rule: Rule, docs: Vec<DocComment>) -> Item {
        let visibility = match self.find_rule(node, Rule::Visibility) {
            Some(vis) => Visibility::Public(self.frag(vis)),
            None => Visibility::Private,
        };

        let kind = match rule {
            Rule::UseDecl => ItemKind::Import(self.lower_import(node)),
            Rule::ConstDecl => ItemKind::Const(self.lower_const(node)),
            Rule::TypeAliasDecl => ItemKind::TypeAlias(self.lower_type_alias(node)),
            Rule::FuncDecl => ItemKind::Function(self.lower_function(node)),
            Rule::RecordDecl => ItemKind::Record(self.lower_record(node)),
            Rule::EnumDecl => ItemKind::Enum(self.lower_enum(node)),
            Rule::UnionDecl => ItemKind::Union(self.lower_union(node)),
            Rule::ImplDecl => ItemKind::Impl(self.lower_impl(node)),
            Rule::ModDecl => ItemKind::Module(self.lower_module(node)),
            _ => unreachable!("lower_item is only called on item rules"),
        };

        Item {
            docs,
            visibility,
            kind,
        }
    }

    /// Lower the generic parameters of a declaration (if any).
    fn lower_generic_params(&mut self, node: NodeRef) -> Vec<Identifier> {
        let Some(params) = self.find_rule(node, Rule::GenericParams) else {
            return Vec::new();
        };

        let generics: Vec<Identifier> = self
            .tree
            .children(params)
            .filter(|child| self.tree.token(*child) == Some(TokenTy::Identifier))
            .map(|child| Identifier {
                fragment: self.frag(child),
            })
            .collect();

        self.check_duplicates("generic parameter", &generics);
        generics
    }

    fn lower_import(&mut self, node: NodeRef) -> ImportDecl {
        let imported_item = match self.find_rule(node, Rule::Path) {
            Some(path) => self.lower_path(path),
            None => self.missing_path(node),
        };

        // The only identifier directly in the declaration is the one after `as`.
        let imported_as = self
            .find_token(node, TokenTy::KwAs)
            .map(|_| self.ident_kid(node));

        ImportDecl {
            matching_source: self.frag(node),
            imported_item,
            imported_as,
        }
    }

    fn lower_const(&mut self, node: NodeRef) -> ConstDecl {
        ConstDecl {
            matching_source: self.frag(node),
            name: self.ident_kid(node),
            ty: self.ty_kid(node).map(|ty| self.lower_ty(ty)),
            value: self.expr_kid(node),
        }
    }

    fn lower_type_alias(&mut self, node: NodeRef) -> TypeAlias {
        TypeAlias {
            matching_source: self.frag(node),
            new_type_name: self.ident_kid(node),
            generics: self.lower_generic_params(node),
            target_type: self.ty_kid(node).map(|ty| self.lower_ty(ty)),
        }
    }

    fn lower_function(&mut self, node: NodeRef) -> FunctionDecl {
        // Modifiers.
        let mut modifiers: Vec<FunctionModifier> = Vec::new();

        for modifier in self.find_rules(node, Rule::FuncModifier) {
            let kind = match self
                .kids(modifier)
                .first()
                .and_then(|t| self.tree.token(*t))
            {
                Some(TokenTy::KwPure) => FunctionModifierKind::Pure,
                Some(TokenTy::KwUnsafe) => FunctionModifierKind::Unsafe,
                Some(TokenTy::KwNaked) => FunctionModifierKind::Naked,
                _ => continue,
            };

            let modifier = FunctionModifier {
                matching_source: self.frag(modifier),
                kind,
            };

            if let Some(first) = modifiers.iter().find(|m| m.kind == kind) {
                self.diags.push(
                    Diagnostic::error()
                        .with_message(format!("duplicate `{}` modifier", kind.keyword()))
                        .with_highlights([
                            Highlight::primary(modifier.matching_source.clone(), "repeated here"),
                            Highlight::secondary(first.matching_source.clone(), "first used here"),
                        ]),
                );
            } else {
                modifiers.push(modifier);
            }
        }

        // Parameters.
        let params: Vec<Param> = match self.find_rule(node, Rule::ParamList) {
            Some(list) => self
                .find_rules(list, Rule::Param)
                .into_iter()
                .map(|param| Param {
                    matching_source: self.frag(param),
                    name: self.ident_kid(param),
                    ty: self.ty_kid_or_error(param),
                })
                .collect(),
            None => Vec::new(),
        };

        self.check_duplicates("parameter", params.iter().map(|p| &p.name));

        let return_ty = self
            .find_rule(node, Rule::ReturnTy)
            .map(|ret| self.ty_kid_or_error(ret));

        let body = self
            .find_rule(node, Rule::Block)
            .map(|block| self.lower_block(block));

        FunctionDecl {
            matching_source: self.frag(node),
            modifiers,
            name: self.ident_kid(node),
            generics: self.lower_generic_params(node),
            params,
            return_ty,
            body,
        }
    }

    fn lower_record(&mut self, node: NodeRef) -> RecordDecl {
        let fields: Vec<RecordField> = self
            .find_rules(node, Rule::RecordField)
            .into_iter()
            .map(|field| RecordField {
                matching_source: self.frag(field),
                visibility: match self.find_rule(field, Rule::Visibility) {
                    Some(vis) => Visibility::Public(self.frag(vis)),
                    None => Visibility::Private,
                },
                name: self.ident_kid(field),
                ty: self.ty_kid_or_error(field),
            })
            .collect();

        self.check_duplicates("field", fields.iter().map(|f| &f.name));

        RecordDecl {
            matching_source: self.frag(node),
            name: self.ident_kid(node),
            generics: self.lower_generic_params(node),
            fields,
        }
    }

    fn lower_enum(&mut self, node: NodeRef) -> EnumDecl {
        let variants: Vec<EnumVariant> = self
            .find_rules(node, Rule::EnumVariant)
            .into_iter()
            .map(|variant| EnumVariant {
                matching_source: self.frag(variant),
                name: self.ident_kid(variant),
                discriminant: self
                    .find_token(variant, TokenTy::Eq)
                    .map(|_| self.expr_kid(variant)),
            })
            .collect();

        self.check_duplicates("variant", variants.iter().map(|v| &v.name));

        EnumDecl {
            matching_source: self.frag(node),
            name: self.ident_kid(node),
            variants,
        }
    }

    fn lower_union(&mut self, node: NodeRef) -> UnionDecl {
        let variants: Vec<UnionVariant> = self
            .find_rules(node, Rule::UnionVariant)
            .into_iter()
            .map(|variant| UnionVariant {
                matching_source: self.frag(variant),
                name: self.ident_kid(variant),
                ty: self
                    .find_token(variant, TokenTy::Colon)
                    .map(|_| self.ty_kid_or_error(variant)),
            })
            .collect();

        self.check_duplicates("variant", variants.iter().map(|v| &v.name));

        UnionDecl {
            matching_source: self.frag(node),
            name: self.ident_kid(node),
            generics: self.lower_generic_params(node),
            variants,
        }
    }

    fn lower_impl(&mut self, node: NodeRef) -> ImplDecl {
        let generics = self.lower_generic_params(node);
        let target = self.ty_kid_or_error(node);
        let (_, items) = self.lower_item_list(node, false);

        for item in &items {
            if !matches!(
                item.kind,
                ItemKind::Function(_) | ItemKind::Const(_) | ItemKind::TypeAlias(_)
            ) {
                self.diags.push(
                    Diagnostic::error()
                        .with_message(format!(
                            "{} declarations are not allowed in impl blocks",
                            item.kind.describe()
                        ))
                        .with_highlights([Highlight::primary(item.matching_source().clone(), "")])
                        .with_notes([
                            "impl blocks may only contain functions, constants, and type aliases",
                        ]),
                );
            }
        }

        ImplDecl {
            matching_source: self.frag(node),
            generics,
            target,
            items,
        }
    }

    fn lower_module(&mut self, node: NodeRef) -> ModuleDecl {
        let name = self.ident_kid(node);

        let (inner_docs, items) = if self.find_token(node, TokenTy::LeftCurly).is_some() {
            let (inner_docs, items) = self.lower_item_list(node, true);
            (inner_docs, Some(items))
        } else {
            (Vec::new(), None)
        };

        ModuleDecl {
            matching_source: self.frag(node),
            name,
            inner_docs,
            items,
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Paths and types
    // -----------------------------------------------------------------------------------------------------------------

    /// Lower a [Rule::Path] node.
    fn lower_path(&mut self, node: NodeRef) -> Path {
        let mut identifiers = self
            .tree
            .children(node)
            .filter(|child| self.tree.token(*child) == Some(TokenTy::Identifier))
            .map(|child| Identifier {
                fragment: self.frag(child),
            });

        let head = identifiers.next().unwrap_or_else(|| Identifier {
            fragment: self.missing_at(node),
        });

        Path {
            full_path: self.frag(node),
            head,
            tail: identifiers.collect(),
        }
    }

    /// Make a path with a single missing identifier at the end of a node.
    fn missing_path(&self, node: NodeRef) -> Path {
        let fragment = self.missing_at(node);

        Path {
            full_path: fragment.clone(),
            head: Identifier { fragment },
            tail: Vec::new(),
        }
    }

    /// Lower the first type signature child of a node, or produce a [Type::Error] if there isn't one.
    fn ty_kid_or_error(&mut self, node: NodeRef) -> Type {
        match self.ty_kid(node) {
            Some(ty) => self.lower_ty(ty),
            None => Type::Error(self.error_location(node)),
        }
    }

    /// Lower a type signature node.
    fn lower_ty(&mut self, node: NodeRef) -> Type {
        self.nested(node, |this| this.lower_ty_inner(node))
            .unwrap_or_else(|| Type::Error(self.frag(node)))
    }

    /// See [Lowerer::lower_ty].
    fn lower_ty_inner(&mut self, node: NodeRef) -> Type {
        let matching_source = self.frag(node);

        match self.tree.rule(node) {
            Some(Rule::Ty) => self.ty_kid_or_error(node),

            Some(Rule::PrimitiveTy) => {
                use AtomicTyVariant::*;

                let variant = match self.kids(node).first().and_then(|t| self.tree.token(*t)) {
                    Some(TokenTy::KwBool) => Bool,
                    Some(TokenTy::KwChar) => Char,
                    Some(TokenTy::KwU8) => U8,
                    Some(TokenTy::KwI8) => I8,
                    Some(TokenTy::KwU16) => U16,
                    Some(TokenTy::KwI16) => I16,
                    Some(TokenTy::KwU32) => U32,
                    Some(TokenTy::KwI32) => I32,
                    Some(TokenTy::KwU64) => U64,
                    Some(TokenTy::KwI64) => I64,
                    Some(TokenTy::KwF32) => F32,
                    Some(TokenTy::KwF64) => F64,
                    _ => return Type::Error(matching_source),
                };

                Type::Atomic(AtomicTy {
                    variant,
                    matching_source,
                })
            }

            Some(Rule::ReferenceTy) => Type::Reference(ReferenceTy {
                target_ty: Box::new(self.ty_kid_or_error(node)),
                matching_source,
            }),

            Some(Rule::NamedTy) => {
                let name = match self.find_rule(node, Rule::Path) {
                    Some(path) => self.lower_path(path),
                    None => self.missing_path(node),
                };

                let generic_tys = match self.find_rule(node, Rule::GenericArgs) {
                    // The grammar requires at least one generic argument, so if there are none the parser recovered
                    // from an error.
                    Some(args) => match self.lower_ty_list(args) {
                        tys if tys.is_empty() => vec![Type::Error(self.error_location(args))],
                        tys => tys,
                    },
                    None => Vec::new(),
                };

                Type::Named(NamedTy {
                    matching_source,
                    name,
                    generic_tys,
                })
            }

            Some(Rule::ArrayTy) => Type::Array(ArrayTy {
                element_ty: Box::new(self.ty_kid_or_error(node)),
                length: self
                    .find_token(node, TokenTy::Semi)
                    .map(|_| Box::new(self.expr_kid(node))),
                matching_source,
            }),

            Some(Rule::FuncTy) => Type::Function(FunctionTy {
                param_tys: self.lower_ty_list(node),
                return_ty: self
                    .find_rule(node, Rule::ReturnTy)
                    .map(|ret| Box::new(self.ty_kid_or_error(ret))),
                matching_source,
            }),

            _ => Type::Error(matching_source),
        }
    }

    /// Lower all the type signature children of a node.
    fn lower_ty_list(&mut self, node: NodeRef) -> Vec<Type> {
        let tys: Vec<NodeRef> = self
            .tree
            .children(node)
            .filter(|child| self.tree.rule(*child).is_some_and(is_ty_rule))
            .collect();

        tys.into_iter().map(|ty| self.lower_ty(ty)).collect()
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Statements
    // -----------------------------------------------------------------------------------------------------------------

    /// Lower a [Rule::Block] node.
    fn lower_block(&mut self, node: NodeRef) -> Block {
        self.nested(node, |this| this.lower_block_inner(node))
            .unwrap_or_else(|| Block {
                matching_source: self.frag(node),
                stmts: Vec::new(),
                tail: None,
            })
    }

    /// See [Lowerer::lower_block].
    fn lower_block_inner(&mut self, node: NodeRef) -> Block {
        let stmt_nodes: Vec<NodeRef> = self
            .tree
            .children(node)
            .filter(|child| self.tree.rule(*child).is_some_and(is_stmt_rule))
            .collect();

        let mut stmts = Vec::with_capacity(stmt_nodes.len());
        let mut tail = None;
        let count = stmt_nodes.len();

        for (index, stmt) in stmt_nodes.into_iter().enumerate() {
            let is_last = index + 1 == count;
            let matching_source = self.frag(stmt);

            let kind = match self.tree.rule(stmt) {
                Some(Rule::LetStmt) => StmtKind::Let(self.lower_let(stmt)),

                Some(Rule::ReturnStmt) => StmtKind::Return(
                    self.expr_kids(stmt)
                        .first()
                        .map(|expr| self.lower_expr(*expr)),
                ),

                Some(Rule::BreakStmt) => StmtKind::Break,
                Some(Rule::ContinueStmt) => StmtKind::Continue,

                Some(Rule::AssignStmt) => {
                    let assign = self.lower_assign(stmt);

                    if !is_last && self.find_token(stmt, TokenTy::Semi).is_none() {
                        self.missing_semicolon(&assign.value, "assignment");
                    }

                    StmtKind::Assign(assign)
                }

                Some(Rule::ExprStmt) => {
                    let expr = self.expr_kid(stmt);
                    let has_semi = self.find_token(stmt, TokenTy::Semi).is_some();

                    if !has_semi && is_last {
                        tail = Some(Box::new(expr));
                        continue;
                    }

                    if !has_semi && !expr.is_block_like() {
                        self.missing_semicolon(&expr, "expression");
                    }

                    StmtKind::Expr(expr)
                }

                _ => unreachable!("only statement rules are lowered as statements"),
            };

            stmts.push(Stmt {
                matching_source,
                kind,
            });
        }

        Block {
            matching_source: self.frag(node),
            stmts,
            tail,
        }
    }

    /// Report a missing semicolon after a statement ending with the given expression.
    fn missing_semicolon(&mut self, last: &Expr, what: &str) {
        // Don't pile errors on top of errors.
        if last.is_error() {
            return;
        }

        let end = last.matching_source.range.end;
        let at = Fragment {
            source: last.matching_source.source.clone(),
            range: end..end,
        };

        self.diags.push(
            Diagnostic::error()
                .with_message(format!("expected `;` after {what}"))
                .with_highlights([Highlight::primary(at, "add a `;` here")])
                .with_notes([
                    "only the last expression in a block can be written without a semicolon",
                ]),
        );
    }

    fn lower_let(&mut self, node: NodeRef) -> LetStmt {
        let mutable = self.find_token(node, TokenTy::KwVar).is_some();

        let binding = match self.find_token(node, TokenTy::Underscore) {
            Some(underscore) => Binding::Wildcard(self.frag(underscore)),
            None => Binding::Named(self.ident_kid(node)),
        };

        LetStmt {
            mutable,
            binding,
            ty: self.ty_kid(node).map(|ty| self.lower_ty(ty)),
            value: self
                .find_token(node, TokenTy::Eq)
                .map(|_| self.expr_kid(node)),
        }
    }

    fn lower_assign(&mut self, node: NodeRef) -> AssignStmt {
        let exprs = self.expr_kids(node);
        let target = exprs
            .first()
            .map(|e| self.lower_expr(*e))
            .unwrap_or_else(|| self.error_expr(node));
        let value = exprs
            .get(1)
            .map(|e| self.lower_expr(*e))
            .unwrap_or_else(|| self.error_expr(node));

        let op_node = self.find_rule(node, Rule::AssignOp);
        let op_token =
            op_node.and_then(|op| self.kids(op).first().and_then(|t| self.tree.token(*t)));

        let op = match op_token {
            Some(TokenTy::PlusEq) => Some(BinaryOperation::Add),
            Some(TokenTy::MinusEq) => Some(BinaryOperation::Subtract),
            Some(TokenTy::StarEq) => Some(BinaryOperation::Multiply),
            Some(TokenTy::DivEq) => Some(BinaryOperation::Divide),
            Some(TokenTy::ModEq) => Some(BinaryOperation::Remainder),
            Some(TokenTy::XorEq) => Some(BinaryOperation::BitwiseXor),
            Some(TokenTy::AndEq) => Some(BinaryOperation::BitwiseAnd),
            Some(TokenTy::OrEq) => Some(BinaryOperation::BitwiseOr),
            Some(TokenTy::LtLtEq) => Some(BinaryOperation::ShiftLeft),
            Some(TokenTy::GtGtEq) => Some(BinaryOperation::ShiftRight),
            _ => None,
        };

        let op_source = op_node
            .map(|op| self.frag(op))
            .unwrap_or_else(|| self.missing_at(node));

        if !target.is_place() {
            self.diags.push(
                Diagnostic::error()
                    .with_message("invalid assignment target")
                    .with_highlights([Highlight::primary(
                        target.matching_source.clone(),
                        "cannot assign to this expression",
                    )])
                    .with_notes([
                        "only variables, fields, index expressions, and dereferences can be assigned to",
                    ]),
            );
        }

        AssignStmt {
            target,
            op,
            op_source,
            value,
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Expressions
    // -----------------------------------------------------------------------------------------------------------------

    /// Make an [ExprKind::Error] located at the error inside a node (or where the expression was expected).
    fn error_expr(&self, node: NodeRef) -> Expr {
        Expr {
            matching_source: self.error_location(node),
            kind: ExprKind::Error,
        }
    }

    /// Lower the first expression child of a node, or produce an [ExprKind::Error] if there isn't one.
    fn expr_kid(&mut self, node: NodeRef) -> Expr {
        match self.expr_kids(node).first() {
            Some(expr) => self.lower_expr(*expr),
            None => self.error_expr(node),
        }
    }

    /// Lower the `n`th expression child of a node, or produce an [ExprKind::Error] if there isn't one.
    fn nth_expr_kid(&mut self, node: NodeRef, n: usize) -> Expr {
        match self.expr_kids(node).get(n) {
            Some(expr) => self.lower_expr(*expr),
            None => self.error_expr(node),
        }
    }

    /// Lower the first [Rule::Block] child of a node at or after the `n`th expression child.
    fn block_kid(&mut self, node: NodeRef, n: usize) -> Block {
        let block = self
            .expr_kids(node)
            .into_iter()
            .skip(n)
            .find(|kid| self.tree.rule(*kid) == Some(Rule::Block));

        match block {
            Some(block) => self.lower_block(block),
            None => Block {
                matching_source: self.error_location(node),
                stmts: Vec::new(),
                tail: None,
            },
        }
    }

    /// Get the token type of the first non-trivia token child of a node, and its fragment.
    fn op_token(&self, node: NodeRef) -> Option<(TokenTy, Fragment)> {
        self.kids(node)
            .into_iter()
            .find_map(|kid| self.tree.token(kid).map(|token| (token, self.frag(kid))))
    }

    /// Lower an expression node.
    fn lower_expr(&mut self, node: NodeRef) -> Expr {
        self.nested(node, |this| this.lower_expr_inner(node))
            .unwrap_or_else(|| Expr {
                matching_source: self.frag(node),
                kind: ExprKind::Error,
            })
    }

    /// See [Lowerer::lower_expr].
    fn lower_expr_inner(&mut self, node: NodeRef) -> Expr {
        let matching_source = self.frag(node);

        let kind = match self.tree.rule(node) {
            Some(Rule::Literal) => self.lower_literal(node),

            Some(Rule::PathExpr) => match self.find_rule(node, Rule::Path) {
                Some(path) => ExprKind::Path(self.lower_path(path)),
                None => ExprKind::Error,
            },

            Some(Rule::RecordExpr) => ExprKind::Record(self.lower_record_literal(node)),

            Some(Rule::ParenExpr) => ExprKind::Paren(Box::new(self.expr_kid(node))),

            Some(Rule::ArrayExpr) => {
                if self.find_token(node, TokenTy::Semi).is_some() {
                    ExprKind::Array(ArrayLiteral::Repeat {
                        value: Box::new(self.nth_expr_kid(node, 0)),
                        count: Box::new(self.nth_expr_kid(node, 1)),
                    })
                } else {
                    let elements: Vec<NodeRef> = self.expr_kids(node);
                    ExprKind::Array(ArrayLiteral::List(
                        elements.into_iter().map(|e| self.lower_expr(e)).collect(),
                    ))
                }
            }

            Some(Rule::Block) => ExprKind::Block(self.lower_block(node)),

            Some(Rule::IfExpr) => ExprKind::If(IfExpr {
                condition: Box::new(self.nth_expr_kid(node, 0)),
                then_block: self.block_kid(node, 1),
                else_branch: self.find_rule(node, Rule::ElseBranch).map(|branch| {
                    let expr = self.expr_kid(branch);
                    Box::new(expr)
                }),
            }),

            Some(Rule::WhileExpr) => ExprKind::While(WhileExpr {
                condition: Box::new(self.nth_expr_kid(node, 0)),
                body: self.block_kid(node, 1),
            }),

            Some(Rule::LoopExpr) => ExprKind::Loop(LoopExpr {
                body: self.block_kid(node, 0),
            }),

            Some(Rule::ForExpr) => ExprKind::For(ForExpr {
                binding: match self.find_token(node, TokenTy::Underscore) {
                    Some(underscore) => Binding::Wildcard(self.frag(underscore)),
                    None => Binding::Named(self.ident_kid(node)),
                },
                iterable: Box::new(self.nth_expr_kid(node, 0)),
                body: self.block_kid(node, 1),
            }),

            Some(Rule::CallExpr) => {
                let callee = Box::new(self.expr_kid(node));
                let args = match self.find_rule(node, Rule::ArgList) {
                    Some(list) => {
                        let args = self.expr_kids(list);
                        args.into_iter().map(|arg| self.lower_expr(arg)).collect()
                    }
                    None => Vec::new(),
                };

                ExprKind::Call(CallExpr { callee, args })
            }

            Some(Rule::IndexExpr) => ExprKind::Index(IndexExpr {
                base: Box::new(self.nth_expr_kid(node, 0)),
                index: Box::new(self.nth_expr_kid(node, 1)),
            }),

            Some(Rule::FieldExpr) => ExprKind::Field(FieldExpr {
                base: Box::new(self.expr_kid(node)),
                field: self.ident_kid(node),
            }),

            Some(Rule::UnaryExpr) => match self.op_token(node) {
                Some((token, op_source)) => {
                    let op = match token {
                        TokenTy::At => UnaryOperation::Reference,
                        TokenTy::Star => UnaryOperation::Dereference,
                        TokenTy::Minus => UnaryOperation::Negate,
                        TokenTy::Bang => UnaryOperation::BooleanNot,
                        _ => UnaryOperation::BitwiseNot,
                    };

                    ExprKind::Unary(UnaryExpr {
                        op,
                        op_source,
                        operand: Box::new(self.expr_kid(node)),
                    })
                }
                None => ExprKind::Error,
            },

            Some(Rule::BinaryExpr) => self.lower_binary(node),

            Some(Rule::CastExpr) => ExprKind::Cast(CastExpr {
                expr: Box::new(self.expr_kid(node)),
                ty: self.ty_kid_or_error(node),
            }),

            Some(Rule::RangeExpr) => {
                let start = self.nth_expr_kid(node, 0);
                let end = self.nth_expr_kid(node, 1);
                let inclusive = self.find_token(node, TokenTy::DotDotEq).is_some();

                if matches!(start.kind, ExprKind::Range(_)) {
                    self.error(
                        "ranges cannot be chained",
                        matching_source.clone(),
                        "this range has another range as its start",
                    );
                }

                ExprKind::Range(RangeExpr {
                    start: Box::new(start),
                    end: Box::new(end),
                    inclusive,
                })
            }

            // A bare `expr` node only shows up when the parser failed to parse an expression.
            Some(Rule::Expr) => match self.expr_kids(node).first() {
                Some(inner) => return self.lower_expr(*inner),
                None => ExprKind::Error,
            },

            _ => ExprKind::Error,
        };

        Expr {
            matching_source,
            kind,
        }
    }

    fn lower_binary(&mut self, node: NodeRef) -> ExprKind {
        let lhs = self.nth_expr_kid(node, 0);
        let rhs = self.nth_expr_kid(node, 1);

        let Some((token, op_source)) = self.op_token(node) else {
            return ExprKind::Error;
        };

        use BinaryOperation::*;

        let op = match token {
            TokenTy::Star => Multiply,
            TokenTy::Div => Divide,
            TokenTy::Mod => Remainder,
            TokenTy::Plus => Add,
            TokenTy::Minus => Subtract,
            TokenTy::LtLt => ShiftLeft,
            TokenTy::GtGt => ShiftRight,
            TokenTy::And => BitwiseAnd,
            TokenTy::Xor => BitwiseXor,
            TokenTy::Or => BitwiseOr,
            TokenTy::EqEq => Equal,
            TokenTy::BangEq => NotEqual,
            TokenTy::Lt => Less,
            TokenTy::LtEq => LessOrEqual,
            TokenTy::Gt => Greater,
            TokenTy::GtEq => GreaterOrEqual,
            TokenTy::AndAnd => BooleanAnd,
            TokenTy::OrOr => BooleanOr,
            _ => return ExprKind::Error,
        };

        // Comparisons are parsed as left associative, so a chain like `a < b < c` shows up as a comparison with
        // another comparison on its left.
        if op.is_comparison()
            && let ExprKind::Binary(inner) = &lhs.kind
            && inner.op.is_comparison()
        {
            self.diags.push(
                Diagnostic::error()
                    .with_message("comparison operators cannot be chained")
                    .with_highlights([
                        Highlight::primary(op_source.clone(), ""),
                        Highlight::secondary(inner.op_source.clone(), ""),
                    ])
                    .with_notes([
                        "split the comparison into two and combine them with `&&`, such as `a < b && b < c`",
                        "or use parentheses to make the order explicit, such as `(a == b) == c`",
                    ]),
            );
        }

        ExprKind::Binary(BinaryExpr {
            op,
            op_source,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        })
    }

    fn lower_record_literal(&mut self, node: NodeRef) -> RecordLiteral {
        let name = match self.find_rule(node, Rule::Path) {
            Some(path) => self.lower_path(path),
            None => self.missing_path(node),
        };

        let fields: Vec<FieldInit> = match self.find_rule(node, Rule::RecordLitFields) {
            Some(list) => self
                .find_rules(list, Rule::FieldInit)
                .into_iter()
                .map(|init| {
                    let name = self.ident_kid(init);

                    if self.find_token(init, TokenTy::Colon).is_some() {
                        FieldInit {
                            matching_source: self.frag(init),
                            value: self.expr_kid(init),
                            name,
                            shorthand: false,
                        }
                    } else {
                        // `Point { x }` is shorthand for `Point { x: x }`.
                        FieldInit {
                            matching_source: self.frag(init),
                            value: Expr {
                                matching_source: name.fragment.clone(),
                                kind: ExprKind::Path(Path {
                                    full_path: name.fragment.clone(),
                                    head: name.clone(),
                                    tail: Vec::new(),
                                }),
                            },
                            name,
                            shorthand: true,
                        }
                    }
                })
                .collect(),
            None => Vec::new(),
        };

        self.check_duplicates("field initializer", fields.iter().map(|f| &f.name));

        RecordLiteral { name, fields }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Literals
    // -----------------------------------------------------------------------------------------------------------------

    fn lower_literal(&mut self, node: NodeRef) -> ExprKind {
        let Some((token, fragment)) = self.op_token(node) else {
            return ExprKind::Error;
        };

        let literal = match token {
            TokenTy::KwTrue | TokenTy::KwFalse => Literal::Boolean(BooleanLiteral {
                value: token == TokenTy::KwTrue,
                fragment,
            }),

            TokenTy::IntegerLiteral => Literal::Integer(IntegerLiteral {
                value: parse_integer(fragment.as_str()),
                fragment,
            }),

            TokenTy::FloatLiteral => {
                let value: f64 = fragment
                    .as_str()
                    .replace('_', "")
                    .parse()
                    .unwrap_or(f64::NAN);

                if value.is_infinite() {
                    self.error(
                        "float literal is out of range",
                        fragment.clone(),
                        "this is too large to be represented as a float",
                    );
                }

                Literal::Float(FloatLiteral { fragment, value })
            }

            TokenTy::StringLiteral => Literal::String(StringLiteral {
                value: self.unescape(&fragment, '"'),
                fragment,
            }),

            TokenTy::FormatStringLiteral => Literal::FormatString(FormatStringLiteral {
                value: self.unescape(&fragment, '`'),
                fragment,
            }),

            TokenTy::CharLiteral => {
                let content = self.unescape(&fragment, '\'');
                let mut chars = content.chars();

                let value = match (chars.next(), chars.next()) {
                    (Some(c), None) => c,

                    (None, _) => {
                        self.error(
                            "empty character literal",
                            fragment.clone(),
                            "this has no character in it",
                        );
                        char::REPLACEMENT_CHARACTER
                    }

                    (Some(c), Some(_)) => {
                        self.diags.push(
                            Diagnostic::error()
                                .with_message("character literal may only contain one character")
                                .with_highlights([Highlight::primary(fragment.clone(), "")])
                                .with_notes([
                                    "use a string literal (\"...\") for multiple characters",
                                ]),
                        );
                        c
                    }
                };

                Literal::Char(CharLiteral { fragment, value })
            }

            _ => return ExprKind::Error,
        };

        ExprKind::Literal(literal)
    }

    /// Process the escape sequences in a quoted literal (including its quotes), reporting any invalid ones.
    ///
    /// Supported escapes are `\n`, `\r`, `\t`, `\0`, `\\`, `\'`, `\"`, `` \` ``, `\xNN` (ASCII only), and
    /// `\u{NNNN}` (1 to 6 hex digits, any unicode scalar value).
    fn unescape(&mut self, fragment: &Fragment, quote: char) -> String {
        let text = fragment.as_str();
        // Skip the opening quote (always a single byte).
        let body = &text[1..];
        let base = fragment.range.start + 1;

        let mut value = String::with_capacity(body.len());
        let mut chars = body.char_indices().peekable();

        let sub_fragment = |start: usize, end: usize| Fragment {
            source: fragment.source.clone(),
            range: (base + start)..(base + end),
        };

        while let Some((index, c)) = chars.next() {
            if c == quote {
                // The closing quote -- the lexer guarantees nothing follows it in this token.
                break;
            }

            if c != '\\' {
                value.push(c);
                continue;
            }

            let Some((escape_index, escape)) = chars.next() else {
                // A trailing backslash in an unterminated literal. The lexer already reported this literal.
                break;
            };

            let escape_end = escape_index + escape.len_utf8();

            match escape {
                'n' => value.push('\n'),
                'r' => value.push('\r'),
                't' => value.push('\t'),
                '0' => value.push('\0'),
                '\\' | '\'' | '"' | '`' => value.push(escape),

                'x' => {
                    let mut digits = String::new();

                    while digits.len() < 2 {
                        match chars.peek() {
                            Some((_, d)) if d.is_ascii_hexdigit() => {
                                digits.push(*d);
                                chars.next();
                            }
                            _ => break,
                        }
                    }

                    let end = escape_end + digits.len();

                    match u8::from_str_radix(&digits, 16) {
                        Ok(byte) if digits.len() == 2 && byte.is_ascii() => {
                            value.push(byte as char)
                        }

                        Ok(_) if digits.len() == 2 => self.error(
                            "out of range hex escape",
                            sub_fragment(index, end),
                            "must be at most `\\x7F`",
                        ),

                        _ => self.error(
                            "invalid hex escape",
                            sub_fragment(index, end),
                            "hex escapes need exactly two hex digits, such as `\\x41`",
                        ),
                    }
                }

                'u' => {
                    let mut end = escape_end;

                    if chars.peek().map(|(_, c)| *c) != Some('{') {
                        self.error(
                            "invalid unicode escape",
                            sub_fragment(index, end),
                            "unicode escapes look like `\\u{1F600}`",
                        );
                        continue;
                    }

                    chars.next();
                    end += 1;

                    let mut digits = String::new();
                    let mut closed = false;

                    while let Some((i, d)) = chars.peek().copied() {
                        if d == '}' {
                            chars.next();
                            end = i + 1;
                            closed = true;
                            break;
                        }

                        if !d.is_ascii_hexdigit() {
                            break;
                        }

                        digits.push(d);
                        chars.next();
                        end = i + 1;
                    }

                    let escape_fragment = sub_fragment(index, end);

                    if !closed || digits.is_empty() || digits.len() > 6 {
                        self.error(
                            "invalid unicode escape",
                            escape_fragment,
                            "unicode escapes need 1 to 6 hex digits in braces, such as `\\u{1F600}`",
                        );
                        continue;
                    }

                    match u32::from_str_radix(&digits, 16)
                        .ok()
                        .and_then(char::from_u32)
                    {
                        Some(c) => value.push(c),
                        None => self.error(
                            "invalid unicode escape",
                            escape_fragment,
                            "this is not a valid unicode scalar value",
                        ),
                    }
                }

                other => {
                    self.diags.push(
                        Diagnostic::error()
                            .with_message(format!("unknown character escape `\\{}`", other.escape_default()))
                            .with_highlights([Highlight::primary(sub_fragment(index, escape_end), "")])
                            .with_notes([
                                "valid escapes are `\\n`, `\\r`, `\\t`, `\\0`, `\\\\`, `\\'`, `\\\"`, `\\``, \
                                 `\\xNN`, and `\\u{NNNN}`",
                            ]),
                    );
                }
            }
        }

        value
    }
}

/// Parse the value of an integer literal token. The lexer guarantees the format is valid (an optional radix prefix
/// followed by at least one digit, with underscores allowed after the first digit).
fn parse_integer(text: &str) -> BigUint {
    let (radix, digits) = match text.as_bytes() {
        [b'0', b'x' | b'X', ..] => (16, &text[2..]),
        [b'0', b'b' | b'B', ..] => (2, &text[2..]),
        [b'0', b'o', ..] => (8, &text[2..]),
        _ => (10, text),
    };

    BigUint::from_str_radix(&digits.replace('_', ""), radix).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::parse_integer;
    use num::BigUint;

    #[test]
    fn integers() {
        assert_eq!(parse_integer("1_000"), BigUint::from(1000u32));
        assert_eq!(parse_integer("0xFF"), BigUint::from(255u32));
        assert_eq!(parse_integer("0b1010"), BigUint::from(10u32));
        assert_eq!(parse_integer("0o17"), BigUint::from(15u32));
        assert_eq!(
            parse_integer("340282366920938463463374607431768211456"),
            BigUint::from(u128::MAX) + 1u32
        );
    }
}
