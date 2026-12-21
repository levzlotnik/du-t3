//! Match-capture (`_match_k`) IR under the MLTT + NbE ABI: stripped capture
//! telescopes, arm carriers, synthetic `__RetIdx_<Idx>` return-index checking,
//! motives, matchers, `=> !` impossible arms, and definition-time scrutinee
//! ATB checks.

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::{ChildMod, RetSpec};
use crate::ir::common::{Telescope, TypeParam};

/// Definition-time check verifying that a variable scrutinee satisfies the
/// explicit ATB index bindings written in `match V as Dom::Value<..., Idx = Expr>`.
pub struct ScrutAtbCheck {
    /// Parameters of `_assert_scrut` (ending with `__S: Dom::Value<..., Idx: IsDefEq<Expr>>`).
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
    /// An impossible arm (`Ctor<...> => !`): emits `Arm*` struct + `Expr` +
    /// `InferType` + `Input`, with NO `NormalForm` and NO `ArmCheck`.
    Impossible,
    /// A computing arm: emits `Arm*__CanCall`, `HasEval`, and `ArmCheck` for `Arm*`.
    Compute {
        /// Span of the arm body.
        rhs_span: Span,
        /// The lowered arm expression.
        expr: TokenStream,
        /// Canonical arm expression (using `Self`-projected `__LocalEval` inside `Arm*__CanCall`).
        canon_expr: TokenStream,
        /// `Self:` supertrait `{Fn}__CanCall` predicates on `Arm*__CanCall`.
        cancalls: Vec<TokenStream>,
        /// Arm-local non-`Self` obligations (`BelowPairProj`, etc.).
        obligs: Vec<Oblig>,
        /// Assignments `type __RetIdx_<Idx> = <expr>;` on `impl ArmCheck`.
        ret_idx_assigns: Vec<(Ident, TokenStream)>,
        /// Arm-specific substituted return specification.
        arm_ret_spec: RetSpec,
    },
}

/// One arm of a `_match_k` module.
pub struct ArmSpec {
    /// Span of the arm constructor path.
    pub span: Span,
    /// Unqualified constructor name (the associated type name on `Dom::Matcher`).
    pub ctor_name: Ident,
    /// Applied constructor expression (`Ctor<DomParams..., Fields...>`).
    pub ctor_app: TokenStream,
    /// Arm record struct name (`Arm{Ctor}`).
    pub arm_struct_name: Ident,
    /// `true` on the first arm for `ctor_name` (emits struct, `Expr`,
    /// `InferType`, and `Matcher` GAT item); `false` on a duplicate arm so
    /// rustc reports `E0119` on conflicting `NormalForm` impls.
    pub first_for_ctor: bool,
    /// Stripped capture parameters carried by this arm struct (excluding any
    /// captures derived by index unification).
    pub arm_captures: Vec<TypeParam>,
    /// Raw (untranslated) surface bounds for `arm_captures`, used for `Arm*__CanCall`.
    pub arm_captures_raw: Vec<(Ident, TokenStream)>,
    /// Canonical `NormalForm` bounds for `let`-bound captures inside this arm.
    pub arm_capture_let_canons: Vec<(Ident, TokenStream)>,
    /// Arm field `(name, arm_bound)` pairs (used on `Arm*`'s `Input`/`NormalForm`/`ArmCheck`).
    pub fields: Vec<(Ident, TokenStream)>,
    /// Raw (untranslated) surface bounds for arm fields, used for `Arm*__CanCall`.
    pub fields_raw: Vec<(Ident, TokenStream)>,
    /// Restated `Matcher` GAT field `(name, matcher_bound)` pairs.
    pub matcher_fields: Vec<(Ident, TokenStream)>,
    /// Inductive hypothesis `(name, bound)` pairs (`IH_Tail`, ...).
    pub ih_params: Vec<(Ident, TokenStream)>,
    /// For `MatchKind::Small` arms that use `IH_*` (`PureIh` or `?name` holes):
    /// `(ih_name, canon_bound_for_arm_cc, value_bound_for_has_eval)` triples.
    pub ih_cancall_params: Vec<(Ident, TokenStream, TokenStream)>,
    /// Assignments `type Param = Expr;` inside `impl Input for Arm*`.
    pub input_assigns: Vec<(Ident, TokenStream)>,
    /// Restored constructor-substituted capture bounds, field index predicates,
    /// and arm-substituted user `where` predicates.
    pub restored_where: Vec<Oblig>,
    /// The arm body (`Impossible` or `Compute`).
    pub body: ArmBody,
}

/// Elimination strategy of a `_match_k` capture module.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MatchKind {
    /// Term-level `elim::small::Elim::Rec<Matcher>` (0-step, 1-step `PureIh`, or `Direct`).
    Small,
    /// Term-level multi-step `elim::small::Elim::Rec<below::BRecMatcher<StepImpl>>`.
    SmallBelow,
    /// Type-level 0/1-step `elim::large::Elim::Rec<Matcher>` (`DefaultMotive` + `SortWrap`).
    Large,
    /// Type-level multi-step `elim::small::Elim::Rec<below::BRecMatcher<StepImpl>>`
    /// with `Motive = large::SortBump` and `LargeInfer<SortBump>` arms.
    LargeBelow,
}

