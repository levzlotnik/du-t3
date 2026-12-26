//! Phase 1 `DriverCollect` implementations for standalone `zfn`s, `_block_k`
//! compute blocks, `_struct_k` struct literals, `_match_k` captures (across
//! all four `MatchKind`s: `Small`, `SmallBelow`, `Large`, `LargeBelow`),
//! Pi signature attachments, and `holes::<name>` typed holes — pure
//! `&CollectCtx` inputs, zero `&mut`, zero trait-name string lookups.

use std::collections::{HashMap, HashSet};

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;
use crate::holes::{HoleGoal, HoleInfo, HoleSuggestions};
use crate::program::expr_kind::{
    BRecStepImplExpr, BlockExpr, HoleExpr, MatcherExpr, StructCarrierExpr, ZfnAppExpr, ZfnTermExpr,
};
use crate::program::ids::{
    AttachmentId, BlockId, DomainId, HoleId, MatchId, MatchKind, MatchOwner, MatchScrut,
    StructLitId, ZfnBody, ZfnId, ZfnTarget,
};
use crate::program::types::{
    AbiError, ArmDef, AttachmentDef, BlockDef, DuplicateArm, MatchDef, StructLitDef, ZfnDef,
};

use super::{CollectCtx, Collected, DriverCollect};

impl<'tcx> DriverCollect<'tcx> for ZfnDef {
    type Id = ZfnId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<ZfnId, Self> {
        let mut app_by_zfn: HashMap<ZfnId, DefId> = HashMap::new();
        for (_, a) in ctx.exprs_of::<ZfnAppExpr<'tcx>>() {
            if let Some(zid) = a.fn_term.target.as_zfn() {
                app_by_zfn.entry(zid).or_insert(a.def_id);
            }
        }

        let mut items = HashMap::new();
        for (_, e) in ctx.exprs_of::<ZfnTermExpr<'tcx>>() {
            let ZfnTarget::Standalone(zfn_id) = e.target else {
                continue;
            };
            if items.contains_key(&zfn_id) {
                continue;
            }
            let mod_id = zfn_id.0;
            let app_struct = app_by_zfn.get(&zfn_id).copied();
            let surface_alias = app_struct.and_then(|app_did| {
                let parent_mod = tcx.opt_parent(mod_id)?;
                if tcx.def_kind(parent_mod) != DefKind::Mod {
                    return None;
                }
                compat::module_children(tcx, parent_mod)
                    .into_iter()
                    .find_map(|(_, did, kind)| {
                        if kind != DefKind::TyAlias || tcx.opt_parent(did) != Some(parent_mod) {
                            return None;
                        }
                        let ty = compat::type_of(tcx, did);
                        matches!(ty.kind(), TyKind::Adt(adt, _) if adt.did() == app_did)
                            .then_some(did)
                    })
            });
            let display_did = surface_alias.or(app_struct).unwrap_or(mod_id);
            let return_check_trait = ctx
                .global_traits
                .return_checks
                .get(&mod_id)
                .map(|r| r.def_id);

            let mut eval_impl = None;
            let mut return_check_impl = None;
            if let Some(local_mod) = mod_id.as_local() {
                for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                    if !tcx.impl_is_of_trait(impl_local) {
                        continue;
                    }
                    let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
                    let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() else {
                        continue;
                    };
                    if Some(self_adt.did()) != app_struct {
                        continue;
                    }
                    if trait_ref.def_id == ctx.kernel.has_eval_trait {
                        eval_impl = Some(impl_local);
                    } else if Some(trait_ref.def_id) == return_check_trait {
                        return_check_impl = Some(impl_local);
                    }
                }
            }

            let mut step_alias = None;
            for (_, did, kind) in compat::module_children(tcx, mod_id) {
                if tcx.opt_parent(did) != Some(mod_id) {
                    continue;
                }
                if kind == DefKind::TyAlias && step_alias.is_none() {
                    step_alias = Some(did);
                }
            }

            let infer_impl = app_struct.and_then(|a| ctx.ctor_infer_map.get(&a).copied());
            let normal_form_impl = eval_impl
                .map(LocalDefId::to_def_id)
                .or_else(|| app_struct.and_then(|a| ctx.normal_form_map.get(&a).copied()));
            let intro_impl = app_struct.and_then(|a| ctx.intro_impl_map.get(&a).copied());
            let type_impl = app_struct.and_then(|a| ctx.type_impl_map.get(&a).copied());

            items.insert(
                zfn_id,
                ZfnDef {
                    id: zfn_id,
                    name: tcx.item_name(display_did),
                    span: tcx.def_span(display_did),
                    is_local: mod_id.is_local(),
                    as_term: e.def_id,
                    app_struct,
                    surface_alias,
                    infer_impl,
                    normal_form_impl,
                    intro_impl,
                    type_impl,
                    step_alias,
                    return_check_trait,
                    body: ZfnBody::Direct {
                        eval_impl,
                        return_check_impl,
                    },
                    matches: Vec::new(),
                    blocks: Vec::new(),
                    struct_lits: Vec::new(),
                    holes: Vec::new(),
                },
            );
        }

        Collected {
            items,
            errors: Vec::new(),
        }
    }
}

