//! Phase 2A, Check 3 — `zstruct` literal completeness.
//!
//! Preempts rustc's `E0046` on `_struct_k::Carrier` with a clean surface-level
//! diagnostic naming the exact missing `type`, `const`, and `fn` items.

use std::collections::HashSet;

use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Symbol;

use crate::compat;
use crate::program::{Domain, Program, ZfnKind};

/// Check every local `_struct_k` literal for missing `zstruct` items.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) {
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let fn_name = {
            let mut cur = zfn;
            while let ZfnKind::NestedMatch { parent, .. } = cur.kind {
                if let Some(p) = prog.functions.get(&parent) {
                    cur = p;
                } else {
                    break;
                }
            }
            compat::clean_def_path(tcx, cur.mod_id)
        };

        for sl in &zfn.struct_lits {
            let Some(dom_id) = sl.target_dom else {
                continue;
            };
            let Some(Domain::Zstruct(zs)) = prog.domains.get(&dom_id) else {
                continue;
            };

            let provided: HashSet<Symbol> = compat::assoc_items(tcx, sl.impl_def_id.to_def_id())
                .into_iter()
                .map(|(name, _, _)| name)
                .collect();

            let mut missing = Vec::new();
            for item in &zs.items {
                if !item.has_default && !provided.contains(&item.name) {
                    let kind_kw = match item.kind {
                        ty::AssocKind::Type { .. } => "type",
                        ty::AssocKind::Const { .. } => "const",
                        ty::AssocKind::Fn { .. } => "fn",
                    };
                    missing.push(format!("`{kind_kw} {}`", item.name));
                }
            }

            if !missing.is_empty() {
                let dom_name = compat::clean_def_path(tcx, dom_id);
                let mut err = tcx.dcx().struct_span_err(
                    sl.span,
                    format!(
                        "[dtt] incomplete `{dom_name}` literal in `{fn_name}`: missing {}",
                        missing.join(", ")
                    ),
                );
                err.help(format!(
                    "provide all items declared by `zstruct {dom_name}`: {}",
                    missing.join(", ")
                ));
                err.emit();
            }
        }
    }
}
