//! Cascade IR for standalone `zfn` modules, return-bound `CanCall`
//! preconditions, and child modules (`_match_k`, `_block_k`, `_struct_k`).

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::carrier::{BlockSpec, CarrierSpec};
use crate::ir::common::{ScopeNesting, Telescope};
use crate::ir::match_::MatchCaptureSpec;

/// One direct `Callee::Call<Args...>` extracted from a function's or
/// signature's return bound (e.g. `TNat::Add::Call<Self::N, V2::N>`).
#[derive(Clone)]
pub struct Precond {
    /// Callee module path (`TNat::Add`).
    pub callee: TokenStream,
    /// Original arguments (for `(): Callee::CanCall<...>`).
    pub raw_args: Vec<TokenStream>,
    /// Arguments for `CanCall`'s supertrait `Callee::CanCall<...>`, with any
    /// nested earlier precondition rewritten to `<Self as Inner::CanCall<...>>::Out`.
    pub can_call_args: Vec<TokenStream>,
}

/// The return specification of a `zfn`, `decl zfn`, or `_match_k` module.
#[derive(Clone)]
pub struct RetSpec {
    /// Raw surface return bound (for `App::Eval`, `ArmCheck`, and `Eval<__DttEvalOut: ...>`).
    pub raw_bound: TokenStream,
    /// Return bound in `Self::` form (for 0-generic `ReturnCheck` / `ArmCheck`).
    pub self_bound: TokenStream,
    /// Return bound in call-site form (for `CanCall::Out`), with return-bound
    /// calls replaced by `<Self as Callee::CanCall<...>>::Out`.
    pub call_bound: TokenStream,
    /// Extracted return-bound preconditions, inner-first.
    pub preconds: Vec<Precond>,
    /// `(): Callee::CanCall<SelfArgs...>` obligations in `Self::` form.
    pub self_precond_obligs: Vec<Oblig>,
    /// `(): Callee::CanCall<RawArgs...>` obligations in plain form.
    pub plain_precond_obligs: Vec<Oblig>,
    /// Whether the return bound is literally the kernel sort `Type`
    /// (enables `impl Type for App<Args...> where Self: Eval<__DttEvalOut: Type>`).
    pub returns_type: bool,
}

/// The computation body of a standalone `zfn` module.
pub enum CascadeBody {
    /// Direct expression (including lowered `_block_k` / `_struct_k` projections).
    Direct {
        /// Span of the body expression.
        span: Span,
        /// The lowered result expression.
        expr: TokenStream,
        /// Body-internal callee obligations (kept off `CanCall`!).
        obligs: Vec<Oblig>,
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
        /// Any obligations needed to form the scrutinee expression itself.
        obligs: Vec<Oblig>,
        /// The nested `_match_0` capture module.
        match_mod: Box<MatchCaptureSpec>,
    },
}

/// Any helper submodule nested inside a `zfn`, `_match_k`, `_block_k`, or
/// `_struct_k`.
pub enum ChildMod {
    /// A `_match_k` capture module.
    Match(Box<MatchCaptureSpec>),
    /// A `_block_k` `let`-telescope module.
    Block(Box<BlockSpec>),
    /// A `_struct_k` struct-literal carrier module.
    Carrier(Box<CarrierSpec>),
}

/// One named typed hole `?name` discovered anywhere inside a `zfn`.
pub struct HoleSpec {
    /// Hole identifier (`name` from `?name`).
    pub name: Ident,
    /// Exact source span of `?name` (stamped onto `pub struct Hole`).
    pub span: Span,
    /// Captured ambient lifetimes and variables in scope at the hole site.
    pub captures: Telescope,
    /// Well-formedness obligations for `captures`'s bounds and `enclosing`'s `impl Dtt::Expr`.
    pub obligs: Vec<Oblig>,
    /// Enclosing `Dtt::Expr` carrier type relative to `holes::<name>`
    /// (e.g. `super::super::App<...>`, `super::super::_match_0::ArmZero<...>`,
    /// `super::super::_match_0::_match_1::Matcher<...>`,
    /// `super::super::_block_0::LocalCapture<...>`, or
    /// `super::super::_struct_0::Carrier<...>`).
    pub enclosing: TokenStream,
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
    /// Input telescope (with full outer index equalities preserved).
    pub telescope: Telescope,
    /// Input preconditions (B4 param-bound calls + user `where`), plain form.
    pub input_plain_preds: Vec<Oblig>,
    /// Return specification (including any return-bound `CanCall` preconditions).
    pub ret: RetSpec,
    /// Computation body (`Direct` or `Match`).
    pub body: CascadeBody,
    /// Sibling child modules (`_block_k`, `_struct_k`, nested `_match_k`).
    pub child_mods: Vec<ChildMod>,
    /// Named typed holes (`?name`) declared anywhere inside this `zfn`.
    pub holes: Vec<HoleSpec>,
}