impl<'tcx> DriverCollect<'tcx> for BlockDef<'tcx> {
    type Id = BlockId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<BlockId, Self> {
        let mut items = HashMap::new();
        let mut errors = Vec::new();
        for (_, b) in ctx.exprs_of::<BlockExpr<'tcx>>() {
            if !b.def_id.is_local() {
                continue;
            }
            let Some(owner_fn) = b.owner.target.as_zfn() else {
                continue;
            };
            let mod_def = tcx.parent(b.def_id);
            let bid = BlockId(mod_def);
            if items.contains_key(&bid) {
                continue;
            }
            let Some(mod_local) = mod_def.as_local() else {
                continue;
            };
            let span = tcx.def_span(mod_local);
            let Some(cb) = ctx.global_traits.compute_blocks.get(&mod_def) else {
                errors.push(AbiError {
                    span,
                    message: format!(
                        "[dtt] malformed compute block `{}`: missing `Block__CanCall` subtrait of `Dtt::ComputeBlock`",
                        compat::clean_def_path(tcx, mod_def)
                    ),
                });
                continue;
            };
            for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
                if !tcx.impl_is_of_trait(impl_local) {
                    continue;
                }
                let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
                if trait_ref.def_id != cb.def_id {
                    continue;
                }
                let carrier_args = match trait_ref.self_ty().kind() {
                    TyKind::Adt(adt, _) if adt.did() == ctx.kernel.dtt_evaluator => {
                        compat::term_args(&trait_ref.args.as_slice()[1..])
                    }
                    TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
                    _ => &[],
                };
                items.insert(
                    bid,
                    BlockDef {
                        id: bid,
                        owner_fn,
                        span,
                        compute_trait: cb.def_id,
                        capture_trait: cb.capture_trait,
                        return_assoc: cb.return_assoc,
                        impl_def_id: impl_local,
                        carrier_args,
                        let_names: cb.let_names.clone(),
                    },
                );
                break;
            }
        }
        Collected { items, errors }
    }
}

impl<'tcx> DriverCollect<'tcx> for StructLitDef<'tcx> {
    type Id = StructLitId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<StructLitId, Self> {
        let mut items = HashMap::new();
        for (_, sc) in ctx.exprs_of::<StructCarrierExpr<'tcx>>() {
            if !sc.def_id.is_local() {
                continue;
            }
            let mod_def = tcx.parent(sc.def_id);
            let sid = StructLitId(mod_def);
            if items.contains_key(&sid) {
                continue;
            }
            let Some(owner_fn) = ctx.enclosing_zfn(tcx, mod_def) else {
                continue;
            };
            let Some(zs) = ctx.zstructs.get(&sc.of.mod_id) else {
                continue;
            };
            let Some(mod_local) = mod_def.as_local() else {
                continue;
            };
            for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
                if !tcx.impl_is_of_trait(impl_local) {
                    continue;
                }
                let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
                if trait_ref.def_id != zs.iface {
                    continue;
                }
                let carrier_args = match trait_ref.self_ty().kind() {
                    TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
                    _ => &[],
                };
                items.insert(
                    sid,
                    StructLitDef {
                        id: sid,
                        owner_fn,
                        span: tcx.def_span(mod_local),
                        target_dom: sc.of.mod_id,
                        iface_trait_ref: trait_ref,
                        impl_def_id: impl_local,
                        carrier_args,
                    },
                );
                break;
            }
        }
        Collected {
            items,
            errors: Vec::new(),
        }
    }
}

