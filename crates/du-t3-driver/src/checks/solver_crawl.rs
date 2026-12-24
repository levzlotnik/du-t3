//! Phase 2B proactive expression miner and recursive trait-solver proof-tree
//! crawler.
//!
//! The miner walks every right-hand-side `Ty<'tcx>` bottom-up (children before
//! parents) and recognizes nested `Dtt::Expr` sub-expressions exclusively
//! through [`Program`]'s `DefId` tables and [`KernelDefs`]. For each mined node
//! it checks the node's own kernel obligations (`HasEval` and `InferType` when
//! an impl exists for the node's ADT) in the enclosing `ParamEnv`.
//!
//! When a root obligation is unsatisfied, the crawler descends the unique
//! impl's instantiated predicates (`compat::unique_impl_obligations`), checking
//! each child obligation with rustc's trait solver and guarding against cyclic
//! predicates and excessive proof depth. Surface cleanliness is verified
//! strictly through `DefId` / `ExprKind` inspection (zero string matching).

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    self, GenericArg, GenericArgKind, Ty, TyCtxt, TyKind, TypeVisitableExt,
};

use crate::compat::{self, CheckVerdict};
use crate::pretty;
use crate::program::{DomainId, ExprKind, KernelDefs, Program};

/// Maximum proof-tree descent before treating the current obligation as the
/// root-cause leaf.
pub(super) const MAX_CRAWL_DEPTH: usize = 16;

/// Maximum nested-type depth explored by the expression miner.
const MAX_MINE_DEPTH: usize = 48;

/// Surface category of a mined `Dtt::Expr` sub-expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MinedClass {
    /// A `zenum` type former (`Dom::AsType<...>`).
    Zenum,
    /// A `zenum` constructor expression.
    ZenumCtor,
    /// A `zstruct` type former (`Dom::AsType<...>`).
    Zstruct,
    /// A `zstruct` data carrier, field projection, or struct literal carrier.
    ZstructData,
    /// An inline struct-literal carrier expression.
    StructCarrier,
    /// A function term token (`AsTerm` / constructor lambda handle).
    Zfn,
    /// A standalone `zfn` application (`Fn<...>`).
    ZfnApp,
    /// A compute-block carrier expression.
    Block,
    /// A nested match carrier expression.
    Match,
    /// A match arm carrier expression.
    MatchArm,
    /// A Pi-motive per-constructor step carrier.
    PiMotiveStep,
    /// A Pi-motive per-constructor lambda witness.
    PiMotiveLam,
    /// A `decl zfn` Pi type former (`Sig::AsType<...>`).
    Pi,
    /// A `decl zfn` Pi lambda value.
    PiLambda,
    /// A higher-order Pi application (`Sig::App<...>`).
    PiApp,
}

impl MinedClass {
    /// Classify a decoded [`ExprKind`] tree, returning `None` for internal
    /// helper kinds that are not part of the userspace expression surface.
    fn from_expr_kind(kind: &ExprKind<'_>) -> Option<Self> {
        match kind {
            ExprKind::Zenum(_) => Some(Self::Zenum),
            ExprKind::ZenumCtor(_) => Some(Self::ZenumCtor),
            ExprKind::Zstruct(_) => Some(Self::Zstruct),
            ExprKind::ZstructData(_) => Some(Self::ZstructData),
            ExprKind::Pi(_) => Some(Self::Pi),
            ExprKind::PiLambda(_) => Some(Self::PiLambda),
            ExprKind::Zfn(_) => Some(Self::Zfn),
            ExprKind::ZfnApp(_) => Some(Self::ZfnApp),
            ExprKind::PiApp(_) => Some(Self::PiApp),
            ExprKind::StructCarrier(_) => Some(Self::StructCarrier),
            ExprKind::Block(_) => Some(Self::Block),
            ExprKind::Match(_) => Some(Self::Match),
            ExprKind::MatchArm(_) => Some(Self::MatchArm),
            ExprKind::PiMotiveStep(_) => Some(Self::PiMotiveStep),
            ExprKind::PiMotiveLam(_) => Some(Self::PiMotiveLam),
            _ => None,
        }
    }

