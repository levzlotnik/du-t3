//! Phase 1 domain collectors for `zenum`, `zstruct`, and `decl zfn` modules.

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Symbol;

use crate::compat;
use crate::program::ids::{DeclZfnId, ZenumId, ZstructId};
use crate::program::types::{CtorDef, DeclZfnDef, StructItemDef, ZenumDef, ZstructDef};

/// Collect a `zenum` domain from its `formation::AsType` struct `DefId`.
pub(super) fn collect_zenum(
    tcx: TyCtxt<'_>,
    id: ZenumId,
    as_type: DefId,
    ctor_infer_map: &HashMap<DefId, DefId>,
) -> Option<ZenumDef> {
    let mod_id = id.0;
    let formation_mod = tcx.parent(as_type);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let elim_mod = compat::find_child_mod(tcx, mod_id, "elim");
    let matcher_trait = elim_mod.and_then(|em| compat::find_child(tcx, em, "Matcher").map(|(d, _)| d));
    let motive_trait = elim_mod.and_then(|em| compat::find_child(tcx, em, "Motive").map(|(d, _)| d));
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));

    let indices: Vec<Symbol> = elim_mod
        .and_then(|em| compat::find_child(tcx, em, "HasElim").map(|(d, _)| d))
        .map(|he| {
            compat::assoc_items(tcx, he)
                .into_iter()
                .filter(|(n, _, kind)| {
                    matches!(kind, ty::AssocKind::Type { .. }) && n.as_str() != "Elim"
                })
                .map(|(n, _, _)| n)
                .collect()
        })
        .unwrap_or_default();

    let domain_param_count = tcx
        .generics_of(as_trait)
        .own_params
        .len()
        .saturating_sub(1);

    let mut ctors = Vec::new();
    for (name, did, kind) in compat::module_children(tcx, intro_mod) {
        if kind != DefKind::Struct || tcx.parent(did) != intro_mod {
            continue;
        }
        let infer_impl = ctor_infer_map.get(&did).copied();
        let param_count = tcx.generics_of(did).own_params.len();
        let coord_count = domain_param_count.min(param_count);
        ctors.push(CtorDef {
            name,
            def_id: did,
            infer_impl,
            param_count,
            coord_count,
        });
    }

    Some(ZenumDef {
        id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        matcher_trait,
        motive_trait,
        indices,
        ctors,
    })
}

/// Collect a `zstruct` domain from its `formation::AsType` struct `DefId`.
pub(super) fn collect_zstruct(
    tcx: TyCtxt<'_>,
    id: ZstructId,
    as_type: DefId,
    ctor_infer_map: &HashMap<DefId, DefId>,
) -> Option<ZstructDef> {
    let mod_id = id.0;
    let formation_mod = tcx.parent(as_type);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let elim_mod = compat::find_child_mod(tcx, mod_id, "elim");
    let matcher_trait = elim_mod.and_then(|em| compat::find_child(tcx, em, "Matcher").map(|(d, _)| d));
    let motive_trait = elim_mod.and_then(|em| compat::find_child(tcx, em, "Motive").map(|(d, _)| d));
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));
    let iface = compat::find_child(tcx, intro_mod, "Interface")?.0;
    let data = compat::find_child(tcx, intro_mod, "Data")?.0;
    let data_infer_impl = ctor_infer_map.get(&data).copied();

    let items = compat::assoc_items(tcx, iface)
        .into_iter()
        .map(|(name, def_id, kind)| StructItemDef {
            name,
            def_id,
            kind,
            has_default: compat::assoc_item_has_default(tcx, def_id),
        })
        .collect();

    Some(ZstructDef {
        id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        matcher_trait,
        motive_trait,
        iface,
        data,
        data_infer_impl,
        items,
    })
}

/// Collect a `decl zfn` Pi signature domain from its `formation::AsType` struct `DefId`.
pub(super) fn collect_decl_zfn(
    tcx: TyCtxt<'_>,
    id: DeclZfnId,
    as_type: DefId,
) -> Option<DeclZfnDef> {
    let mod_id = id.0;
    let formation_mod = tcx.parent(as_type);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let elim_mod = compat::find_child_mod(tcx, mod_id, "elim");
    let matcher_trait = elim_mod.and_then(|em| compat::find_child(tcx, em, "Matcher").map(|(d, _)| d));
    let motive_trait = elim_mod.and_then(|em| compat::find_child(tcx, em, "Motive").map(|(d, _)| d));
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));
    let iface = compat::find_child(tcx, intro_mod, "Interface")?.0;
    let lambda = compat::find_child(tcx, intro_mod, "Lambda")?.0;
    let input_trait = compat::find_child(tcx, mod_id, "Input").map(|(d, _)| d);
    let return_check = compat::find_child(tcx, mod_id, "ReturnCheck").map(|(d, _)| d);
    let can_call = compat::find_child(tcx, mod_id, "CanCall").map(|(d, _)| d);
    let out_assoc = can_call.and_then(|cc| {
        compat::assoc_items(tcx, cc)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });
    let call_alias = compat::find_child(tcx, mod_id, "Call").map(|(d, _)| d);

    Some(DeclZfnDef {
        id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        matcher_trait,
        motive_trait,
        iface,
        lambda,
        input_trait,
        return_check,
        can_call,
        out_assoc,
        call_alias,
    })
}
