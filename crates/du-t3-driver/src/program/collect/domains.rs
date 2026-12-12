//! Phase 1 `DriverCollect` implementations for `zenum`, `zstruct`, and
//! `decl zfn` domain tables — pure `&CollectCtx` inputs, zero `&mut`, zero
//! trait-name string lookups.

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::TyCtxt;

use crate::compat;
use crate::program::expr_kind::{
    PiLambdaExpr, PiTypeExpr, ZenumCtorExpr, ZenumTypeExpr, ZstructDataExpr, ZstructTypeExpr,
};
use crate::program::ids::{DeclZfnId, ZenumId, ZstructId};
use crate::program::types::{
    AbiError, CtorDef, DeclZfnDef, StructItemDef, ZenumDef, ZstructDef,
};

use super::traits::{AsTraitDef, HasElimDef, InterfaceDef, MatcherDef, MotiveDef};
use super::{CollectCtx, Collected, DriverCollect};

/// Mandatory trait bundle every DTT domain must declare.
struct DomainTraits<'a> {
    as_trait: &'a AsTraitDef,
    motive: &'a MotiveDef,
    matcher: &'a MatcherDef,
    has_elim: &'a HasElimDef,
}

/// Resolve the mandatory `(AsTrait, Motive, Matcher, HasElim)` bundle for a
/// domain module from `ctx.global_traits`, returning `Err(AbiError)` if any
/// required trait is missing.
fn require_domain_traits<'a>(
    tcx: TyCtxt<'_>,
    ctx: &'a CollectCtx<'_>,
    mod_id: DefId,
    as_type: DefId,
) -> Result<DomainTraits<'a>, AbiError> {
    let span = tcx.def_span(as_type);
    let dom_path = compat::clean_def_path(tcx, mod_id);
    let gt = &ctx.global_traits;

    let as_trait = gt.as_traits.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `AsTrait` subtrait of `Dtt::AsTrait`"
        ),
    })?;
    let motive = gt.motives.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::Motive` subtrait of `Dtt::Motive`"
        ),
    })?;
    let matcher = gt.matchers.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::Matcher` subtrait of `Dtt::Matcher`"
        ),
    })?;
    let has_elim = gt.has_elims.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::HasElim` subtrait of `Dtt::HasElim` (every domain must define an eliminator)"
        ),
    })?;
    Ok(DomainTraits {
        as_trait,
        motive,
        matcher,
        has_elim,
    })
}

/// Resolve the mandatory `intro::Interface` trait for a `zstruct` or `decl zfn`.
fn require_interface<'a>(
    tcx: TyCtxt<'_>,
    ctx: &'a CollectCtx<'_>,
    kind_label: &str,
    mod_id: DefId,
    as_type: DefId,
) -> Result<&'a InterfaceDef, AbiError> {
    ctx.global_traits.interfaces.get(&mod_id).ok_or_else(|| AbiError {
        span: tcx.def_span(as_type),
        message: format!(
            "[dtt] malformed {kind_label} `{}`: missing `intro::Interface` subtrait of `Dtt::Interface`",
            compat::clean_def_path(tcx, mod_id)
        ),
    })
}

/// Find `(gate, sealed)` inside a domain's `formation` module structurally.
fn find_gate_and_sealed(tcx: TyCtxt<'_>, formation_mod: DefId) -> (Option<DefId>, Option<DefId>) {
    let gate = compat::module_children(tcx, formation_mod)
        .into_iter()
        .find(|(_, _, kind)| *kind == DefKind::Trait)
        .map(|(_, did, _)| did);
    let sealed = gate.and_then(|g| {
        compat::explicit_supertrait_def_ids(tcx, g)
            .into_iter()
            .find(|&sup| tcx.opt_parent(sup).and_then(|p| tcx.opt_parent(p)) == Some(formation_mod))
    });
    (gate, sealed)
}

impl<'tcx> DriverCollect<'tcx> for ZenumDef {
    type Id = ZenumId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<ZenumId, Self> {
        let mut ctors_by_dom: HashMap<ZenumId, Vec<DefId>> = HashMap::new();
        for (_, ctor) in ctx.exprs_of::<ZenumCtorExpr<'tcx>>() {
            ctors_by_dom.entry(ctor.of.mod_id).or_default().push(ctor.def_id);
        }

        let mut items = HashMap::new();
        let mut errors = Vec::new();
        for (_, e) in ctx.exprs_of::<ZenumTypeExpr<'tcx>>() {
            if items.contains_key(&e.mod_id) {
                continue;
            }
            let mod_id = e.mod_id.0;
            let dt = match require_domain_traits(tcx, ctx, mod_id, e.def_id) {
                Ok(dt) => dt,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let (gate, sealed) = find_gate_and_sealed(tcx, tcx.parent(e.def_id));
            let ctor_defs = ctors_by_dom
                .get(&e.mod_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let intro_mod = ctor_defs.first().map(|&did| tcx.parent(did));
            let domain_param_count = tcx
                .generics_of(dt.as_trait.def_id)
                .own_params
                .len()
                .saturating_sub(1);

            let mut ctors = Vec::new();
            if let Some(imod) = intro_mod {
                for (name, did, kind) in compat::module_children(tcx, imod) {
                    if kind != DefKind::Struct || !ctor_defs.contains(&did) {
                        continue;
                    }
                    let param_count = tcx.generics_of(did).own_params.len();
                    ctors.push(CtorDef {
                        name,
                        def_id: did,
                        infer_impl: ctx.ctor_infer_map.get(&did).copied(),
                        param_count,
                        coord_count: domain_param_count.min(param_count),
                    });
                }
            }

            items.insert(
                e.mod_id,
                ZenumDef {
                    id: e.mod_id,
                    span: tcx.def_span(e.def_id),
                    is_local: mod_id.is_local(),
                    as_type: e.def_id,
                    as_trait: dt.as_trait.def_id,
                    gate,
                    sealed,
                    intro_mod,
                    matcher_trait: dt.matcher.def_id,
                    motive_trait: dt.motive.def_id,
                    has_elim: dt.has_elim.def_id,
                    elim_assoc: dt.has_elim.elim_assoc,
                    indices: dt.has_elim.indices.clone(),
                    ctors,
                },
            );
        }
        Collected { items, errors }
    }
}

impl<'tcx> DriverCollect<'tcx> for ZstructDef {
    type Id = ZstructId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<ZstructId, Self> {
        let mut data_by_dom: HashMap<ZstructId, DefId> = HashMap::new();
        for (_, d) in ctx.exprs_of::<ZstructDataExpr<'tcx>>() {
            data_by_dom.entry(d.of.mod_id).or_insert(d.def_id);
        }

        let mut items = HashMap::new();
        let mut errors = Vec::new();
        for (_, e) in ctx.exprs_of::<ZstructTypeExpr<'tcx>>() {
            if items.contains_key(&e.mod_id) {
                continue;
            }
            let mod_id = e.mod_id.0;
            let Some(&data) = data_by_dom.get(&e.mod_id) else {
                errors.push(AbiError {
                    span: tcx.def_span(e.def_id),
                    message: format!(
                        "[dtt] malformed zstruct `{}`: missing `Data` carrier tagged with `Dtt::ExprKind::ZstructData`",
                        compat::clean_def_path(tcx, mod_id)
                    ),
                });
                continue;
            };
            let dt = match require_domain_traits(tcx, ctx, mod_id, e.def_id) {
                Ok(dt) => dt,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let iface = match require_interface(tcx, ctx, "zstruct", mod_id, e.def_id) {
                Ok(iface) => iface.def_id,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let (gate, sealed) = find_gate_and_sealed(tcx, tcx.parent(e.def_id));
            let intro_mod = tcx.parent(iface);
            let as_dyn_trait = compat::module_children(tcx, mod_id)
                .into_iter()
                .find(|(_, did, kind)| {
                    *kind == DefKind::Trait && *did != dt.as_trait.def_id && tcx.parent(*did) == mod_id
                })
                .map(|(_, did, _)| did);

            let struct_items = compat::assoc_items(tcx, iface)
                .into_iter()
                .map(|(name, def_id, kind)| StructItemDef {
                    name,
                    def_id,
                    kind,
                    has_default: compat::assoc_item_has_default(tcx, def_id),
                })
                .collect();

            items.insert(
                e.mod_id,
                ZstructDef {
                    id: e.mod_id,
                    span: tcx.def_span(e.def_id),
                    is_local: mod_id.is_local(),
                    as_type: e.def_id,
                    as_trait: dt.as_trait.def_id,
                    gate,
                    sealed,
                    intro_mod,
                    matcher_trait: dt.matcher.def_id,
                    motive_trait: dt.motive.def_id,
                    has_elim: dt.has_elim.def_id,
                    elim_assoc: dt.has_elim.elim_assoc,
                    as_dyn_trait,
                    iface,
                    data,
                    data_infer_impl: ctx.ctor_infer_map.get(&data).copied(),
                    items: struct_items,
                },
            );
        }
        Collected { items, errors }
    }
}

impl<'tcx> DriverCollect<'tcx> for DeclZfnDef {
    type Id = DeclZfnId;

    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<DeclZfnId, Self> {
        let mut lambda_by_dom: HashMap<DeclZfnId, DefId> = HashMap::new();
        for (_, l) in ctx.exprs_of::<PiLambdaExpr<'tcx>>() {
            lambda_by_dom.entry(l.of.mod_id).or_insert(l.def_id);
        }

        let mut items = HashMap::new();
        let mut errors = Vec::new();
        for (_, e) in ctx.exprs_of::<PiTypeExpr<'tcx>>() {
            if items.contains_key(&e.mod_id) {
                continue;
            }
            let mod_id = e.mod_id.0;
            let Some(&lambda) = lambda_by_dom.get(&e.mod_id) else {
                errors.push(AbiError {
                    span: tcx.def_span(e.def_id),
                    message: format!(
                        "[dtt] malformed decl zfn `{}`: missing `Lambda` carrier tagged with `Dtt::ExprKind::PiLambda`",
                        compat::clean_def_path(tcx, mod_id)
                    ),
                });
                continue;
            };
            let dt = match require_domain_traits(tcx, ctx, mod_id, e.def_id) {
                Ok(dt) => dt,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let iface = match require_interface(tcx, ctx, "decl zfn", mod_id, e.def_id) {
                Ok(iface) => iface.def_id,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let (gate, sealed) = find_gate_and_sealed(tcx, tcx.parent(e.def_id));
            let intro_mod = tcx.parent(iface);
            let return_check = ctx.global_traits.return_checks.get(&mod_id).map(|r| r.def_id);
            let can_call_def = ctx.global_traits.can_calls.get(&mod_id);
            let input_trait = return_check.and_then(|rc| {
                compat::explicit_supertrait_def_ids(tcx, rc)
                    .into_iter()
                    .find(|&sup| tcx.parent(sup) == mod_id)
            });
            let call_alias = compat::module_children(tcx, mod_id)
                .into_iter()
                .find(|(_, did, kind)| *kind == DefKind::TyAlias && tcx.parent(*did) == mod_id)
                .map(|(_, did, _)| did);

            items.insert(
                e.mod_id,
                DeclZfnDef {
                    id: e.mod_id,
                    span: tcx.def_span(e.def_id),
                    is_local: mod_id.is_local(),
                    as_type: e.def_id,
                    as_trait: dt.as_trait.def_id,
                    gate,
                    sealed,
                    intro_mod,
                    matcher_trait: dt.matcher.def_id,
                    motive_trait: dt.motive.def_id,
                    has_elim: dt.has_elim.def_id,
                    elim_assoc: dt.has_elim.elim_assoc,
                    iface,
                    lambda,
                    input_trait,
                    return_check,
                    can_call: can_call_def.map(|c| c.def_id),
                    out_assoc: can_call_def.and_then(|c| c.out_assoc),
                    call_alias,
                },
            );
        }
        Collected { items, errors }
    }
}
