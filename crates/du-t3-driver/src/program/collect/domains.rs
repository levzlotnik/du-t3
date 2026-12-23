//! Phase 1 `DriverCollect` implementations for `zenum`, `zstruct`, and
//! `decl zfn` domain tables — pure `&CollectCtx` inputs, zero `&mut`, zero
//! trait-name string lookups.

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::TyCtxt;

use crate::compat;
use crate::program::expr_kind::{
    BRecMatcherExpr, BelowLargeMatcherExpr, PiAppExpr, PiLambdaExpr, PiTypeExpr, ZenumCtorExpr,
    ZenumTypeExpr, ZstructDataExpr, ZstructTypeExpr,
};
use crate::program::ids::{DeclZfnId, ZenumId, ZstructId};
use crate::program::types::{
    AbiError, CtorDef, DeclZfnDef, StructItemDef, ZenumDef, ZstructDef,
};

use super::traits::{
    CanonicalDef, ElimDef, InterfaceDef, IntroDef, LargeElimDef, LargeInferDef, LargeMatcherDef,
    LargeMotiveDef, LargerTypeDef, MatcherDef, MotiveDef, PiInterfaceDef, TermDef, ValueDef,
};
use super::{CollectCtx, Collected, DriverCollect};

/// Mandatory trait bundle every DTT domain must declare.
struct DomainTraits<'a> {
    intro: &'a IntroDef,
    canonical: &'a CanonicalDef,
    term: &'a TermDef,
    value: &'a ValueDef,
    small_motive: &'a MotiveDef,
    small_matcher: &'a MatcherDef,
    small_elim: &'a ElimDef,
    large_motive: Option<&'a LargeMotiveDef>,
    large_matcher: Option<&'a LargeMatcherDef>,
    large_elim: Option<&'a LargeElimDef>,
    larger_type: Option<&'a LargerTypeDef>,
    large_infer: Option<&'a LargeInferDef>,
}

