//! Phase 1 attachment collector: discover ad-hoc signature attachments across
//! local and upstream crates from `Dtt::ExprKind::PiAdapter` impls.

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{TyCtxt, TyKind};

use crate::compat;
use crate::program::expr_kind::{ExprKind, decode_expr_kind};
use crate::program::types::{AttachmentDef, Domain, KernelDefs};

/// Discover all ad-hoc signature attachments across local and upstream crates
/// by inspecting `Dtt::Expr` impls whose `__DttExprKind` is
/// `Dtt::ExprKind::PiAdapter<Sig::AsType<...>, Target>`.
pub(super) fn collect_attachments<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    domains: &HashMap<DefId, Domain>,
    as_type_to_domain: &HashMap<DefId, DefId>,
) -> Vec<AttachmentDef<'tcx>> {
    let mut iface_impls_by_pair: HashMap<(DefId, DefId), DefId> = HashMap::new();
    for dom in domains.values() {
        let Domain::DeclZfn(sig) = dom else {
            continue;
        };
        for impl_id in tcx.all_impls(sig.iface) {
            let tr = compat::impl_trait_ref(tcx, impl_id);
            if let TyKind::Adt(target_adt, _) = tr.self_ty().kind() {
                iface_impls_by_pair
                    .entry((sig.mod_id, target_adt.did()))
                    .or_insert(impl_id);
            }
        }
    }

    let mut out = Vec::new();
    for impl_id in tcx.all_impls(kernel.expr_trait) {
        let tr = compat::impl_trait_ref(tcx, impl_id);
        let TyKind::Adt(adapter_adt, _) = tr.self_ty().kind() else {
            continue;
        };
        let parent_name = tcx
            .opt_item_name(tcx.parent(adapter_adt.did()))
            .map(|s| s.as_str().to_string());
        if parent_name
            .as_deref()
            .is_some_and(|n| n.starts_with("_match_"))
        {
            continue;
        }
        let Some((_, kind_ty, _)) = compat::impl_assoc_type(tcx, impl_id, "__DttExprKind") else {
            continue;
        };
        let Some(ExprKind::PiAdapter { sig, fn_term }) = decode_expr_kind(kernel, kind_ty) else {
            continue;
        };
        let TyKind::Adt(sig_adt, _) = sig.kind() else {
            continue;
        };
        let TyKind::Adt(fn_adt, _) = fn_term.kind() else {
            continue;
        };
        let sig_def = as_type_to_domain
            .get(&sig_adt.did())
            .copied()
            .unwrap_or_else(|| tcx.parent(tcx.parent(sig_adt.did())));
        let fn_adt_did = fn_adt.did();
        let (fn_def, is_named_handle) = if tcx.item_name(fn_adt_did).as_str() == "AsTerm"
            && tcx.def_kind(tcx.parent(fn_adt_did)) == DefKind::Mod
        {
            (tcx.parent(fn_adt_did), false)
        } else {
            (fn_adt_did, true)
        };
        let iface_impl = iface_impls_by_pair.get(&(sig_def, fn_adt_did)).copied();
        out.push(AttachmentDef {
            sig_def,
            fn_def,
            is_named_handle,
            adapter_def: adapter_adt.did(),
            iface_impl,
            is_local: impl_id.is_local(),
            span: tcx.def_span(impl_id),
            sig_ty: sig,
            fn_term_ty: fn_term,
        });
    }
    out.sort_by_key(|a| {
        (
            a.is_local,
            a.span.lo(),
            a.adapter_def.krate.as_u32(),
            a.adapter_def.index.as_u32(),
        )
    });
    out
}
