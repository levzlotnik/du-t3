//! Cascade IR for standalone `zfn` modules, return-bound preconditions, and
//! child modules (`_match_k`, `_block_k`, `_struct_k`).

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::carrier::{BlockSpec, CarrierSpec};
use crate::ir::common::{ScopeNesting, Telescope};
use crate::ir::match_::MatchCaptureSpec;

/// One direct `Callee::Call<Args...>` extracted from a function's return bound
/// (e.g. `TNat::Add::Call<Self::N, V2::N>` in `TVec::Append`).
#[derive(Clone)]
pub struct Precond {
    /// Pin associated type name (`__Pre0`, `__Pre1`, ...).
    pub name: Ident,
    /// Callee module path (`TNat::Add`).
    pub callee: TokenStream,
    /// Original arguments (for `impl CanCall for ()`'s `(): Callee::CanCall<...>`).
    pub raw_args: Vec<TokenStream>,
    /// Arguments for `CanCall`'s supertrait `Callee::CanCall<...>`, with any
    /// nested earlier precondition rewritten to `<Self as Inner::CanCall<...>>::Out`.
    pub can_call_args: Vec<TokenStream>,
    /// `Callee::InputArgs<...>` with parameters in `Self::` form and earlier
    /// preconditions as `<Self::__PreJ as Inner::Domain>::Out`, for
    /// `ImplCompute` / `Domain`'s `AssertEq<...>`.
    pub self_bundle: TokenStream,
    /// `Callee::InputArgs<...>` with bare parameters and earlier preconditions
    /// as `<Inner::InputArgs<...> as Inner::Domain>::Out`, for `InDomain` and
    /// `CanCall`'s `Carrier` pin.
    pub plain_bundle: TokenStream,
    /// `Callee::InputArgs<...>` using raw call arguments (for arm substitution
    /// and direct `ImplCompute` pin assignment).
    pub assign_bundle: TokenStream,
}

/// The return specification of a `zfn`, `zfn as Sig`, or `_match_k` module.
#[derive(Clone)]
pub struct RetSpec {
    /// Return bound in `Self::` form (for `ImplCompute::_Ret` and `Domain::Out`),
    /// with return-bound calls replaced by `<Self::__PreK as Callee::Domain>::Out`.
    pub self_bound: TokenStream,
    /// Return bound in call-site form (for `CanCall::Out`), with return-bound
    /// calls replaced by `<Self as Callee::CanCall<...>>::Out`.
    pub call_bound: TokenStream,
    /// Extracted return-bound preconditions, inner-first.
    pub preconds: Vec<Precond>,
}

/// The computation body of a `zfn` or `zfn as Sig` module.
pub enum CascadeBody {
    /// Direct expression (including lowered `_block_k` / `_struct_k` projections).
    Direct {
        /// Span of the body expression.
        span: Span,
        /// The lowered result expression.
        expr: TokenStream,
        /// Body-internal callee obligations (kept off `CanCall`!).
        obligs: Vec<Oblig>,
        /// Pin assignments `type __PreK = bundle;`.
        precond_assigns: Vec<(Ident, TokenStream)>,
    },
    /// Top-level or expression-scrutinee `match` delegating through `_match_0`.
    Match {
        /// Span of the `match` keyword.
        span: Span,
        /// Scrutinee expression (variable identifier or lowered expression).
        scrut_expr: TokenStream,
        /// Eliminator trait path `Dom::HasElim<Params...>`.
        dom_has_elim: TokenStream,
        /// Capture arguments passed to `_match_0::Matcher<...>`.
        matcher_args: Vec<TokenStream>,
        /// Full arguments passed to `_match_0::InDomain<...>`.
        in_domain_args: Vec<TokenStream>,
        /// Any obligations needed to form the scrutinee expression itself.
        obligs: Vec<Oblig>,
        /// Pin names forwarded from `_match_0::Domain::__PreK`.
        precond_names: Vec<Ident>,
        /// The nested `_match_0` capture module.
        match_mod: Box<MatchCaptureSpec>,
    },
}

/// Any helper submodule nested inside a `zfn`, `zfn as Sig`, `_match_k`,
/// `_block_k`, or `_struct_k`.
pub enum ChildMod {
    /// A `_match_k` capture module.
    Match(Box<MatchCaptureSpec>),
    /// A `_block_k` `let`-telescope module.
    Block(Box<BlockSpec>),
    /// A `_struct_k` struct-literal carrier module.
    Carrier(Box<CarrierSpec>),
}

/// Complete IR of one standalone `zfn` module.
pub struct CascadeSpec {
    /// Leading surface attributes (doc comments included).
    pub attrs: TokenStream,
    /// Module name.
    pub name: Ident,
    /// Module span.
    pub span: Span,
    /// Module nesting (top-level vs inside `impl Dom`).
    pub nesting: ScopeNesting,
    /// Leading `use ...;` items.
    pub uses: Vec<TokenStream>,
    /// `__DTT_META` string.
    pub meta: String,
    /// Input telescope (with full outer index equalities preserved).
    pub telescope: Telescope,
    /// Per-parameter bounds rewritten in `Self::` form for `pub trait Input`.
    pub self_input_bounds: Vec<Option<TokenStream>>,
    /// Input preconditions (B4 param-bound calls + user `where`), plain form.
    pub input_plain_preds: Vec<Oblig>,
    /// Return specification (including any `__PreK` pins).
    pub ret: RetSpec,
    /// Computation body (`Direct` or `Match`).
    pub body: CascadeBody,
    /// Sibling child modules (`_block_k`, `_struct_k`, nested `_match_k`).
    pub child_mods: Vec<ChildMod>,
}
