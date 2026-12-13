//! Phase 1 `DriverCollect` implementations for standalone `zfn`s, `_block_k`
//! compute blocks, `_struct_k` struct literals, `_match_k` captures,
//! `adapters::pi_<hash>` attachments, and `holes::<name>` typed holes — pure
//! `&CollectCtx` inputs, zero `&mut`, zero trait-name string lookups.

use std::collections::{HashMap, HashSet};

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;
use crate::holes::{HoleGoal, HoleInfo, HoleSuggestions};
use crate::program::expr_kind::{
    BlockExpr, HoleExpr, MatcherExpr, PiAdapterExpr, StructCarrierExpr, ZfnAppExpr, ZfnTermExpr,
};
use crate::program::ids::{
    AttachmentId, BlockId, DeclZfnId, DomainId, HoleId, MatchId, MatchOwner, MatchScrut,
    StructLitId, ZfnBody, ZfnId, ZfnTarget,
};
use crate::program::types::{
    AbiError, ArmDef, AttachmentDef, BlockDef, DuplicateArm, KernelDefs, MatchDef, StructLitDef,
    ZfnDef,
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
            let can_call_def = ctx.global_traits.can_calls.get(&mod_id);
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
                    if trait_ref.def_id == ctx.kernel.eval_trait {
                        eval_impl = Some(impl_local);
                    } else if Some(trait_ref.def_id) == return_check_trait {
                        return_check_impl = Some(impl_local);
                    }
                }
            }

            let call_alias = compat::module_children(tcx, mod_id)
                .into_iter()
                .find(|(_, did, kind)| *kind == DefKind::TyAlias && tcx.parent(*did) == mod_id)
                .map(|(_, did, _)| did);

            items.insert(
                zfn_id,
                ZfnDef {
                    id: zfn_id,
                    name: tcx.item_name(mod_id),
                    span: tcx.def_span(mod_id),
                    is_local: mod_id.is_local(),
                    as_term: e.def_id,
                    app_struct,
                    can_call: can_call_def.map(|c| c.def_id),
                    out_assoc: can_call_def.and_then(|c| c.out_assoc),
                    call_alias,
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
                        "[dtt] malformed compute block `{}`: missing `ComputeBlock` subtrait of `Dtt::ComputeBlock`",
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
        let mut iface_impls_by_pair: HashMap<(DeclZfnId, DefId), DefId> = HashMap::new();
        for sig in ctx.decl_zfns.values() {
            for impl_id in tcx.all_impls(sig.iface) {
                let tr = compat::impl_trait_ref(tcx, impl_id);
                if let TyKind::Adt(target_adt, _) = tr.self_ty().kind() {
                    iface_impls_by_pair
                        .entry((sig.id, target_adt.did()))
                        .or_insert(impl_id);
                }
            }
        }

        let mut items = HashMap::new();
        for (entry, pa) in ctx.exprs_of::<PiAdapterExpr<'tcx>>() {
            let pi_mod = tcx.parent(pa.def_id);
            let aid = AttachmentId(pi_mod);
            if items.contains_key(&aid) {
                continue;
            }
            let iface_impl = iface_impls_by_pair
                .get(&(pa.sig.mod_id, pa.fn_term.def_id))
                .copied();
            items.insert(
                aid,
                AttachmentDef {
                    id: aid,
                    sig_id: pa.sig.mod_id,
                    target: pa.fn_term.target,
                    adapter_def: pa.def_id,
                    iface_impl,
                    is_local: entry.impl_def_id.is_local(),
                    span: tcx.def_span(entry.impl_def_id),
                    sig_ty: pa.sig.ty,
                    fn_term_ty: pa.fn_term.ty,
                },
            );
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
        let mut candidates: Vec<(MatchId, DefId, DomainId)> = ctx.ill_formed_matchers.clone();
        for (_, m) in ctx.exprs_of::<MatcherExpr<'tcx>>() {
            if !m.def_id.is_local() {
                continue;
            }
            let match_mod = tcx.parent(m.def_id);
            if ctx.enclosing_zfn(tcx, match_mod).is_some() {
                candidates.push((MatchId(match_mod), m.def_id, m.dom().domain_id()));
            }
        }
        let known_match_mods: HashSet<DefId> = candidates.iter().map(|(mid, _, _)| mid.0).collect();

        let mut items = HashMap::new();
        for (mid, matcher_struct, scrut_dom) in candidates {
            if items.contains_key(&mid) {
                continue;
            }
            let Some(root_fn) = ctx.enclosing_zfn(tcx, mid.0) else {
                continue;
            };
            let owner = resolve_match_owner(tcx, ctx, &known_match_mods, mid.0, root_fn);
            let Some((dom_matcher_trait, dom_motive_trait)) = (match scrut_dom {
                DomainId::Zenum(id) => ctx
                    .zenums
                    .get(&id)
                    .map(|z| (z.matcher_trait, z.motive_trait)),
                DomainId::Zstruct(id) => ctx
                    .zstructs
                    .get(&id)
                    .map(|s| (s.matcher_trait, s.motive_trait)),
                DomainId::DeclZfn(id) => ctx
                    .decl_zfns
                    .get(&id)
                    .map(|d| (d.matcher_trait, d.motive_trait)),
            }) else {
                continue;
            };
            if let Some(m) = collect_one_match(
                tcx,
                ctx,
                mid,
                matcher_struct,
                root_fn,
                owner,
                scrut_dom,
                dom_matcher_trait,
                dom_motive_trait,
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

/// Find the `Motive` associated type `DefId` on `dom_matcher_trait` (the single
/// non-GAT associated type whose item bound targets `dom_motive_trait`).
fn matcher_motive_assoc(
    tcx: TyCtxt<'_>,
    dom_matcher_trait: DefId,
    dom_motive_trait: DefId,
) -> Option<DefId> {
    compat::assoc_items(tcx, dom_matcher_trait)
        .into_iter()
        .find(|(_, assoc_did, kind)| {
            if !matches!(kind, ty::AssocKind::Type { .. })
                || !tcx.generics_of(*assoc_did).own_params.is_empty()
            {
                return false;
            }
            let id_args = ty::GenericArgs::identity_for_item(tcx, *assoc_did);
            compat::item_bounds(tcx, *assoc_did, id_args)
                .iter()
                .any(|c| {
                    matches!(
                        c.kind().skip_binder(),
                        ty::ClauseKind::Trait(tp) if tp.def_id() == dom_motive_trait
                    )
                })
        })
        .map(|(_, did, _)| did)
}

/// Collect one local `_match_k` capture module strictly by typed `DefId`.
#[allow(clippy::too_many_arguments)]
fn collect_one_match<'tcx>(
    tcx: TyCtxt<'tcx>,
    ctx: &CollectCtx<'tcx>,
    id: MatchId,
    matcher_struct: DefId,
    root_fn: ZfnId,
    owner: MatchOwner,
    scrut_dom: DomainId,
    dom_matcher_trait: DefId,
    dom_motive_trait: DefId,
) -> Option<MatchDef<'tcx>> {
    let mod_id = id.0;
    let local_mod = mod_id.as_local()?;
    let input_trait = ctx.global_traits.match_inputs.get(&mod_id).map(|m| m.def_id);
    let arm_check_trait = ctx.global_traits.arm_checks.get(&mod_id).map(|a| a.def_id);

    let mut matcher_impl = None;
    let mut motive_impl = None;
    let mut arm_input_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_eval_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_check_impls: HashMap<DefId, LocalDefId> = HashMap::new();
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

        if tr_did == dom_matcher_trait && self_did == matcher_struct {
            matcher_impl = Some(impl_local);
        } else if tr_did == dom_motive_trait && self_parent == mod_id {
            motive_impl = Some(impl_local);
        } else if tr_did == ctx.kernel.eval_trait && self_parent == mod_id {
            arm_eval_impls.entry(self_did).or_default().push(impl_local);
        } else if tr_did == ctx.kernel.infer_type && self_parent == mod_id {
            arm_infer_impls.insert(self_did, impl_local.to_def_id());
        } else if Some(tr_did) == input_trait && self_parent == mod_id {
            arm_input_impls.entry(self_did).or_default().push(impl_local);
        } else if Some(tr_did) == arm_check_trait && self_parent == mod_id {
            arm_check_impls.entry(self_did).or_insert(impl_local);
        }
    }

    let match_atbs: Vec<Symbol> = motive_impl
        .map(|mimpl| {
            compat::assoc_items(tcx, mimpl.to_def_id())
                .into_iter()
                .filter(|(_, did, kind)| {
                    matches!(kind, ty::AssocKind::Type { .. })
                        && tcx.generics_of(*did).own_params.is_empty()
                })
                .map(|(n, _, _)| n)
                .collect()
        })
        .unwrap_or_default();

    let scrut = recover_match_scrut(tcx, input_trait, matcher_struct);
    let scrut_input_name = scrut.input_name();
    let motive_assoc_did = matcher_motive_assoc(tcx, dom_matcher_trait, dom_motive_trait);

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
            let TyKind::Adt(rhs_adt, _) = rhs_ty.kind() else {
                continue;
            };
            let arm_struct = rhs_adt.did();
            let Some(inputs) = arm_input_impls.get(&arm_struct) else {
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
                arm_struct,
                span: tcx.def_span(first_input),
                scrut_ty,
                input_impl: first_input,
                eval_impl: evals.first().copied(),
                arm_check_impl: arm_check_impls.get(&arm_struct).copied(),
                infer_impl: arm_infer_impls.get(&arm_struct).copied(),
            });
        }
    }

    Some(MatchDef {
        id,
        name: tcx.item_name(mod_id),
        span: tcx.def_span(mod_id),
        is_local: true,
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

/// Inspect a standalone `zfn`'s `eval_impl` `type __DttEvalOut` to detect if it
/// delegates directly to a top-level parameter `_match_0` module.
pub(super) fn detect_top_match<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    elim_assoc_to_domain: &HashMap<DefId, DomainId>,
    matcher_struct_to_match: &HashMap<DefId, MatchId>,
    zfn: &ZfnDef,
) -> Option<MatchId> {
    let ZfnBody::Direct {
        eval_impl: Some(eval_local),
        return_check_impl: None,
    } = zfn.body
    else {
        return None;
    };
    let (_, out_ty, _) =
        compat::impl_assoc_type_by_def(tcx, eval_local.to_def_id(), kernel.eval_out_assoc)?;
    let (assoc_did, inner_ty) = compat::as_projection(out_ty)?;
    if assoc_did != kernel.eval_out_assoc {
        return None;
    }
    let (mid, _) =
        extract_elim_matcher(elim_assoc_to_domain, matcher_struct_to_match, inner_ty)?;
    (tcx.parent(mid.0) == zfn.id.0).then_some(mid)
}

/// Extract `(MatchId, scrut_ty)` from an eliminator projection
/// `<Scrut as Dom::HasElim<...>>::Elim<_match_k::Matcher<...>>` purely by
/// `DefId` lookup.
pub(super) fn extract_elim_matcher<'tcx>(
    elim_assoc_to_domain: &HashMap<DefId, DomainId>,
    matcher_struct_to_match: &HashMap<DefId, MatchId>,
    ty: Ty<'tcx>,
) -> Option<(MatchId, Ty<'tcx>)> {
    let TyKind::Alias(_, alias) = ty.kind() else {
        return None;
    };
    let ty::AliasTyKind::Projection { def_id: elim_assoc } = alias.kind else {
        return None;
    };
    if !elim_assoc_to_domain.contains_key(&elim_assoc) {
        return None;
    }
    let matcher_ty = alias.args.types().last()?;
    let TyKind::Adt(matcher_adt, _) = matcher_ty.kind() else {
        return None;
    };
    let &mid = matcher_struct_to_match.get(&matcher_adt.did())?;
    Some((mid, alias.self_ty()))
}
