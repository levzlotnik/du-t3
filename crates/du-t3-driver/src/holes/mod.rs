//! Deep-embedded named typed hole (`?name`) analysis in the `'tcx` / `DefId`
//! domain, plus surface projection into [`crate::diag::HoleInfoView`].
//!
//! Architecture:
//! - [`HoleInfo`], [`HoleSite`], [`HoleBinding`], [`DirectObligation`],
//!   [`IndirectObligation`], [`HoleGoal`], and [`HoleSuggestions`] live
//!   strictly in typed `DefId` / `'tcx` / `Symbol` / `Span` terms inside
//!   [`Program::holes`] (zero `String`s).
//! - [`context`] translates `<zfn>::holes::<name>::Hole<Caps...>` generics and
//!   predicates into typed [`HoleBinding`] entries (comparing `ty::Region`
//!   directly, filtering internal `IH_*` and `below` captures).
//! - [`infer`] uses `HoleExpr::enclosing` (`IsHoleEnclosingKind`) in O(1) to
//!   locate the hole's exact enclosing carrier, walks super-expressions and
//!   impl `where`-clauses, and back-chains unique concrete impls into
//!   `direct` + `indirect` obligations.
//! - [`lattice`] reduces `direct` obligations to the maximal elements of the
//!   trait-implication meet-semilattice using `tcx` elaboration and solver
//!   entailment.
//! - [`suggest`] derives solver-validated fill candidates from `context` and
//!   `Program<'tcx>` domains, constructors, attachments, and functions.
//! - [`view`] projects [`HoleInfo`] into [`crate::diag::HoleInfoView`] for
//!   diagnostics, `WorkspaceService`, MCP, and LSP.

mod context;
mod infer;
mod lattice;
mod site;
mod suggest;
mod view;

pub(crate) use view::{specialized_zenum_arms, type_binding_display};

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::{Span, Symbol};

use crate::program::{
    AttachmentId, BlockId, DomainId, HoleEnclosingExpr, HoleId, MatchId, Program, StructLitId,
    ZenumId, ZfnId, ZstructId,
};