impl<'tcx> DriverCollect<'tcx> for AttachmentDef<'tcx> {
    type Id = AttachmentId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<AttachmentId, Self> {
        let mut zfn_terms_by_did: HashMap<DefId, &ZfnTermExpr<'tcx>> = HashMap::new();
        for (_, zt) in ctx.exprs_of::<ZfnTermExpr<'tcx>>() {
            zfn_terms_by_did.entry(zt.def_id).or_insert(zt);
        }

        let mut items = HashMap::new();
        for sig in ctx.decl_zfns.values() {
            for impl_id in tcx.all_impls(sig.iface) {
                let tr = compat::impl_trait_ref(tcx, impl_id);
                let TyKind::Adt(target_adt, _) = tr.self_ty().kind() else {
                    continue;
                };
                let Some(&zt) = zfn_terms_by_did.get(&target_adt.did()) else {
                    continue;
                };
                let aid = AttachmentId(impl_id);
                items.entry(aid).or_insert(AttachmentDef {
                    id: aid,
                    sig_id: sig.id,
                    target: zt.target,
                    lambda_def: target_adt.did(),
                    iface_impl: impl_id,
                    is_local: impl_id.is_local(),
                    span: tcx.def_span(impl_id),
                    fn_term_ty: zt.ty,
                });
            }
        }
        Collected {
            items,
            errors: Vec::new(),
        }
    }
}

impl<'tcx> DriverCollect<'tcx> for HoleInfo<'tcx> {
    type Id = HoleId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<HoleId, Self> {
        let mut items = HashMap::new();
        for (entry, h) in ctx.exprs_of::<HoleExpr<'tcx>>() {
            let Some(owner_fn) = h.owner.target.as_zfn() else {
                continue;
            };
            let hole_mod = tcx.parent(h.def_id);
            let hid = HoleId(hole_mod);
            if items.contains_key(&hid) {
                continue;
            }
            items.insert(
                hid,
                HoleInfo {
                    id: hid,
                    hole_struct: h.def_id,
                    expr_impl: entry.impl_def_id,
                    name: h.name,
                    owner_fn,
                    enclosing: (*h.enclosing).clone(),
                    span: compat::hole_surface_span(tcx, tcx.def_span(h.def_id)),
                    is_local: h.def_id.is_local(),
                    site: None,
                    context: Vec::new(),
                    goal: HoleGoal::default(),
                    suggestions: HoleSuggestions::default(),
                },
            );
        }
        Collected {
            items,
            errors: Vec::new(),
        }
    }
}

impl<'tcx> DriverCollect<'tcx> for MatchDef<'tcx> {
    type Id = MatchId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<MatchId, Self> {
        let mut candidates: Vec<(MatchId, DefId, DomainId, MatchKind)> = Vec::new();
        let mut seen_mods: HashSet<DefId> = HashSet::new();

        for &(mid, matcher_did, dom_id) in &ctx.ill_formed_matchers {
            if seen_mods.insert(mid.0) {
                candidates.push((mid, matcher_did, dom_id, MatchKind::Small));
            }
        }

        for (_, step) in ctx.exprs_of::<BRecStepImplExpr<'tcx>>() {
            if !step.def_id.is_local() {
                continue;
            }
            let match_mod = tcx.parent(step.def_id);
            if ctx.enclosing_zfn(tcx, match_mod).is_none() {
                continue;
            }
            if !seen_mods.insert(match_mod) {
                continue;
            }
            let kind = if ctx.global_traits.arm_checks.contains_key(&match_mod) {
                MatchKind::SmallBelow
            } else {
                MatchKind::LargeBelow
            };
            candidates.push((
                MatchId(match_mod),
                step.def_id,
                step.motive.dom.domain_id(),
                kind,
            ));
        }

        for (_, m) in ctx.exprs_of::<MatcherExpr<'tcx>>() {
            if !m.def_id.is_local() {
                continue;
            }
            let match_mod = tcx.parent(m.def_id);
            if ctx.enclosing_zfn(tcx, match_mod).is_none() {
                continue;
            }
            if !seen_mods.insert(match_mod) {
                continue;
            }
            let kind = if m.motive.is_default_motive() {
                MatchKind::Large
            } else if ctx.global_traits.arm_checks.contains_key(&match_mod)
                || ctx.global_traits.match_inputs.contains_key(&match_mod)
                || ctx.global_traits.can_computes_by_mod.contains_key(&match_mod)
            {
                MatchKind::Small
            } else {
                MatchKind::LargeBelow
            };
            candidates.push((MatchId(match_mod), m.def_id, m.domain_id(), kind));
        }

        let known_match_mods: HashSet<DefId> =
            candidates.iter().map(|(mid, _, _, _)| mid.0).collect();

        let mut items = HashMap::new();
        for (mid, matcher_struct, scrut_dom, kind) in candidates {
            if items.contains_key(&mid) {
                continue;
            }
            let Some(root_fn) = ctx.enclosing_zfn(tcx, mid.0) else {
                continue;
            };
            let owner = resolve_match_owner(tcx, ctx, &known_match_mods, mid.0, root_fn);
            if let Some(m) = collect_one_match(
                tcx,
                ctx,
                mid,
                kind,
                matcher_struct,
                root_fn,
                owner,
                scrut_dom,
            ) {
                items.insert(mid, m);
            }
        }
        Collected {
            items,
            errors: Vec::new(),
        }
    }
}