    /// Whether this node is a clause-function or Pi application that can be
    /// let-bound to force canonical evaluation.
    fn is_application(self) -> bool {
        matches!(self, Self::ZfnApp | Self::PiApp | Self::StructCarrier)
    }

    /// Short user-facing noun for this expression category.
    fn noun(self) -> &'static str {
        match self {
            Self::StructCarrier => "struct literal",
            Self::Block | Self::Match | Self::MatchArm => "nested expression",
            Self::PiMotiveStep | Self::PiMotiveLam => "nested expression",
            Self::ZfnApp | Self::PiApp => "nested call",
            _ => "nested expression",
        }
    }

    /// Whether this category carries an evaluation obligation whose unique
    /// impl predicates the crawler can verify proactively.
    fn checks_obligation(self) -> bool {
        matches!(
            self,
            Self::ZfnApp
                | Self::PiApp
                | Self::PiLambda
                | Self::Block
                | Self::Match
                | Self::MatchArm
                | Self::PiMotiveStep
                | Self::PiMotiveLam
        )
    }

    /// Whether this category has a `HasEval` impl in the DTT ABI.
    ///
    /// `Zfn` term tokens and raw `StructCarrier` witnesses are pure
    /// `Dtt::Expr` nodes; their enclosing `Data` carriers own evaluation.
    fn has_has_eval(self) -> bool {
        !matches!(self, Self::Zfn | Self::StructCarrier)
    }
}

/// One mined `Dtt::Expr` sub-expression inside a right-hand-side type.
#[derive(Clone, Debug)]
pub(super) struct MinedNode<'tcx> {
    /// The instantiated sub-expression type.
    pub ty: Ty<'tcx>,
    /// Surface category.
    pub class: MinedClass,
}

/// Leaf obligation found by the proof-tree crawler.
#[derive(Clone, Debug)]
struct LeafCause<'tcx> {
    /// The unsatisfied leaf trait reference.
    trait_ref: ty::TraitRef<'tcx>,
    /// Proof-tree depth at which the leaf was found.
    depth: usize,
    /// Whether the leaf obligation is definitely unsatisfied (vs only
    /// ambiguous along an unnormalized projection).
    definite: bool,
}

/// Root-cause finding returned to the Phase 2B site checks.
#[derive(Clone, Debug)]
pub(super) struct NestedIssue {
    /// Clean userspace rendering of the offending nested expression.
    pub expr: String,
    /// Clean userspace noun (`nested call`, `nested expression`, ...).
    pub noun: &'static str,
    /// Clean expected surface bound when the leaf is a domain judgement.
    pub expected: Option<String>,
    /// Whether the user can fix it by binding the expression in a `let`.
    pub needs_let: bool,
}

/// Mine every nested DTT sub-expression inside `root` in post-order
/// (children before parents).
pub(super) fn mine_nested<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    root: Ty<'tcx>,
) -> Vec<MinedNode<'tcx>> {
    let mut out = Vec::new();
    mine_rec(tcx, prog, root, 0, &mut out);
    out
}

/// Recursively mine children of `ty` before classifying `ty` itself.
fn mine_rec<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
    depth: usize,
    out: &mut Vec<MinedNode<'tcx>>,
) {
    if depth > MAX_MINE_DEPTH {
        return;
    }
    match ty.kind() {
        TyKind::Adt(_, args) => {
            for arg in args.iter() {
                if let GenericArgKind::Type(child) = arg.kind() {
                    mine_rec(tcx, prog, child, depth + 1, out);
                }
            }
        }
        TyKind::Alias(_, alias) => {
            mine_rec(tcx, prog, alias.self_ty(), depth + 1, out);
            for arg in alias.args.iter() {
                if let GenericArgKind::Type(child) = arg.kind() {
                    mine_rec(tcx, prog, child, depth + 1, out);
                }
            }
        }
        TyKind::Tuple(tys) => {
            for child in tys.iter() {
                mine_rec(tcx, prog, child, depth + 1, out);
            }
        }
        TyKind::Array(child, _) | TyKind::Slice(child) => {
            mine_rec(tcx, prog, *child, depth + 1, out);
        }
        TyKind::Ref(_, child, _) | TyKind::RawPtr(child, _) => {
            mine_rec(tcx, prog, *child, depth + 1, out);
        }
        TyKind::FnPtr(sig, _) => {
            let sig = sig.skip_binder();
            for &input in sig.inputs() {
                mine_rec(tcx, prog, input, depth + 1, out);
            }
            mine_rec(tcx, prog, sig.output(), depth + 1, out);
        }
        _ => {}
    }
    if let Some(class) = classify_node(prog, ty) {
        if !out.iter().any(|node| node.ty == ty) {
            out.push(MinedNode { ty, class });
        }
    }
}