/// Structural site inside the owning `zfn` where a named typed hole (`?name`)
/// appears, kept strictly in typed IDs + `'tcx`.
#[derive(Clone, Debug)]
pub enum HoleSite<'tcx> {
    /// Direct body of `owner_fn`: `impl _ReturnCheck { type _Ret = E; }`.
    ZfnBody {
        /// The `_ReturnCheck` (or `HasEval`) impl `LocalDefId`.
        impl_def_id: LocalDefId,
        /// The enclosing body expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
    /// Match arm RHS: `impl ArmCheck for Arm* { type Result = E; }`.
    MatchArm {
        /// Enclosing `_match_k` module ID.
        match_id: MatchId,
        /// Index of the arm in `MatchDef::arms`.
        arm_index: usize,
        /// The `ArmCheck` (or `HasEval`) impl `LocalDefId`.
        impl_def_id: LocalDefId,
        /// The enclosing arm RHS expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
    /// Match scrutinee expression: `match E as Dom::Value { ... }`.
    MatchScrutinee {
        /// The `_match_k` module whose scrutinee contains the hole.
        match_id: MatchId,
        /// The enclosing scrutinee expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
    /// Compute-block `let` RHS: `impl _Let_d / Block__CanCall { type LetName = E; }`.
    LetRhs {
        /// Enclosing `_block_k` module ID.
        block_id: BlockId,
        /// Name of the `let` binding.
        let_name: Symbol,
        /// The `_Let_d` or `Block__CanCall` impl `LocalDefId`.
        impl_def_id: LocalDefId,
        /// The enclosing `let` RHS expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
    /// Compute-block tail expression: `impl Block__CanCall { type __Dtt_Block_Out = E; }`.
    BlockTail {
        /// Enclosing `_block_k` module ID.
        block_id: BlockId,
        /// The `Block__CanCall` impl `LocalDefId`.
        impl_def_id: LocalDefId,
        /// The enclosing tail expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
    /// Inline struct-literal `type Field = E;` item.
    StructField {
        /// Enclosing `_struct_k` module ID.
        struct_lit_id: StructLitId,
        /// Name of the `type` item.
        field_name: Symbol,
        /// The `Dom::Interface` impl `LocalDefId`.
        impl_def_id: LocalDefId,
        /// The enclosing field RHS expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
    /// Inline struct-literal generic type argument (`Dom<..., E, ...> { ... }`).
    StructTypeArg {
        /// Enclosing `_struct_k` module ID.
        struct_lit_id: StructLitId,
        /// 0-based type argument slot on `Dom::Data`.
        arg_index: usize,
        /// The enclosing `Dom::Data<..., Carrier>` expression containing the hole.
        enclosing_expr: Ty<'tcx>,
    },
}

/// One in-scope local binding captured by `<zfn>::holes::<name>::Hole<Caps...>`.
#[derive(Clone, Debug)]
pub enum HoleBinding<'tcx> {
    /// Early-bound lifetime parameter (`'a`) with its `'tcx` outlives regions.
    Lifetime {
        /// Generic parameter index on `Hole`.
        param_index: u32,
        /// Surface lifetime symbol.
        name: Symbol,
        /// Outlives bounds (`'a: 'b`).
        outlives: Vec<ty::Region<'tcx>>,
    },
    /// Type/term parameter (`N`, `MPrev`, `NpPlusMp`, `__Self`) with its
    /// meet-semilattice-reduced direct obligations.
    Type {
        /// Generic parameter index on `Hole`.
        param_index: u32,
        /// Surface binding symbol.
        name: Symbol,
        /// `Ty::new_param` for this capture in `Hole`'s generics.
        ty: Ty<'tcx>,
        /// Maximal direct obligations on this capture.
        bounds: Vec<DirectObligation<'tcx>>,
    },
    /// Const generic parameter.
    Const {
        /// Generic parameter index on `Hole`.
        param_index: u32,
        /// Surface const parameter symbol.
        name: Symbol,
        /// Const parameter type.
        ty: Ty<'tcx>,
    },
}

/// One direct obligation on the hole `Ty<'tcx>` itself (or on a context binding).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectObligation<'tcx> {
    /// `Target: Trait<Args..., Assoc1 = Ty1, ...>`.
    Trait {
        /// Full instantiated `TraitRef<'tcx>` (with `self_ty == Target`).
        trait_ref: ty::TraitRef<'tcx>,
        /// Typed [`DomainId`] when `trait_ref.def_id` is a `Dom::{Value, Canonical, Term}`.
        domain: Option<DomainId>,
        /// Attached ATB / associated-type constraints `(assoc_did, name, val_ty, is_def_eq)`.
        assoc_eqs: Vec<(DefId, Symbol, Ty<'tcx>, bool)>,
    },
    /// `Target: 'r`.
    Outlives(ty::Region<'tcx>),
}

/// One residual indirect obligation on a super-expression containing the hole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndirectObligation<'tcx> {
    /// Enclosing `zfn` application `Callee<..., ?hole, ...>: NormalForm`.
    Call {
        /// Target standalone `zfn` ID.
        callee: ZfnId,
        /// Full instantiated `Callee<...>` application type.
        call_ty: Ty<'tcx>,
    },
    /// `Lhs: IsDefEq<Rhs>` mentioning the hole.
    DefEq {
        /// Left-hand expression.
        lhs: Ty<'tcx>,
        /// Right-hand expression.
        rhs: Ty<'tcx>,
    },
    /// Any other residual irreducible `ty::Clause<'tcx>` mentioning the hole.
    Clause(ty::Clause<'tcx>),
}

/// Backwards-inferred goal for a named typed hole in the `'tcx` domain.
#[derive(Clone, Debug, Default)]
pub struct HoleGoal<'tcx> {
    /// Maximal elements of the trait-implication meet-semilattice on the hole itself.
    pub direct: Vec<DirectObligation<'tcx>>,
    /// Residual irreducible obligations on super-expressions containing the hole.
    pub indirect: Vec<IndirectObligation<'tcx>>,
}

/// Typed, solver-validated fill suggestions derived from `Program<'tcx>` and `tcx`.
#[derive(Clone, Debug, Default)]
pub struct HoleSuggestions<'tcx> {
    /// In-scope bindings from `context` whose bounds satisfy `goal.direct`.
    pub in_scope: Vec<(Symbol, Ty<'tcx>)>,
    /// Compatible `zenum` constructors matching `goal.direct` (index-filtered for GADTs).
    pub ctors: Vec<(ZenumId, usize)>,
    /// Compatible `zstruct` domains (for inline struct-literal skeletons).
    pub zstructs: Vec<ZstructId>,
    /// Compatible attached `zfn`s when `goal.direct` asks for a `decl zfn` Pi domain.
    pub attachments: Vec<AttachmentId>,
    /// Callable `zfn`s in `Program<'tcx>` whose return type matches `goal.direct`.
    pub functions: Vec<ZfnId>,
}

/// Complete deep-embedded record for one named typed hole (`?name`) stored in
/// [`Program::holes`]. Every field lives in `DefId` / `'tcx` / `Symbol` / `Span`.
#[derive(Clone, Debug)]
pub struct HoleInfo<'tcx> {
    /// Typed `holes::<name>` module ID.
    pub id: HoleId,
    /// The `Hole` struct `DefId` (carries `?name`'s exact span and capture generics).
    pub hole_struct: DefId,
    /// The `impl Dtt::Expr for Hole` `DefId`.
    pub expr_impl: DefId,
    /// Surface hole identifier (`name` from `?name`).
    pub name: Symbol,
    /// Enclosing standalone `zfn` (from `Dtt::ExprKind::Hole<Fn, Enclosing>`).
    pub owner_fn: ZfnId,
    /// Directly enclosing carrier expression (from `Dtt::ExprKind::Hole<Fn, Enclosing>`).
    pub enclosing: HoleEnclosingExpr<'tcx>,
    /// Exact source span of `?name`.
    pub span: Span,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Resolved structural site inside `owner_fn` (populated for local holes).
    pub site: Option<HoleSite<'tcx>>,
    /// Deep-embedded local capture context from `Hole<Caps...>`.
    pub context: Vec<HoleBinding<'tcx>>,
    /// Deep-embedded backwards-inferred `direct` + `indirect` obligations.
    pub goal: HoleGoal<'tcx>,
    /// Deep-embedded solver-validated fill suggestions.
    pub suggestions: HoleSuggestions<'tcx>,
}

/// Analyze every local [`HoleInfo`] in `prog` in place, populating `site`,
/// `context`, `goal`, and `suggestions` purely in the `'tcx` domain.
pub(crate) fn analyze_program_holes<'tcx>(tcx: TyCtxt<'tcx>, prog: &mut Program<'tcx>) {
    let local_ids: Vec<HoleId> = prog.local_holes.clone();
    let mut results = Vec::with_capacity(local_ids.len());
    for hid in local_ids {
        let Some(hole) = prog.holes.get(&hid) else {
            continue;
        };
        let resolved = site::resolve_site(tcx, prog, hole);
        let (context, context_preds) = context::extract_context(tcx, prog, hole, resolved.as_ref());
        let (site, goal) = infer::infer_hole_goal(tcx, prog, hole, resolved);
        let suggestions = suggest::compute_suggestions(
            tcx,
            prog,
            hole.hole_struct,
            site.as_ref(),
            &context,
            &context_preds,
            &goal,
        );
        results.push((hid, site, context, goal, suggestions));
    }
    for (hid, site, context, goal, suggestions) in results {
        if let Some(hole) = prog.holes.get_mut(&hid) {
            hole.site = site;
            hole.context = context;
            hole.goal = goal;
            hole.suggestions = suggestions;
        }
    }
}
