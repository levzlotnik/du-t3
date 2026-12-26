//! Phase 2A, Check 3 — `zstruct` literal completeness.
//!
//! Preempts rustc's `E0046` on `_struct_k::Carrier` with a clean surface-level
//! diagnostic naming the exact missing `type`, `const`, and `fn` items.

use std::collections::HashSet;

use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Symbol;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{Program, StructItemDef};

/// Build a paste-ready skeleton for one missing `zstruct` item.
fn item_skeleton<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, item: &StructItemDef) -> String {
    match item.kind {
        ty::AssocKind::Type { .. } => {
            if tcx.generics_of(item.def_id).own_params.is_empty() {
                format!("type {} = ...;", item.name)
            } else {
                format!("type {}<...> = ...;", item.name)
            }
        }
        ty::AssocKind::Const { .. } => {
            let ty = compat::type_of(tcx, item.def_id);
            format!(
                "const {}: {} = ...;",
                item.name,
                pretty::pretty_ty(tcx, prog, ty)
            )
        }
        ty::AssocKind::Fn { .. } => format!("fn {}() -> ... {{ ... }}", item.name),
    }
}

/// Check every local `_struct_k` literal for missing `zstruct` items.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &sl_id in &prog.local_struct_lits {
        let Some(sl) = prog.struct_lits.get(&sl_id) else {
            continue;
        };
        let Some(zs) = prog.zstructs.get(&sl.target_dom) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(sl.owner_fn));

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
            let dom_name = compat::clean_def_path(tcx, zs.id.0);
            let message = format!(
                "[dtt] incomplete `{dom_name}` literal in `{fn_name}`: missing {}",
                missing.join(", ")
            );
            let help = format!(
                "provide all items declared by `zstruct {dom_name}`: {}",
                missing.join(", ")
            );
            let skeleton = zs
                .items
                .iter()
                .filter(|item| !item.has_default && !provided.contains(&item.name))
                .map(|item| item_skeleton(tcx, prog, item))
                .collect::<Vec<_>>()
                .join("\n");
            let mut err = tcx.dcx().struct_span_err(sl.span, message.clone());
            err.help(help.clone());
            err.emit();
            sink.push(
                DttDiagnostic::error(DiagKind::IncompleteStructLiteral, message)
                    .with_span(diag::span_info(tcx.sess.source_map(), sl.span))
                    .with_expected(dom_name)
                    .with_suggestion("add the missing item(s)", skeleton)
                    .with_help(help)
                    .with_notes(missing),
            );
        }
    }
}