/// Resolve the immediate [`MatchOwner`] of `match_mod` from already-collected
/// module tables.
fn resolve_match_owner(
    tcx: TyCtxt<'_>,
    ctx: &CollectCtx<'_>,
    known_match_mods: &HashSet<DefId>,
    match_mod: DefId,
    root_fn: ZfnId,
) -> MatchOwner {
    let parent = tcx.parent(match_mod);
    if ctx.zfns.contains_key(&ZfnId(parent)) {
        MatchOwner::Zfn(ZfnId(parent))
    } else if known_match_mods.contains(&parent) {
        MatchOwner::Match(MatchId(parent))
    } else if ctx.blocks.contains_key(&BlockId(parent)) {
        MatchOwner::Block(BlockId(parent))
    } else if ctx.struct_lits.contains_key(&StructLitId(parent)) {
        MatchOwner::StructLit(StructLitId(parent))
    } else {
        MatchOwner::Zfn(root_fn)
    }
}

/// Find the `Motive` associated type `DefId` on `dom_matcher_trait` (or
/// `below::BRecStep`) — the associated type whose item bound targets
/// `target_motive_trait` (works for both 0-param and GAT index-parameterized
/// `Motive` items).
pub(super) fn matcher_motive_assoc(
    tcx: TyCtxt<'_>,
    dom_matcher_trait: DefId,
    target_motive_trait: DefId,
) -> Option<DefId> {
    compat::assoc_items(tcx, dom_matcher_trait)
        .into_iter()
        .find(|(_, assoc_did, kind)| {
            if !matches!(kind, ty::AssocKind::Type { .. }) {
                return false;
            }
            let id_args = ty::GenericArgs::identity_for_item(tcx, *assoc_did);
            compat::item_bounds(tcx, *assoc_did, id_args)
                .iter()
                .any(|c| {
                    matches!(
                        c.kind().skip_binder(),
                        ty::ClauseKind::Trait(tp) if tp.def_id() == target_motive_trait
                    )
                })
        })
        .map(|(_, did, _)| did)
}

/// Resolve domain traits needed to inspect a `_match_k` of kind `kind`.
struct MatchDomTraits {
    /// Expected trait implemented by `_match_k::Matcher` or `_match_k::StepImpl`.
    impl_trait: DefId,
    /// Target motive trait for skipping `type Motive` on `impl_trait`.
    motive_bound: DefId,
    /// Optional `Dom::below::MotiveFamily` trait (for `SmallBelow` / `LargeBelow`).
    motive_fam_trait: Option<DefId>,
    /// Optional `Dom::elim::large::LargeInfer` trait (for `LargeBelow`).
    large_infer_trait: Option<DefId>,
    /// Declared index names on the domain (for mapping `Motive` GAT params).
    dom_indices: Vec<Symbol>,
}