/// Resolve the mandatory MLTT + NbE trait bundle for a domain module from
/// `ctx.global_traits`, returning `Err(AbiError)` if any required trait is
/// missing.
fn require_domain_traits<'a>(
    tcx: TyCtxt<'_>,
    ctx: &'a CollectCtx<'_>,
    mod_id: DefId,
    as_type: DefId,
) -> Result<DomainTraits<'a>, AbiError> {
    let span = tcx.def_span(as_type);
    let dom_path = compat::clean_def_path(tcx, mod_id);
    let gt = &ctx.global_traits;
    let is_meta = mod_id == ctx.kernel.expr_kind_mod;

    let intro = gt.intros.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `intro::Intro` subtrait of `Dtt::Intro`"
        ),
    })?;
    let canonical = gt.canonicals.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `Canonical` subtrait of `Dtt::Canonical`"
        ),
    })?;
    let term = gt.terms.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `Term` subtrait of `Dtt::Term`"
        ),
    })?;
    let value = gt.values.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `Value` subtrait of `Dtt::Value`"
        ),
    })?;
    let small_motive = gt.small_motives.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::small::Motive` subtrait of `Dtt::SmallMotive`"
        ),
    })?;
    let small_matcher = gt.small_matchers.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::small::Matcher` subtrait of `Dtt::SmallMatcher`"
        ),
    })?;
    let small_elim = gt.small_elims.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::small::Elim` subtrait of `Dtt::SmallEliminator` (every domain must define an eliminator)"
        ),
    })?;

    if is_meta {
        return Ok(DomainTraits {
            intro,
            canonical,
            term,
            value,
            small_motive,
            small_matcher,
            small_elim,
            large_motive: None,
            large_matcher: None,
            large_elim: None,
            larger_type: None,
            large_infer: None,
        });
    }

    let large_motive = gt.large_motives.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::large::Motive` subtrait of `Dtt::LargeMotive`"
        ),
    })?;
    let large_matcher = gt.large_matchers.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::large::Matcher` subtrait of `Dtt::LargeMatcher`"
        ),
    })?;
    let large_elim = gt.large_elims.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::large::Elim` subtrait of `Dtt::LargeEliminator`"
        ),
    })?;
    let larger_type = gt.larger_types.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::large::LargerType` subtrait of `Dtt::LargerType`"
        ),
    })?;
    let large_infer = gt.large_infers.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed domain `{dom_path}`: missing `elim::large::LargeInfer` subtrait of `Dtt::LargeInfer`"
        ),
    })?;

    Ok(DomainTraits {
        intro,
        canonical,
        term,
        value,
        small_motive,
        small_matcher,
        small_elim,
        large_motive: Some(large_motive),
        large_matcher: Some(large_matcher),
        large_elim: Some(large_elim),
        larger_type: Some(larger_type),
        large_infer: Some(large_infer),
    })
}

/// Resolve the mandatory `intro::Interface` trait for a `zstruct`.
fn require_zstruct_interface<'a>(
    tcx: TyCtxt<'_>,
    ctx: &'a CollectCtx<'_>,
    mod_id: DefId,
    as_type: DefId,
) -> Result<&'a InterfaceDef, AbiError> {
    ctx.global_traits.interfaces.get(&mod_id).ok_or_else(|| AbiError {
        span: tcx.def_span(as_type),
        message: format!(
            "[dtt] malformed zstruct `{}`: missing `intro::Interface` subtrait of `Dtt::Interface`",
            compat::clean_def_path(tcx, mod_id)
        ),
    })
}

/// Mandatory trait bundle for a `decl zfn` Pi domain (`Intro`, `Canonical`,
/// `Term`, `Value` — Pi domains eliminate via application `App` rather than
/// `elim::{small, large}`).
struct PiDomainTraits<'a> {
    intro: &'a IntroDef,
    canonical: &'a CanonicalDef,
    term: &'a TermDef,
    value: &'a ValueDef,
}

/// Resolve the mandatory MLTT + NbE trait bundle for a `decl zfn` Pi domain.
fn require_pi_domain_traits<'a>(
    tcx: TyCtxt<'_>,
    ctx: &'a CollectCtx<'_>,
    mod_id: DefId,
    as_type: DefId,
) -> Result<PiDomainTraits<'a>, AbiError> {
    let span = tcx.def_span(as_type);
    let dom_path = compat::clean_def_path(tcx, mod_id);
    let gt = &ctx.global_traits;
    let intro = gt.intros.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed decl zfn `{dom_path}`: missing `intro::Intro` subtrait of `Dtt::Intro`"
        ),
    })?;
    let canonical = gt.canonicals.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed decl zfn `{dom_path}`: missing `Canonical` subtrait of `Dtt::Canonical`"
        ),
    })?;
    let term = gt.terms.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed decl zfn `{dom_path}`: missing `Term` subtrait of `Dtt::Term`"
        ),
    })?;
    let value = gt.values.get(&mod_id).ok_or_else(|| AbiError {
        span,
        message: format!(
            "[dtt] malformed decl zfn `{dom_path}`: missing `Value` subtrait of `Dtt::Value`"
        ),
    })?;
    Ok(PiDomainTraits {
        intro,
        canonical,
        term,
        value,
    })
}

/// Resolve the mandatory `intro::Interface` trait for a `decl zfn` Pi domain.
fn require_pi_interface<'a>(
    tcx: TyCtxt<'_>,
    ctx: &'a CollectCtx<'_>,
    mod_id: DefId,
    as_type: DefId,
) -> Result<&'a PiInterfaceDef, AbiError> {
    ctx.global_traits.pi_interfaces.get(&mod_id).ok_or_else(|| AbiError {
        span: tcx.def_span(as_type),
        message: format!(
            "[dtt] malformed decl zfn `{}`: missing `intro::Interface` subtrait of `Dtt::PiInterface`",
            compat::clean_def_path(tcx, mod_id)
        ),
    })
}

/// Find `(gate, sealed)` inside a domain's `formation` module structurally.
fn find_gate_and_sealed(tcx: TyCtxt<'_>, formation_mod: DefId) -> (Option<DefId>, Option<DefId>) {
    let gate = compat::module_children(tcx, formation_mod)
        .into_iter()
        .find(|(_, did, kind)| {
            *kind == DefKind::Trait && tcx.opt_parent(*did) == Some(formation_mod)
        })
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
        let mut brec_matchers_by_dom: HashMap<ZenumId, DefId> = HashMap::new();
        for (_, bm) in ctx.exprs_of::<BRecMatcherExpr<'tcx>>() {
            brec_matchers_by_dom.entry(bm.dom.mod_id).or_insert(bm.def_id);
        }
        let mut below_large_matchers_by_dom: HashMap<ZenumId, DefId> = HashMap::new();
        for (_, blm) in ctx.exprs_of::<BelowLargeMatcherExpr<'tcx>>() {
            below_large_matchers_by_dom
                .entry(blm.dom.mod_id)
                .or_insert(blm.def_id);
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
                .generics_of(dt.value.def_id)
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
                        normal_form_impl: ctx.normal_form_map.get(&did).copied(),
                        intro_impl: ctx.intro_impl_map.get(&did).copied(),
                        param_count,
                        coord_count: domain_param_count.min(param_count),
                    });
                }
            }

            let below_brec_matcher = brec_matchers_by_dom.get(&e.mod_id).copied();
            let below_large_matcher = below_large_matchers_by_dom.get(&e.mod_id).copied();
            let below_brec_step = ctx
                .global_traits
                .brec_steps
                .get(&mod_id)
                .map(|d| d.def_id);
            let below_motive_family = ctx
                .global_traits
                .below_motive_families
                .get(&mod_id)
                .map(|d| d.def_id);

            items.insert(
                e.mod_id,
                ZenumDef {
                    id: e.mod_id,
                    span: tcx.def_span(e.def_id),
                    is_local: mod_id.is_local(),
                    as_type: e.def_id,
                    intro_trait: dt.intro.def_id,
                    canonical_trait: dt.canonical.def_id,
                    term_trait: dt.term.def_id,
                    value_trait: dt.value.def_id,
                    gate,
                    sealed,
                    intro_mod,
                    small_motive_trait: dt.small_motive.def_id,
                    small_matcher_trait: dt.small_matcher.def_id,
                    small_elim_trait: dt.small_elim.def_id,
                    small_elim_assoc: dt.small_elim.elim_assoc,
                    large_motive_trait: dt.large_motive.map(|m| m.def_id),
                    large_matcher_trait: dt.large_matcher.map(|m| m.def_id),
                    large_elim_trait: dt.large_elim.map(|el| el.def_id),
                    large_elim_assoc: dt.large_elim.map(|el| el.elim_assoc),
                    larger_type_trait: dt.larger_type.map(|lt| lt.def_id),
                    large_infer_trait: dt.large_infer.map(|li| li.def_id),
                    large_unwrap_assoc: dt.large_infer.map(|li| li.unwrap_assoc),
                    below_brec_matcher,
                    below_brec_step,
                    below_motive_family,
                    below_large_matcher,
                    indices: dt.intro.indices.clone(),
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
        let mut data_exprs_by_dom: HashMap<ZstructId, Vec<DefId>> = HashMap::new();
        for (_, d) in ctx.exprs_of::<ZstructDataExpr<'tcx>>() {
            data_exprs_by_dom
                .entry(d.of.mod_id)
                .or_default()
                .push(d.def_id);
        }

        let mut items = HashMap::new();
        let mut errors = Vec::new();
        for (_, e) in ctx.exprs_of::<ZstructTypeExpr<'tcx>>() {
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
            let iface = match require_zstruct_interface(tcx, ctx, mod_id, e.def_id) {
                Ok(iface) => iface.def_id,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let intro_mod = tcx.parent(iface);
            let candidates = data_exprs_by_dom
                .get(&e.mod_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let Some(&data) = candidates.iter().find(|&&did| tcx.parent(did) == intro_mod) else {
                errors.push(AbiError {
                    span: tcx.def_span(e.def_id),
                    message: format!(
                        "[dtt] malformed zstruct `{}`: missing `intro::Data` carrier tagged with `Dtt::ExprKind::ZstructData`",
                        compat::clean_def_path(tcx, mod_id)
                    ),
                });
                continue;
            };
            let mut field_projections: Vec<DefId> = candidates
                .iter()
                .copied()
                .filter(|&did| did != data && tcx.parent(did) == mod_id)
                .collect();
            field_projections.sort_by_key(|d| (d.krate.as_u32(), d.index.as_u32()));
            field_projections.dedup();

            let (gate, sealed) = find_gate_and_sealed(tcx, tcx.parent(e.def_id));
            let as_dyn_trait = compat::module_children(tcx, mod_id)
                .into_iter()
                .find(|(_, did, kind)| {
                    *kind == DefKind::Trait
                        && *did != dt.canonical.def_id
                        && *did != dt.term.def_id
                        && *did != dt.value.def_id
                        && tcx.opt_parent(*did) == Some(mod_id)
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
                    intro_trait: dt.intro.def_id,
                    canonical_trait: dt.canonical.def_id,
                    term_trait: dt.term.def_id,
                    value_trait: dt.value.def_id,
                    gate,
                    sealed,
                    intro_mod,
                    small_motive_trait: dt.small_motive.def_id,
                    small_matcher_trait: dt.small_matcher.def_id,
                    small_elim_trait: dt.small_elim.def_id,
                    small_elim_assoc: dt.small_elim.elim_assoc,
                    large_motive_trait: dt.large_motive.map(|m| m.def_id),
                    large_matcher_trait: dt.large_matcher.map(|m| m.def_id),
                    large_elim_trait: dt.large_elim.map(|el| el.def_id),
                    large_elim_assoc: dt.large_elim.map(|el| el.elim_assoc),
                    larger_type_trait: dt.larger_type.map(|lt| lt.def_id),
                    large_infer_trait: dt.large_infer.map(|li| li.def_id),
                    large_unwrap_assoc: dt.large_infer.map(|li| li.unwrap_assoc),
                    as_dyn_trait,
                    iface,
                    data,
                    data_infer_impl: ctx.ctor_infer_map.get(&data).copied(),
                    data_normal_form_impl: ctx.normal_form_map.get(&data).copied(),
                    field_projections,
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
        let mut app_by_dom: HashMap<DeclZfnId, DefId> = HashMap::new();
        for (_, a) in ctx.exprs_of::<PiAppExpr<'tcx>>() {
            app_by_dom.entry(a.sig.mod_id).or_insert(a.def_id);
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
            let dt = match require_pi_domain_traits(tcx, ctx, mod_id, e.def_id) {
                Ok(dt) => dt,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let iface = match require_pi_interface(tcx, ctx, mod_id, e.def_id) {
                Ok(iface) => iface.def_id,
                Err(err) => {
                    errors.push(err);
                    continue;
                }
            };
            let (gate, sealed) = find_gate_and_sealed(tcx, tcx.parent(e.def_id));
            let intro_mod = tcx.parent(iface);
            let return_check = ctx.global_traits.return_checks.get(&mod_id).map(|r| r.def_id);
            let input_trait = return_check.and_then(|rc| {
                compat::explicit_supertrait_def_ids(tcx, rc)
                    .into_iter()
                    .find(|&sup| tcx.parent(sup) == mod_id)
            });

            items.insert(
                e.mod_id,
                DeclZfnDef {
                    id: e.mod_id,
                    span: tcx.def_span(e.def_id),
                    is_local: mod_id.is_local(),
                    as_type: e.def_id,
                    intro_trait: dt.intro.def_id,
                    canonical_trait: dt.canonical.def_id,
                    term_trait: dt.term.def_id,
                    value_trait: dt.value.def_id,
                    gate,
                    sealed,
                    intro_mod,
                    small_motive_trait: ctx.global_traits.small_motives.get(&mod_id).map(|m| m.def_id),
                    small_matcher_trait: ctx.global_traits.small_matchers.get(&mod_id).map(|m| m.def_id),
                    small_elim_trait: ctx.global_traits.small_elims.get(&mod_id).map(|el| el.def_id),
                    small_elim_assoc: ctx.global_traits.small_elims.get(&mod_id).map(|el| el.elim_assoc),
                    large_motive_trait: ctx.global_traits.large_motives.get(&mod_id).map(|m| m.def_id),
                    large_matcher_trait: ctx.global_traits.large_matchers.get(&mod_id).map(|m| m.def_id),
                    large_elim_trait: ctx.global_traits.large_elims.get(&mod_id).map(|el| el.def_id),
                    large_elim_assoc: ctx.global_traits.large_elims.get(&mod_id).map(|el| el.elim_assoc),
                    larger_type_trait: ctx.global_traits.larger_types.get(&mod_id).map(|lt| lt.def_id),
                    large_infer_trait: ctx.global_traits.large_infers.get(&mod_id).map(|li| li.def_id),
                    large_unwrap_assoc: ctx.global_traits.large_infers.get(&mod_id).map(|li| li.unwrap_assoc),
                    iface,
                    lambda,
                    app_struct: app_by_dom.get(&e.mod_id).copied(),
                    app_normal_form_impl: app_by_dom
                        .get(&e.mod_id)
                        .and_then(|a| ctx.normal_form_map.get(a).copied()),
                    input_trait,
                    return_check,
                },
            );
        }
        Collected { items, errors }
    }
}