/// Recognize a DTT expression node strictly through `Program` / `KernelDefs`
/// `DefId` tables (zero string inspection).
fn classify_node<'tcx>(prog: &Program<'tcx>, ty: Ty<'tcx>) -> Option<MinedClass> {
    let TyKind::Adt(adt, _) = ty.kind() else {
        return None;
    };
    let did = adt.did();
    if let Some(entry) = prog.exprs.get(&did) {
        if let Some(class) = MinedClass::from_expr_kind(&entry.kind) {
            return Some(class);
        }
    }
    if prog.app_struct_to_zfn.contains_key(&did) {
        return Some(MinedClass::ZfnApp);
    }
    if prog.field_proj_to_zstruct.contains_key(&did) || prog.data_to_zstruct.contains_key(&did) {
        return Some(MinedClass::ZstructData);
    }
    if prog.ctor_to_zenum.contains_key(&did) {
        return Some(MinedClass::ZenumCtor);
    }
    if let Some(domain) = prog.as_type_to_domain.get(&did) {
        return match domain {
            DomainId::Zenum(_) => Some(MinedClass::Zenum),
            DomainId::Zstruct(_) => Some(MinedClass::Zstruct),
            DomainId::DeclZfn(_) => Some(MinedClass::Pi),
        };
    }
    if prog
        .decl_zfns
        .values()
        .any(|decl| decl.app_struct == Some(did))
    {
        return Some(MinedClass::PiApp);
    }
    None
}

/// Check every mined nested expression bottom-up and return the first issue
/// whose obligation is definitely unsatisfied in `param_env`.
pub(super) fn diagnose_nested<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    root: Ty<'tcx>,
) -> Option<NestedIssue> {
    if root.has_infer() || root.references_error() || prog.ty_contains_hole(root) {
        return None;
    }
    let mut budget = 256usize;
    for node in mine_nested(tcx, prog, root) {
        if !node.class.checks_obligation() {
            continue;
        }
        if node.ty.has_infer() || node.ty.references_error() || prog.ty_contains_hole(node.ty) {
            continue;
        }
        let TyKind::Adt(adt, _) = node.ty.kind() else {
            continue;
        };
        let adt_did = adt.did();
        let mut roots: Vec<DefId> = Vec::new();
        if node.class.has_has_eval() {
            roots.push(prog.kernel.has_eval_trait);
        }
        if prog.infer_type_impls.iter().any(|imp| {
            matches!(imp.self_ty.kind(), TyKind::Adt(self_adt, _) if self_adt.did() == adt_did)
        }) {
            roots.push(prog.kernel.infer_type);
        }
        for trait_did in roots {
            let trait_ref = ty::TraitRef::new(tcx, trait_did, [GenericArg::from(node.ty)]);
            let verdict = trait_predicate_verdict(tcx, param_env, trait_ref);
            if matches!(verdict, CheckVerdict::Overflow) {
                continue;
            }
            if matches!(verdict, CheckVerdict::OkOrAmbig)
                && (!matches!(node.class, MinedClass::ZfnApp | MinedClass::PiApp)
                    || compat::predicate_must_hold(tcx, param_env, trait_predicate(tcx, trait_ref)))
            {
                continue;
            }
            let leaf = crawl(
                tcx,
                prog,
                param_env,
                trait_ref,
                0,
                matches!(verdict, CheckVerdict::Unsatisfied),
                &mut Vec::new(),
                &mut budget,
            );
            if !leaf.definite {
                continue;
            }
            return Some(render_issue(tcx, prog, &node, &leaf));
        }
    }
    None
}