fn match_dom_traits(ctx: &CollectCtx<'_>, scrut_dom: DomainId, kind: MatchKind) -> Option<MatchDomTraits> {
    match scrut_dom {
        DomainId::Zenum(id) => {
            let z = ctx.zenums.get(&id)?;
            let (impl_trait, motive_bound, motive_fam_trait) = match kind {
                MatchKind::Small => (z.small_matcher_trait, z.small_motive_trait, None),
                MatchKind::Large => (z.large_matcher_trait?, z.large_motive_trait?, None),
                MatchKind::SmallBelow => (
                    z.below_brec_step?,
                    z.below_motive_family?,
                    z.below_motive_family,
                ),
                MatchKind::LargeBelow => {
                    if let (Some(step), Some(mf)) = (z.below_brec_step, z.below_motive_family) {
                        (step, mf, Some(mf))
                    } else {
                        (z.small_matcher_trait, z.small_motive_trait, None)
                    }
                }
            };
            Some(MatchDomTraits {
                impl_trait,
                motive_bound,
                motive_fam_trait,
                large_infer_trait: z.large_infer_trait,
                dom_indices: z.indices.clone(),
            })
        }
        DomainId::Zstruct(id) => {
            let s = ctx.zstructs.get(&id)?;
            let (impl_trait, motive_bound) = match kind {
                MatchKind::Large => (s.large_matcher_trait?, s.large_motive_trait?),
                _ => (s.small_matcher_trait, s.small_motive_trait),
            };
            Some(MatchDomTraits {
                impl_trait,
                motive_bound,
                motive_fam_trait: None,
                large_infer_trait: s.large_infer_trait,
                dom_indices: Vec::new(),
            })
        }
        DomainId::DeclZfn(id) => {
            let d = ctx.decl_zfns.get(&id)?;
            let (impl_trait, motive_bound) = match kind {
                MatchKind::Large => (d.large_matcher_trait?, d.large_motive_trait?),
                _ => (d.small_matcher_trait?, d.small_motive_trait?),
            };
            Some(MatchDomTraits {
                impl_trait,
                motive_bound,
                motive_fam_trait: None,
                large_infer_trait: d.large_infer_trait,
                dom_indices: Vec::new(),
            })
        }
    }
}

/// Extract the bound ATB index symbols from a `Motive` associated type item
/// inside `matcher_impl` or `motive_fam_impl`.
fn extract_match_atbs(
    tcx: TyCtxt<'_>,
    impl_did: DefId,
    motive_assoc_did: Option<DefId>,
    dom_indices: &[Symbol],
) -> Vec<Symbol> {
    let Some(motive_item) = tcx
        .associated_items(impl_did)
        .in_definition_order()
        .find(|item| {
            matches!(item.kind, ty::AssocKind::Type { .. })
                && motive_assoc_did.is_none_or(|d| item.trait_item_def_id() == Some(d))
        })
    else {
        return Vec::new();
    };
    let gat_params: Vec<Symbol> = tcx
        .generics_of(motive_item.def_id)
        .own_params
        .iter()
        .filter(|p| !matches!(p.kind, ty::GenericParamDefKind::Lifetime))
        .map(|p| p.name)
        .collect();
    if !dom_indices.is_empty() && gat_params.len() == dom_indices.len() {
        return dom_indices.to_vec();
    }
    gat_params
}

