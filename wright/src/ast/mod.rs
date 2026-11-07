//! [Abstract syntax tree] modeling.
//!
//! These models are produced by the [parser](crate::parser), which lowers the lossless concrete syntax tree into
//! these more convenient structures. Every node keeps track of the [Fragment] of source code it was parsed from, so
//! later stages (type checking, code generation, etc.) can produce diagnostics pointing at the right code.
//!
//! The AST is designed to be produced even from source code with syntax errors. Pieces that are missing or could not
//! be parsed show up as [ExprKind::Error](expr::ExprKind::Error), [Type::Error](ty::Type::Error), or
//! [missing identifiers](identifier::Identifier::is_missing). In those cases the parser will always have emitted at
//! least one error diagnostic.
//!
//! [Abstract syntax tree]: https://en.wikipedia.org/wiki/Abstract_syntax_tree

use crate::source_tracking::fragment::Fragment;

pub mod decl;
pub mod expr;
pub mod identifier;
pub mod literal;
pub mod path;
pub mod stmt;
pub mod ty;

/// Common functionality for nodes in the AST.
pub trait AstNode {
    /// Get the [Fragment] of source code this node was parsed from.
    fn matching_source(&self) -> &Fragment;
}

/// A doc comment (`///`, `//!`, `/** */`, or `/*! */`) attached to an item or source file.
#[derive(Clone, Debug, PartialEq)]
pub struct DocComment {
    /// The full source of the comment, including the comment markers.
    pub matching_source: Fragment,

    /// The text of the comment, without the comment markers (`///`, `/**`, `*/`, etc.).
    pub text: String,
}

impl DocComment {
    /// Construct a [DocComment] from the [Fragment] of a doc comment token, stripping the comment markers.
    pub fn from_fragment(matching_source: Fragment) -> Self {
        let raw = matching_source.as_str();

        let text = if let Some(line) = raw.strip_prefix("///").or_else(|| raw.strip_prefix("//!")) {
            line
        } else {
            let without_start = raw
                .strip_prefix("/**")
                .or_else(|| raw.strip_prefix("/*!"))
                .unwrap_or(raw);

            without_start.strip_suffix("*/").unwrap_or(without_start)
        };

        DocComment {
            text: text.to_owned(),
            matching_source,
        }
    }
}

impl AstNode for DocComment {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}

/// An entire parsed source file -- the root of the AST.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceFile {
    /// The whole source file.
    pub matching_source: Fragment,

    /// Inner doc comments (`//!` and `/*! */`) documenting the file as a whole.
    pub docs: Vec<DocComment>,

    /// The items declared in this file, in order.
    pub items: Vec<decl::Item>,
}

impl AstNode for SourceFile {
    fn matching_source(&self) -> &Fragment {
        &self.matching_source
    }
}