/// Construct a positive trait predicate for `trait_ref`.
fn trait_predicate<'tcx>(
    tcx: TyCtxt<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
) -> ty::Predicate<'tcx> {
    let pred = ty::Binder::dummy(ty::PredicateKind::Clause(ty::ClauseKind::Trait(
        ty::TraitPredicate {
            trait_ref,
            polarity: ty::PredicatePolarity::Positive,
        },
    )));
    tcx.mk_predicate(pred)
}

/// Evaluate one trait predicate in `param_env`.
fn trait_predicate_verdict<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
) -> CheckVerdict {
    if trait_ref.has_infer() {
        return CheckVerdict::OkOrAmbig;
    }
    compat::check_predicate(tcx, param_env, trait_predicate(tcx, trait_ref))
}

/// Recursively crawl a known-unsatisfied `trait_ref` down the unique impl's
/// instantiated predicates, returning the deepest unsatisfied surface leaf.
#[allow(clippy::too_many_arguments)]
fn crawl<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
    depth: usize,
    definite_here: bool,
    visited: &mut Vec<ty::TraitRef<'tcx>>,
    budget: &mut usize,
) -> LeafCause<'tcx> {
    let leaf_here = LeafCause {
        trait_ref,
        depth,
        definite: definite_here && is_surface_cause(prog, trait_ref),
    };
    if depth >= MAX_CRAWL_DEPTH
        || *budget == 0
        || visited.contains(&trait_ref)
        || trait_has_hole(prog, trait_ref)
    {
        return leaf_here;
    }
    let Some(predicates) = compat::unique_impl_obligations(tcx, param_env, trait_ref) else {
        return leaf_here;
    };
    visited.push(trait_ref);
    let mut best: Option<LeafCause<'tcx>> = None;
    for clause in predicates {
        if *budget == 0 {
            break;
        }
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        let child = tp.trait_ref;
        if child.has_infer() || child.references_error() || trait_has_hole(prog, child) {
            continue;
        }
        *budget = budget.saturating_sub(1);
        let verdict = compat::check_predicate(tcx, param_env, clause.as_predicate());
        if matches!(verdict, CheckVerdict::Overflow) {
            continue;
        }
        if matches!(verdict, CheckVerdict::OkOrAmbig)
            && compat::predicate_must_hold(tcx, param_env, clause.as_predicate())
        {
            continue;
        }
        let found = crawl(
            tcx,
            prog,
            param_env,
            child,
            depth + 1,
            matches!(verdict, CheckVerdict::Unsatisfied),
            visited,
            budget,
        );
        if !found.definite {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|current| found.depth >= current.depth)
        {
            best = Some(found);
        }
    }
    visited.pop();
    best.unwrap_or(leaf_here)
}

/// Whether `trait_ref` is a userspace-visible domain judgement that can be
/// rendered cleanly as the root cause of a nested-expression failure.
fn is_surface_cause(prog: &Program<'_>, trait_ref: ty::TraitRef<'_>) -> bool {
    let did = trait_ref.def_id;
    prog.value_to_domain.contains_key(&did)
        || prog.canonical_to_domain.contains_key(&did)
        || prog.term_to_domain.contains_key(&did)
        || did == prog.kernel.is_def_eq
}

/// Whether `trait_ref`'s self type or arguments contain a hole.
fn trait_has_hole<'tcx>(prog: &Program<'tcx>, trait_ref: ty::TraitRef<'tcx>) -> bool {
    prog.ty_contains_hole(trait_ref.self_ty())
        || trait_ref
            .args
            .types()
            .any(|ty| prog.ty_contains_hole(ty))
}

