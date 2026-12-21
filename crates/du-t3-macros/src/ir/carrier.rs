//! Helper-carrier IR: `_block_k` (`Block` + `Block__CanCall` with `let`
//! associated types and supertrait computation) and `_struct_k` (struct-literal
//! `Interface` carriers).

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::{ChildMod, RetSpec};
use crate::ir::common::Telescope;
use crate::syntax::LitItem;

/// One `let` binding inside a `_block_k` compute block (rigid `let`s are
/// grouped by topological frontier into chained `_Let_d` supertraits so
/// diamond DAGs stay O(N) in size and O(DAG depth) in supertrait depth).
#[derive(Clone)]
pub struct LetBinding {
    /// Span of the `let` keyword.
    pub span: Span,
    /// Binding name.
    pub name: Ident,
    /// Topological frontier layer `Some(d)` for rigid `let`s (`_Let_d`),
    /// or `None` for non-rigid `let`s emitted directly on `Block__CanCall`.
    pub layer: Option<usize>,
    /// `Self:` supertrait `{Fn}__CanCall` predicates needed for this `let`.
    pub supertraits: Vec<TokenStream>,
    /// Canonical trait bound for `type #name: ...;` on `_Let_d` / `Block__CanCall`.
    pub canon_bound: TokenStream,
    /// Canonical right-hand side expression (using `<Self as _Let_k>::Prev` projections).
    pub canon_rhs: TokenStream,
}

/// Complete IR of one `_block_k` compute-block module (`Block` + `Block__CanCall`
/// + `Block__LocalEval`).
pub struct BlockSpec {
    /// Module name (`_block_0`, `_block_1`, ...).
    pub mod_name: Ident,
    /// Anchoring span.
    pub span: Span,
    /// Captured ambient lifetimes and variables (raw surface bounds).
    pub captures: Telescope,
    /// `Self:` supertrait predicates on `Block__CanCall` (all `let` + tail `zfn` calls).
    pub supertraits: Vec<TokenStream>,
    /// Extra non-`Self` obligations (e.g. `BelowPairProj`, user `where` preds).
    pub extra_obligs: Vec<Oblig>,
    /// The `let` bindings, in declaration order.
    pub lets: Vec<LetBinding>,
    /// Canonical tail expression (for `type __Dtt_Block_Out = ...;`).
    pub tail_canon_expr: TokenStream,
    /// Span of the tail expression.
    pub tail_span: Span,
    /// Parsed return specification (for `InferType` / `Intro` on `Block`).
    pub ret_spec: RetSpec,
    /// Canonical return bound for `type __Dtt_Block_Out: ...;`.
    pub ret_canon_bound: TokenStream,
    /// Enclosing domain name when inside `impl Dom { ... }`.
    pub current_dom: Option<Ident>,
    /// Child modules minted while lowering the block (`_match_k`, `_struct_k`, nested `_block_k`).
    pub child_mods: Vec<ChildMod>,
}

/// Complete IR of one `_struct_k` struct-literal carrier module.
pub struct CarrierSpec {
    /// Module name (`_struct_0`, `_struct_1`, ...).
    pub mod_name: Ident,
    /// Span of the struct literal.
    pub span: Span,
    /// Record domain path (`Pair`, `Config`, `TPair`, ...).
    pub dom_path: TokenStream,
    /// Human-readable domain path string (for doc comments).
    pub dom_str: String,
    /// Record domain type arguments.
    pub targs: Vec<TokenStream>,
    /// Captured ambient lifetimes and variables.
    pub captures: Telescope,
    /// Canonical `NormalForm` bounds for `let`-bound captures on `impl Interface`.
    pub capture_let_canons: Vec<(Ident, TokenStream)>,
    /// Well-formedness obligations on `impl Interface`.
    pub iface_obligs: Vec<Oblig>,
    /// Lowered record items (`type`, `const`, `fn`).
    pub items: Vec<LitItem>,
    /// Child modules minted for inline struct literals inside the literal's fields.
    pub child_mods: Vec<ChildMod>,
}
