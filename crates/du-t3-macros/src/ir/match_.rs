//! Match-capture (`_match_k`) IR: stripped capture telescopes, arm carriers,
//! motives, matchers, `=> !` impossible arms, and definition-time scrutinee
//! ATB checks.

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::{ChildMod, RetSpec};
use crate::ir::common::{Telescope, TypeParam};

/// Definition-time check verifying that a variable scrutinee satisfies the
/// explicit ATB index bindings written in `match V as Dom::AsTrait<..., Idx = Expr>`.
pub struct ScrutAtbCheck {
    /// Parameters of `_assert_scrut` (ending with `__S: Dom::AsTrait<..., Idx = Expr>`).
    pub assert_telescope: Telescope,
    /// Parameters of `_scrut_atb_check` (the enclosing telescope).
    pub check_telescope: Telescope,
    /// `where` predicates of `_scrut_atb_check`.
    pub check_where: Vec<Oblig>,
    /// Type arguments passed from `_scrut_atb_check` to `_assert_scrut`.
    pub check_call_args: Vec<TokenStream>,
}

/// The body of one match arm inside `_match_k`.
pub enum ArmBody {
    /// An impossible arm (`Ctor<...> => !`): emits `Arm*` struct + `InferType`
    /// + `Input`, with NO `ImplCompute` and NO `Domain`.
    Impossible,
    /// A computing arm: emits `ImplCompute` and `Domain` for `Arm*`.
    Compute {
        /// Span of the arm body.
        rhs_span: Span,
        /// The lowered arm expression.
        expr: TokenStream,
        /// Arm-local callee and nested-match obligations.
        obligs: Vec<Oblig>,
        /// Pin assignments `type __PreK = ...;`.
        precond_assigns: Vec<(Ident, TokenStream)>,
    },
}

/// One arm of a `_match_k` module.
pub struct ArmSpec {
    /// Span of the arm constructor path.
    pub span: Span,
    /// Unqualified constructor name (the associated type name on `Dom::Matcher`).
    pub ctor_name: Ident,
    /// Arm record struct name (`Arm{Ctor}`).
    pub arm_struct_name: Ident,
    /// `true` on the first arm for `ctor_name` (emits struct, `InferType`, and
    /// `Matcher` GAT item); `false` on a duplicate arm so rustc reports `E0119`
    /// on conflicting `ImplCompute` impls.
    pub first_for_ctor: bool,
    /// Stripped capture parameters carried by this arm struct (excluding any
    /// captures derived by index unification).
    pub arm_captures: Vec<TypeParam>,
    /// Surface field `(name, bound)` pairs (used on `Arm*`'s `Input` /
    /// `ImplCompute` / `Domain` impls, preserving narrowed bounds like `Head: TNat::AsTrait`).
    pub fields: Vec<(Ident, TokenStream)>,
    /// Restated `Matcher` GAT field `(name, bound)` pairs (via `arm_field_bound`).
    pub matcher_fields: Vec<(Ident, TokenStream)>,
    /// Inductive hypothesis parameter names (`IH_Tail`, ...).
    pub ih_names: Vec<Ident>,
    /// Assignments `type Param = Expr;` inside `impl Input for Arm*`.
    pub input_assigns: Vec<(Ident, TokenStream)>,
    /// Restored constructor-substituted capture bounds and arm-substituted
    /// preconditions riding on `Input`, `ImplCompute`, and `Domain`.
    pub restored_where: Vec<Oblig>,
    /// The arm body (`Impossible` or `Compute`).
    pub body: ArmBody,
}

/// Complete IR of one `_match_k` capture module.
pub struct MatchCaptureSpec {
    /// Module name (`_match_0`, `_match_1`, ...).
    pub mod_name: Ident,
    /// Span of the `match` keyword.
    pub span: Span,
    /// `__DTT_META` string.
    pub meta: String,
    /// Domain module path (`TNat`, `TVec`, ...).
    pub dom_path: TokenStream,
    /// Positional domain arguments (`Params...` of `Dom::AsTrait<Params...>`).
    pub dom_params: Vec<TokenStream>,
    /// ATB index parameters (`Idx [: Bound]`) for `Motive` / `Matcher::Motive`.
    pub dom_indices: Vec<TypeParam>,
    /// Scrutinee cell identifier in `_match_k::Input`.
    pub scrut_param: Ident,
    /// Stripped input telescope of `_match_k::Input`, `InDomain`, and `Call`.
    pub input_telescope: Telescope,
    /// Per-parameter bounds rewritten in `Self::` form for `_match_k::Input`.
    pub self_input_bounds: Vec<Option<TokenStream>>,
    /// Stripped input preconditions, plain form.
    pub input_plain_preds: Vec<Oblig>,
    /// Stripped capture parameters (all input params except `scrut_param`).
    pub captures: Vec<TypeParam>,
    /// Return specification (including any `__PreK` pins).
    pub ret: RetSpec,
    /// Arms of the match, in declaration order.
    pub arms: Vec<ArmSpec>,
    /// Optional definition-time check for explicit scrutinee ATBs.
    pub scrut_atb_check: Option<ScrutAtbCheck>,
    /// Nested child modules (`_match_j`, `_block_k`, `_struct_k`).
    pub child_mods: Vec<ChildMod>,
}