/// Render the mined node and crawler leaf into a clean userspace issue.
fn render_issue<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    node: &MinedNode<'tcx>,
    leaf: &LeafCause<'tcx>,
) -> NestedIssue {
    let expr = clean_expr(tcx, prog, node);
    let domain_bound = domain_judgement_expected(tcx, prog, leaf.trait_ref);
    if let Some(expected) = domain_bound {
        let needs_let = node.class.is_application();
        return NestedIssue {
            expr,
            noun: node.class.noun(),
            expected: Some(expected),
            needs_let,
        };
    }
    NestedIssue {
        expr,
        noun: node.class.noun(),
        expected: None,
        needs_let: true,
    }
}

/// Whether `ty` renders cleanly in userspace syntax without leaking internal
/// ABI carriers or un-folded kernel projections, verified strictly by `DefId`
/// and [`ExprKind`] (zero string matching).
fn ty_is_surface_clean<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, ty: Ty<'tcx>) -> bool {
    if ty.has_infer() || ty.references_error() {
        return false;
    }
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            let did = adt.did();
            if did == prog.kernel.dtt_evaluator {
                return false;
            }
            if let Some(entry) = prog.exprs.get(&did) {
                if !matches!(
                    entry.kind,
                    ExprKind::Zenum(_)
                        | ExprKind::ZenumCtor(_)
                        | ExprKind::Zstruct(_)
                        | ExprKind::ZstructData(_)
                        | ExprKind::Pi(_)
                        | ExprKind::PiLambda(_)
                        | ExprKind::Zfn(_)
                        | ExprKind::ZfnApp(_)
                        | ExprKind::PiApp(_)
                ) {
                    return false;
                }
            }
            args.types()
                .all(|child| ty_is_surface_clean(tcx, prog, child))
        }
        TyKind::Alias(_, alias) => {
            let ty::AliasTyKind::Projection { def_id: assoc } = alias.kind else {
                return false;
            };
            let trait_id = tcx.parent(assoc);
            if assoc == prog.kernel.nf_assoc {
                let TyKind::Adt(self_adt, self_args) = alias.self_ty().kind() else {
                    return false;
                };
                let folded_app = prog.app_struct_to_zfn.contains_key(&self_adt.did())
                    || prog
                        .exprs
                        .get(&self_adt.did())
                        .is_some_and(|e| matches!(e.kind, ExprKind::PiApp(_)));
                return folded_app
                    && self_args
                        .types()
                        .all(|child| ty_is_surface_clean(tcx, prog, child));
            }
            if matches!(
                alias.self_ty().kind(),
                TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator
            ) {
                let is_zfn_cc = tcx
                    .opt_parent(trait_id)
                    .is_some_and(|pm| prog.zfns.contains_key(&crate::program::ZfnId(pm)));
                return is_zfn_cc
                    && alias
                        .args
                        .iter()
                        .skip(1)
                        .filter_map(GenericArg::as_type)
                        .all(|child| ty_is_surface_clean(tcx, prog, child));
            }
            if prog.intro_to_domain.contains_key(&trait_id)
                || prog.elim_to_domain.contains_key(&trait_id)
            {
                return ty_is_surface_clean(tcx, prog, alias.self_ty());
            }
            if let Some(&bid) = prog.compute_block_to_block.get(&trait_id) {
                return prog.blocks.get(&bid).is_some_and(|b| b.return_assoc != assoc);
            }
            if prog.match_input_to_match.contains_key(&trait_id) {
                return true;
            }
            false
        }
        TyKind::Tuple(tys) => tys.iter().all(|child| ty_is_surface_clean(tcx, prog, child)),
        TyKind::Array(child, _) | TyKind::Slice(child) => ty_is_surface_clean(tcx, prog, *child),
        TyKind::Ref(_, child, _) | TyKind::RawPtr(child, _) => {
            ty_is_surface_clean(tcx, prog, *child)
        }
        _ => true,
    }
}

