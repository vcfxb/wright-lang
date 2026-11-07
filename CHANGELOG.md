## Unreleased
- Rework the parser: it is now generated at build time by [lelwel](https://crates.io/crates/lelwel) from the grammar
  in `wright/src/parser/wright.llw`, producing a lossless concrete syntax tree that is lowered into the AST.
  - Error resilient: syntax errors are reported as diagnostics and the parser recovers, so one parse reports as many
    errors as possible and still produces an AST (with error nodes where needed).
  - Parses imports, constants, type aliases, functions (with `pure`/`unsafe`/`naked` modifiers), records, enums, tagged
    unions, `impl` blocks, modules, generics, doc comments, statements, and a full expression grammar with operator
    precedence, casts, ranges, record/array literals, and `if`/`while`/`loop`/`for`.
  - Additional checks with dedicated diagnostics: missing semicolons, invalid escapes and character literals, invalid
    assignment targets, chained comparisons/ranges, duplicate names and modifiers, misplaced items and doc comments,
    and a nesting depth limit to keep deeply nested code from overflowing the stack.
  - New entry points: `parse_source_file`, `parse_expr`, and `parse_type`.
- Expand the AST to cover everything above.
- Lexer changes: comments are emitted as tokens, `///` is now an outer doc comment and `//!` an inner doc comment
  (matching Rust), float literals, `..`, `..=`, `<<=`, `>>=`, `.`, and `~` tokens, and `return`/`break`/`continue`
  keywords. `TokenTy` variants no longer have fields (unterminated literals have their own variants).
- New `wright check`, `wright debug cst`, and `wright debug ast` commands.
- Fix file names and fragments displaying as `_0.display()` / `self.as_str()`.
- Fix a panic when reporting diagnostics on empty sources.
- `Fragment`s now have a compact `Debug` representation.

## 0.11.0
- Atomic primitive type signature parsing
- Referernce type signature parsing
- Tweaks to printing/formatting of help messages in diagnostics
- Tweaks/updates to links on website
- Fix bug with import declaration parsing not accepting comments in certain places
- Add named type parsing
- Tweak implementation for parsing paths.

## 0.10.1
- Fix bug in release workflow that prevented wright binaries from being built

## 0.10.0
- Boolean literal parsing
- Import declaration parsing
- Fixes to CI workflows
- Updates to a variety of dependencies
- Update rust edition to 2024 and minimum rust version to 1.85.1

## Changelog not kept before version 0.10.0

