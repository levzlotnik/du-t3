//! O(1) domain/function reverse indexes for [`super::super::Program`].

use std::collections::HashMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{TyCtxt, TyKind};

use crate::compat;
use crate::pretty::clean_def_path;

use super::super::{
    DeclZfnId, DomainId, KernelDefs, ModuleId, ZenumId, ZfnDef, ZfnId, ZstructId,
};

/// Build `(zfns_by_return_domain, zfns_by_domain)` from collected tables.
pub(super) fn build_zfn_domain_indexes<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    modules: &HashMap<DefId, ModuleId>,
    zfns: &HashMap<ZfnId, ZfnDef>,
    as_type_to_domain: &HashMap<DefId, DomainId>,
) -> (HashMap<DomainId, Vec<ZfnId>>, HashMap<DomainId, Vec<ZfnId>>) {
    let mut by_return: HashMap<DomainId, Vec<ZfnId>> = HashMap::new();
    let mut by_domain: HashMap<DomainId, Vec<ZfnId>> = HashMap::new();

    for zfn in zfns.values() {
        if let Some(infer_impl) = zfn.infer_impl {
            if let Some((_, ret_ty, _)) =
                compat::impl_assoc_type_by_def(tcx, infer_impl, kernel.infer_type_assoc)
            {
                if let TyKind::Adt(adt, _) = ret_ty.kind() {
                    if let Some(&dom_id) = as_type_to_domain.get(&adt.did()) {
                        by_return.entry(dom_id).or_default().push(zfn.id);
                    }
                }
            }
        }
        if let Some(parent) = tcx.opt_parent(zfn.display_def_id()) {
            if let Some(dom_id) = modules.get(&parent).and_then(|module| match *module {
                ModuleId::Zenum(ZenumId(did)) => Some(DomainId::Zenum(ZenumId(did))),
                ModuleId::Zstruct(ZstructId(did)) => Some(DomainId::Zstruct(ZstructId(did))),
                ModuleId::DeclZfn(DeclZfnId(did)) => Some(DomainId::DeclZfn(DeclZfnId(did))),
                _ => None,
            }) {
                by_domain.entry(dom_id).or_default().push(zfn.id);
            }
        }
    }

    let sort_ids = |ids: &mut Vec<ZfnId>| {
        ids.sort_by_key(|&id| {
            let zfn = &zfns[&id];
            (
                !zfn.is_local,
                clean_def_path(tcx, zfn.display_def_id()),
            )
        });
        ids.dedup();
    };
    for ids in by_return.values_mut() {
        sort_ids(ids);
    }
    for ids in by_domain.values_mut() {
        sort_ids(ids);
    }
    (by_return, by_domain)
}