/// Collect one local `_match_k` capture module strictly by typed `DefId`.
#[allow(clippy::too_many_arguments)]
fn collect_one_match<'tcx>(
    tcx: TyCtxt<'tcx>,
    ctx: &CollectCtx<'tcx>,
    id: MatchId,
    kind: MatchKind,
    matcher_struct: DefId,
    root_fn: ZfnId,
    owner: MatchOwner,
    scrut_dom: DomainId,
) -> Option<MatchDef<'tcx>> {
    let mod_id = id.0;
    let local_mod = mod_id.as_local()?;
    let mut mdt = match_dom_traits(ctx, scrut_dom, kind)?;
    let input_trait = ctx.global_traits.match_inputs.get(&mod_id).map(|m| m.def_id);
    let arm_check_trait = ctx.global_traits.arm_checks.get(&mod_id).map(|a| a.def_id);

    let small_matcher_for_dom = match scrut_dom {
        DomainId::Zenum(zid) => ctx.zenums.get(&zid).map(|z| z.small_matcher_trait),
        DomainId::Zstruct(sid) => ctx.zstructs.get(&sid).map(|s| s.small_matcher_trait),
        DomainId::DeclZfn(did) => ctx.decl_zfns.get(&did).and_then(|d| d.small_matcher_trait),
    };
    let small_motive_for_dom = match scrut_dom {
        DomainId::Zenum(zid) => ctx.zenums.get(&zid).map(|z| z.small_motive_trait),
        DomainId::Zstruct(sid) => ctx.zstructs.get(&sid).map(|s| s.small_motive_trait),
        DomainId::DeclZfn(did) => ctx.decl_zfns.get(&did).and_then(|d| d.small_motive_trait),
    };

    let mut matcher_impl = None;
    let mut motive_fam_impl = None;
    let mut arm_input_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_eval_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_check_impls: HashMap<DefId, LocalDefId> = HashMap::new();
    let mut arm_large_infer_impls: HashMap<DefId, LocalDefId> = HashMap::new();
    let mut arm_infer_impls: HashMap<DefId, DefId> = HashMap::new();

    for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        let tr_did = trait_ref.def_id;
        let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() else {
            continue;
        };
        let self_did = self_adt.did();
        let self_parent = tcx.parent(self_did);

        if tr_did == mdt.impl_trait && self_did == matcher_struct {
            matcher_impl = Some(impl_local);
        } else if kind == MatchKind::LargeBelow
            && Some(tr_did) == small_matcher_for_dom
            && self_did == matcher_struct
        {
            matcher_impl = Some(impl_local);
            mdt.impl_trait = tr_did;
            if let Some(sm) = small_motive_for_dom {
                mdt.motive_bound = sm;
            }
        } else if Some(tr_did) == mdt.motive_fam_trait && self_parent == mod_id {
            motive_fam_impl = Some(impl_local);
        } else if tr_did == ctx.kernel.has_eval_trait && self_parent == mod_id {
            arm_eval_impls.entry(self_did).or_default().push(impl_local);
        } else if tr_did == ctx.kernel.infer_type && self_parent == mod_id {
            arm_infer_impls.insert(self_did, impl_local.to_def_id());
        } else if Some(tr_did) == input_trait && self_parent == mod_id {
            arm_input_impls.entry(self_did).or_default().push(impl_local);
        } else if Some(tr_did) == arm_check_trait && self_parent == mod_id {
            arm_check_impls.entry(self_did).or_insert(impl_local);
        } else if Some(tr_did) == mdt.large_infer_trait && self_parent == mod_id {
            arm_large_infer_impls.entry(self_did).or_insert(impl_local);
        }
    }

    let motive_assoc_did = matcher_motive_assoc(tcx, mdt.impl_trait, mdt.motive_bound);
    let match_atbs = if let Some(mf_impl) = motive_fam_impl {
        let mf_motive_assoc = mdt
            .motive_fam_trait
            .and_then(|mf| small_motive_for_dom.and_then(|sm| matcher_motive_assoc(tcx, mf, sm)));
        extract_match_atbs(tcx, mf_impl.to_def_id(), mf_motive_assoc, &mdt.dom_indices)
    } else if let Some(mimpl) = matcher_impl {
        extract_match_atbs(tcx, mimpl.to_def_id(), motive_assoc_did, &mdt.dom_indices)
    } else {
        Vec::new()
    };

    let scrut = recover_match_scrut(tcx, input_trait, matcher_struct);
    let scrut_input_name = scrut.input_name();

    let mut arms = Vec::new();
    let mut duplicate_arms = Vec::new();
    if let Some(mimpl) = matcher_impl {
        for item in tcx
            .associated_items(mimpl.to_def_id())
            .in_definition_order()
        {
            if !matches!(item.kind, ty::AssocKind::Type { .. }) {
                continue;
            }
            if motive_assoc_did.is_some() && item.trait_item_def_id() == motive_assoc_did {
                continue;
            }
            let ctor_name = item.name();
            let rhs_ty = compat::type_of(tcx, item.def_id);

            if kind == MatchKind::Large {
                arms.push(ArmDef {
                    name: ctor_name,
                    arm_struct: None,
                    span: tcx.def_span(item.def_id),
                    scrut_ty: None,
                    input_impl: None,
                    eval_impl: None,
                    arm_check_impl: None,
                    large_infer_impl: None,
                    infer_impl: None,
                    large_rhs_ty: Some(rhs_ty),
                });
                continue;
            }

            let TyKind::Adt(rhs_adt, _) = rhs_ty.kind() else {
                continue;
            };
            let arm_struct = rhs_adt.did();

            if kind == MatchKind::LargeBelow {
                arms.push(ArmDef {
                    name: ctor_name,
                    arm_struct: Some(arm_struct),
                    span: tcx.def_span(arm_struct),
                    scrut_ty: None,
                    input_impl: None,
                    eval_impl: None,
                    arm_check_impl: None,
                    large_infer_impl: arm_large_infer_impls.get(&arm_struct).copied(),
                    infer_impl: arm_infer_impls.get(&arm_struct).copied(),
                    large_rhs_ty: None,
                });
                continue;
            }

            let Some(inputs) = arm_input_impls.get(&arm_struct) else {
                if input_trait.is_none() {
                    arms.push(ArmDef {
                        name: ctor_name,
                        arm_struct: Some(arm_struct),
                        span: tcx.def_span(item.def_id),
                        scrut_ty: None,
                        input_impl: None,
                        eval_impl: arm_eval_impls.get(&arm_struct).and_then(|v| v.first().copied()),
                        arm_check_impl: None,
                        large_infer_impl: None,
                        infer_impl: arm_infer_impls.get(&arm_struct).copied(),
                        large_rhs_ty: None,
                    });
                }
                continue;
            };
            let Some(&first_input) = inputs.first() else {
                continue;
            };
            let evals = arm_eval_impls
                .get(&arm_struct)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if let Some(&first_eval) = evals.first() {
                for dup in evals.iter().skip(1) {
                    duplicate_arms.push(DuplicateArm {
                        name: ctor_name,
                        first_span: tcx.def_span(first_eval),
                        span: tcx.def_span(*dup),
                    });
                }
            } else {
                for dup in inputs.iter().skip(1) {
                    duplicate_arms.push(DuplicateArm {
                        name: ctor_name,
                        first_span: tcx.def_span(first_input),
                        span: tcx.def_span(*dup),
                    });
                }
            }
            let scrut_ty =
                compat::impl_assoc_type(tcx, first_input.to_def_id(), scrut_input_name.as_str())
                    .map(|(_, t, _)| t)
                    .unwrap_or(rhs_ty);
            arms.push(ArmDef {
                name: ctor_name,
                arm_struct: Some(arm_struct),
                span: tcx.def_span(first_input),
                scrut_ty: Some(scrut_ty),
                input_impl: Some(first_input),
                eval_impl: evals.first().copied(),
                arm_check_impl: arm_check_impls.get(&arm_struct).copied(),
                large_infer_impl: None,
                infer_impl: arm_infer_impls.get(&arm_struct).copied(),
                large_rhs_ty: None,
            });
        }
    }

    Some(MatchDef {
        id,
        name: tcx.item_name(mod_id),
        span: tcx.def_span(mod_id),
        is_local: true,
        kind,
        root_fn,
        owner,
        is_top_match: false,
        scrut_dom,
        scrut,
        match_atbs,
        matcher_struct,
        input_trait,
        arm_check_trait,
        matcher_impl,
        motive_fam_impl,
        arms,
        duplicate_arms,
    })
}

/// Recover [`MatchScrut`] purely from `_match_k::Input`'s associated types
/// minus `_match_k::Matcher`'s non-lifetime capture parameter names.
fn recover_match_scrut<'tcx>(
    tcx: TyCtxt<'tcx>,
    input_trait: Option<DefId>,
    matcher_struct: DefId,
) -> MatchScrut<'tcx> {
    let cap_names: HashSet<Symbol> = tcx
        .generics_of(matcher_struct)
        .own_params
        .iter()
        .filter(|p| !matches!(p.kind, ty::GenericParamDefKind::Lifetime))
        .map(|p| p.name)
        .collect();

    if let Some(input) = input_trait {
        let input_types: Vec<Symbol> = compat::assoc_items(tcx, input)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(n, _, _)| n)
            .collect();
        for (slot, name) in input_types.iter().enumerate() {
            if !cap_names.contains(name) {
                return if name.as_str() == "__Scrut" {
                    MatchScrut::Expr {
                        slot,
                        scrut_ty: None,
                    }
                } else {
                    MatchScrut::Param { slot, name: *name }
                };
            }
        }
    }
    MatchScrut::Expr {
        slot: cap_names.len(),
        scrut_ty: None,
    }
}
