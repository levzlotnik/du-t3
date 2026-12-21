//! IR for Pi-valued motive top-level matches (`RecStrategy::PiMotive`),
//! lowering changing-argument structural recursion onto `Elim::Rec` with zero
//! recursive self-calls.

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::{ChildMod, RetSpec};
use crate::syntax::{DeclZfn, LifetimeParam};

/// One arm of a Pi-valued motive top-level match.
pub struct PiArmSpec {
    /// Constructor name (`Zero`, `Succ`, `VNil`, `VCons`, `FZero`, `FSucc`, ...).
    pub ctor_name: Ident,
    /// Span of the constructor pattern.
    pub span: Span,
    /// Span of the arm RHS.
    pub rhs_span: Span,
    /// Declared constructor field `(name, raw_bound)` pairs (canonicalized on `Lam` / `Step`).
    pub fields_raw: Vec<(Ident, TokenStream)>,
    /// Inductive hypotheses `(ih_name, field_name, field_idx_exprs)` for recursive fields.
    pub ih_fields: Vec<(Ident, Ident, Vec<TokenStream>)>,
    /// Constructor result index expressions in `scrut_indices` order (`(idx_name, expr)`).
    pub ctor_ret_indices: Vec<(Ident, TokenStream)>,
    /// Canonical body expression (with `__LocalEval<Self, ...>`).
    pub body_canon_expr: TokenStream,
    /// Supertrait `{Fn}__CanCall` predicates for `Step__CanCall`.
    pub body_cancalls: Vec<TokenStream>,
    /// Extra non-`Self` obligations for `Step__CanCall`.
    pub body_obligs: Vec<Oblig>,
    /// Arm-level changing params with `Scrut::Idx` substituted by `ctor_ret_indices`.
    pub changing_raw: Vec<(Ident, TokenStream)>,
    /// Arm-level return specification (with `Scrut::Idx` substituted by `ctor_ret_indices`).
    pub arm_ret_spec: RetSpec,
    /// Child modules minted while lowering this arm (`_match_k`, `_block_k`, `_struct_k`).
    pub child_mods: Vec<ChildMod>,
}

/// Complete IR of one Pi-valued motive top-level match (`_pi_motive` + `_match_0`).
pub struct PiMotiveSpec {
    /// Outer matcher module name (`_match_0`).
    pub mod_name: Ident,
    /// Span of the `match` keyword.
    pub span: Span,
    /// Outer `zfn` lifetime parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// Fixed outer parameters (become `_pi_motive`'s `{ TArgs... }`).
    pub fixed_raw: Vec<(Ident, TokenStream)>,
    /// Scrutinee parameter name.
    pub scrut_name: Ident,
    /// Scrutinee domain path (`TNat`, `TVec`, `TFin`, ...).
    pub dom_path: TokenStream,
    /// Scrutinee domain positional params (`[T]`, `[]`, ...).
    pub dom_params: Vec<TokenStream>,
    /// Scrutinee domain eliminator trait (`TVec::Elim<T>`, `TNat::Elim`, ...).
    pub dom_elim: TokenStream,
    /// Scrutinee domain declared indices (`[(N, TNat::Value)]` or `[]`).
    pub scrut_indices: Vec<(Ident, TokenStream)>,
    /// Changing outer parameters (become `_pi_motive`'s `<IArgs...>`).
    pub changing_raw: Vec<(Ident, TokenStream)>,
    /// Synthesized `DeclZfn` emitted as `pub mod _pi_motive`.
    pub pi_decl: DeclZfn,
    /// Outer matcher arms.
    pub arms: Vec<PiArmSpec>,
    /// Enclosing domain name when inside `impl Dom { ... }`.
    pub current_dom: Option<Ident>,
}