impl MatchKind {
    /// Whether this match uses `Dom::below::BRecStep` / `BRecMatcher`.
    pub fn is_below(self) -> bool {
        matches!(self, MatchKind::SmallBelow | MatchKind::LargeBelow)
    }

    /// Whether this match targets `: Type` via `elim::large` (`SortBump` / `LargeInfer`).
    pub fn is_large(self) -> bool {
        matches!(self, MatchKind::Large | MatchKind::LargeBelow)
    }
}

/// Optional real-type normal form for `_match_k::MatchAsType` (`impl NormalForm for MatchAsType { type __NF = ...; }`).
/// When present, `TypeCheck<MatchAsType>` is definitionally `TypeCheck<RetAsType>` (`Dom::Term`),
/// eliminating double `Eval` and redundant `IH: NormalForm` `where` clauses.
#[derive(Clone)]
pub struct MatchAsTypeNf {
    /// Extra capture type parameters carried by `MatchAsType` & `Motive` (beyond `dom_param_decls`).
    pub extra_params: Vec<(Ident, TokenStream)>,
    /// All generic `(name, bound)` parameters of `MatchAsType` (`dom_param_decls` subset + `extra_params`).
    pub mat_params: Vec<(Ident, TokenStream)>,
    /// Evaluated normal-form body for `impl NormalForm for MatchAsType { type __NF = #nf_body; }`.
    pub nf_body: TokenStream,
    /// Raw (un-`Eval`-wrapped) return `AsType` expression (for `FstTy: IsDefEq<#raw_ty>`).
    pub raw_ty: TokenStream,
}

/// Complete IR of one `_match_k` capture module.
pub struct MatchCaptureSpec {
    /// Module name (`_match_0`, `_match_1`, ...).
    pub mod_name: Ident,
    /// Span of the `match` keyword.
    pub span: Span,
    /// Domain module path (`TNat`, `TVec`, ...).
    pub dom_path: TokenStream,
    /// Applied domain `Intro` trait (`Dom::Intro<Params...>`).
    pub dom_intro: TokenStream,
    /// Positional domain arguments (`Params...` of `Dom::Value<Params...>`).
    pub dom_params: Vec<TokenStream>,
    /// Domain parameter declarations for `Motive` (`(name, bound)`).
    pub dom_param_decls: Vec<TypeParam>,
    /// ATB index parameters (`Idx [: Bound]`) for `Motive` / `Matcher::Motive`.
    pub dom_indices: Vec<TypeParam>,
    /// Stripped input telescope of `_match_k::Input`.
    pub input_telescope: Telescope,
    /// Raw (untranslated) stripped input pairs (in `input_telescope` order).
    pub raw_input_pairs: Vec<(Ident, TokenStream)>,
    /// Scrutinee parameter identifier inside `input_telescope`.
    pub scrut_param: Ident,
    /// Eliminator trait path `Dom::Elim<Params...>`.
    pub dom_elim: TokenStream,
    /// Parsed return specification for this match.
    pub ret_spec: RetSpec,
    /// Enclosing domain name when inside `impl Dom { ... }`.
    pub current_dom: Option<Ident>,
    /// Whether to emit the nested `Match` + `Match__CanCall` + `Match__LocalEval` carrier.
    pub emit_match_carrier: bool,
    /// Per-parameter bounds rewritten in `Self::` form for `_match_k::Input`.
    pub self_input_bounds: Vec<Option<TokenStream>>,
    /// Stripped capture parameters (all input params except `scrut_param`).
    pub captures: Vec<TypeParam>,
    /// Raw (untranslated) stripped capture pairs.
    pub raw_captures: Vec<(Ident, TokenStream)>,
    /// Canonical `NormalForm` bounds for `let`-bound captures on `Matcher`.
    pub capture_let_canons: Vec<(Ident, TokenStream)>,
    /// Capture index well-formedness obligations on `Matcher`.
    pub capture_index_preds: Vec<Oblig>,
    /// Selfified `ArmCheck::Result` bound (referencing `Self::__RetIdx_<Idx>` when indexed).
    pub self_ret: TokenStream,
    /// Well-formedness obligations on `pub trait ArmCheck` (e.g. `Fam<Self::N>: Type`).
    pub arm_check_where: Vec<Oblig>,
    /// Synthetic return-index names on `ArmCheck` with `(ident, uses_def_eq)`.
    pub ret_idx_items: Vec<(Ident, bool)>,
    /// Arms of the match, in declaration order.
    pub arms: Vec<ArmSpec>,
    /// Optional definition-time check for explicit scrutinee ATBs.
    pub scrut_atb_check: Option<ScrutAtbCheck>,
    /// Elimination strategy (`Small`, `SmallBelow`, `Large`, or `LargeBelow`).
    pub kind: MatchKind,
    /// Whether this `_match_k` is the top-level match of the enclosing `zfn`.
    pub is_top_match: bool,
    /// Optional real-type `NormalForm` target for `MatchAsType` (small matches).
    pub match_as_type_nf: Option<MatchAsTypeNf>,
    /// Nested child modules (`_match_j`, `_block_k`, `_struct_k`).
    pub child_mods: Vec<ChildMod>,
}
