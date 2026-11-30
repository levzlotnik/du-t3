//! Phase 2A, Check 4 — Closed-world domain invariants:
//! 1. **Closed `InferType`**: rejects any `impl InferType` (local or upstream)
//!    targeting a DTT domain's `AsType<...>` whose `Self` is not a canonical
//!    introduction inside `{Dom}::intro` (`Ctor`, `Data`, or `Lambda`).
//! 2. **Sealed `Gate` / `Sealed`**: rejects any local impl of a DTT domain's
//!    `formation::Gate` or `formation::seal::Sealed` on a non-canonical type
//!    (preempting rustc's `E0277`).

use rustc_middle::ty::{TyCtxt, TyKind};

use crate::compat;
use crate::program::Program;

/// Verify closed `InferType` and sealed `Gate` invariants across `Program`.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) {
    for imp in &prog.infer_type_impls {
        let Some(target_ty) = imp.target_ty else {
            continue;
        };
        let TyKind::Adt(target_adt, _) = target_ty.kind() else {
            continue;
        };
        let Some(&dom_id) = prog.as_type_to_domain.get(&target_adt.did()) else {
            continue;
        };
        let Some(dom) = prog.domains.get(&dom_id) else {
            continue;
        };
        let canonical = dom.canonical_intros();
        let is_canonical = match imp.self_ty.kind() {
            TyKind::Adt(self_adt, _) => canonical.contains(&self_adt.did()),
            _ => false,
        };
        if !is_canonical {
            let dom_name = compat::clean_def_path(tcx, dom_id);
            let self_str = compat::format_dtt_ty(tcx, imp.self_ty);
            let mut err = tcx.dcx().struct_span_err(
                imp.span,
                format!(
                    "[dtt] rogue `InferType` impl for `{self_str}` targeting sealed DTT domain `{dom_name}`"
                ),
            );
            err.note(format!(
                "only canonical introductions inside `{dom_name}::intro` may inhabit `{dom_name}::AsType`"
            ));
            err.emit();
        }
    }

    for imp in &prog.local_gate_impls {
        let Some(dom) = prog.domains.get(&imp.dom_id) else {
            continue;
        };
        let canonical = dom.canonical_intros();
        let is_canonical = match imp.self_ty.kind() {
            TyKind::Adt(self_adt, _) => canonical.contains(&self_adt.did()),
            _ => false,
        };
        if !is_canonical {
            let dom_name = compat::clean_def_path(tcx, imp.dom_id);
            let self_str = compat::format_dtt_ty(tcx, imp.self_ty);
            let mut err = tcx.dcx().struct_span_err(
                imp.span,
                format!(
                    "[dtt] cannot implement sealed DTT domain `{dom_name}` externally for `{self_str}`"
                ),
            );
            err.note(format!(
                "`{dom_name}` is closed: its inhabitants are fixed to its canonical declarations"
            ));
            err.emit();
        }
    }
}
