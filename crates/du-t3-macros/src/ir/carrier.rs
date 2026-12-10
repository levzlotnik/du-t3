//! Helper-carrier IR: `_block_k` (`let` compute blocks) and `_struct_k`
//! (struct-literal `Interface` carriers).

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::ChildMod;
use crate::ir::common::Telescope;
use crate::syntax::LitItem;

/// One `let` binding inside a `_block_k` compute block.
#[derive(Clone)]
pub struct LetBinding {
    /// Span of the `let` keyword.
    pub span: Span,
    /// Binding name.
    pub name: Ident,
    /// Declared trait bound (already `Self::`-rewritten for earlier `let`s).
    pub bound: TokenStream,
    /// Right-hand side expression (already `Self::`-rewritten for earlier `let`s).
    pub rhs: TokenStream,
}

/// Complete IR of one `_block_k` compute-block module.
pub struct BlockSpec {
    /// Module name (`_block_0`, `_block_1`, ...).
    pub mod_name: Ident,
    /// Anchoring span.
    pub span: Span,
    /// `__DTT_META` string.
    pub meta: String,
    /// Captured ambient lifetimes and variables.
    pub captures: Telescope,
    /// The `let` bindings, in declaration order.
    pub lets: Vec<LetBinding>,
    /// Result tail expression (already `Self::`-rewritten for all `let`s).
    pub tail_expr: TokenStream,
    /// Span of the tail expression.
    pub tail_span: Span,
    /// Result bound (already `Self::`-rewritten for all `let`s).
    pub ret: TokenStream,
    /// Callee obligations (with `let` names substituted by their RHS to avoid `E0275`).
    pub obligs: Vec<Oblig>,
    /// Child modules minted while lowering the block (`_match_k`, `_struct_k`, nested `_block_k`).
    pub child_mods: Vec<ChildMod>,
}

/// Complete IR of one `_struct_k` struct-literal carrier module.
pub struct CarrierSpec {
    /// Module name (`_struct_0`, `_struct_1`, ...).
    pub mod_name: Ident,
    /// Span of the struct literal.
    pub span: Span,
    /// `__DTT_META` string.
    pub meta: String,
    /// Record domain path (`Pair`, `Config`, `TPair`, ...).
    pub dom_path: TokenStream,
    /// Human-readable domain path string (for doc comments).
    pub dom_str: String,
    /// Record domain type arguments.
    pub targs: Vec<TokenStream>,
    /// Captured ambient lifetimes and variables.
    pub captures: Telescope,
    /// Lowered record items (`type`, `const`, `fn`).
    pub items: Vec<LitItem>,
    /// Callee obligations of the literal's items.
    pub obligs: Vec<Oblig>,
    /// Child modules minted for inline struct literals inside the literal's fields.
    pub child_mods: Vec<ChildMod>,
}