/// Render a mined node in clean userspace syntax using `Program` surface paths.
fn clean_expr<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    node: &MinedNode<'tcx>,
) -> String {
    if ty_is_surface_clean(tcx, prog, node.ty) {
        return pretty::pretty_ty(tcx, prog, node.ty);
    }
    if let TyKind::Adt(adt, _) = node.ty.kind() {
        let did = adt.did();
        let display_did = prog
            .app_struct_to_zfn
            .get(&did)
            .map(|&zid| prog.zfn_display_def_id(zid))
            .unwrap_or(did);
        let is_surface_adt = prog.app_struct_to_zfn.contains_key(&did)
            || prog.ctor_to_zenum.contains_key(&did)
            || prog.as_type_to_domain.contains_key(&did)
            || prog.field_proj_to_zstruct.contains_key(&did)
            || prog.data_to_zstruct.contains_key(&did)
            || prog
                .decl_zfns
                .values()
                .any(|decl| decl.app_struct == Some(did));
        if is_surface_adt {
            return pretty::clean_def_path(tcx, display_did);
        }
    }
    node.class.noun().to_string()
}

/// Map a leaf domain judgement trait back to clean surface `Domain::Value`
/// syntax, or `None` when the leaf is an internal evaluation/kernel marker.
fn domain_judgement_expected<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
) -> Option<String> {
    let did = trait_ref.def_id;
    if is_marker_obligation(&prog.kernel, trait_ref) {
        return None;
    }
    if let Some(domain_id) = prog.value_to_domain.get(&did).copied() {
        let dom = prog.domain(domain_id)?;
        return Some(format!("{}::Value", pretty::clean_def_path(tcx, dom.mod_id())));
    }
    if let Some(domain_id) = prog.canonical_to_domain.get(&did).copied() {
        let dom = prog.domain(domain_id)?;
        return Some(format!("{}::Value", pretty::clean_def_path(tcx, dom.mod_id())));
    }
    if let Some(domain_id) = prog.term_to_domain.get(&did).copied() {
        let dom = prog.domain(domain_id)?;
        return Some(format!("{}::Term", pretty::clean_def_path(tcx, dom.mod_id())));
    }
    if did == prog.kernel.is_def_eq {
        if let Some(target) = trait_ref.args.types().nth(1) {
            if ty_is_surface_clean(tcx, prog, target) {
                let rendered = pretty::pretty_ty(tcx, prog, target);
                return Some(format!("OfType<{rendered}>"));
            }
        }
    }
    None
}

/// Return every global `Dtt::*` marker trait `DefId` from [`KernelDefs`].
///
/// The 27 markers are the uniform kernel supertraits attached to every domain
/// judgement and helper trait across `zenum`, `zstruct`, `zfn`, and
/// `decl zfn` Pi signatures. The crawler uses this table to distinguish
/// kernel-marker obligations from userspace judgement traits without any
/// string inspection.
pub(super) fn marker_trait_def_ids(kernel: &KernelDefs) -> [DefId; 27] {
    [
        kernel.dtt_can_compute,
        kernel.dtt_intro,
        kernel.dtt_elim,
        kernel.dtt_small_elim,
        kernel.dtt_large_elim,
        kernel.dtt_canonical,
        kernel.dtt_term,
        kernel.dtt_value,
        kernel.dtt_motive,
        kernel.dtt_small_motive,
        kernel.dtt_large_motive,
        kernel.dtt_matcher,
        kernel.dtt_small_matcher,
        kernel.dtt_large_matcher,
        kernel.dtt_larger_type,
        kernel.dtt_large_infer,
        kernel.dtt_interface,
        kernel.dtt_pi_interface,
        kernel.dtt_pi_arg,
        kernel.dtt_pi_apply_where,
        kernel.dtt_compute_block,
        kernel.dtt_compute_block_layer,
        kernel.dtt_match_input,
        kernel.dtt_arm_check,
        kernel.dtt_return_check,
        kernel.dtt_below_motive_family,
        kernel.dtt_brec_step,
    ]
}

/// Whether `trait_did` is one of the 27 global `Dtt::*` marker traits.
fn is_marker_trait(kernel: &KernelDefs, trait_did: DefId) -> bool {
    marker_trait_def_ids(kernel).contains(&trait_did)
}

/// Whether `trait_ref` names one of the 27 global `Dtt::*` marker subtraits.
pub(super) fn is_marker_obligation<'tcx>(
    kernel: &KernelDefs,
    trait_ref: ty::TraitRef<'tcx>,
) -> bool {
    is_marker_trait(kernel, trait_ref.def_id)
}
