//! Raw trait-level query view (`ABI<'tcx>`).
//!
//! `ABI<'tcx>` wraps the `TyCtxt<'tcx>` together with the collected
//! trait-system tables (`Dtt::Expr`, `Dtt::*` marker maps, `Gate` /
//! `InferType` impl lists, `MacroIrMeta` payloads, and structural ABI errors),
//! mirroring `TyCtxt`'s query-method style. Calling [`ABI::reconstruct_ir`]
//! produces the semantic [`DttIR<'tcx>`](crate::ir::DttIR) view.

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};

use crate::compat;
use crate::diag::DiagSink;
use crate::ir::DttIR;
use crate::program::{AbiError, ExprEntry, GateImpl, InferImpl, KernelDefs, Program, StdDefs};
use crate::snapshot::{self, ABISnapshot, MacroIrInvocation, MacroIrSnapshot};

/// Raw trait-level query handle over one crate's collected DTT ABI.
pub struct ABI<'a, 'tcx> {
    /// Compiler typing context backing every query.
    tcx: TyCtxt<'tcx>,
    /// Collected backing tables (borrowed from `Program<'tcx>`).
    program: &'a Program<'tcx>,
}

impl<'a, 'tcx> ABI<'a, 'tcx> {
    /// Wrap an already-collected [`Program<'tcx>`].
    pub fn from_program(tcx: TyCtxt<'tcx>, program: &'a Program<'tcx>) -> Self {
        Self { tcx, program }
    }

    /// The backing `rustc` typing context.
    pub fn tcx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    /// Resolved kernel `DefId` table.
    pub fn kernel(&self) -> &KernelDefs {
        &self.program.kernel
    }

    /// Resolved `du_t3::std` `DefId` table (when `du_t3::std` is enabled).
    pub fn std_defs(&self) -> Option<&StdDefs> {
        self.program.std_defs.as_ref()
    }

    /// Look up one classified `impl Dtt::Expr` entry by `Self` ADT `DefId`.
    pub fn expr(&self, def_id: DefId) -> Option<&ExprEntry<'tcx>> {
        self.program.exprs.get(&def_id)
    }

    /// All classified `impl Dtt::Expr` `Self` ADTs in `mod_id`.
    pub fn exprs_in_mod(&self, mod_id: DefId) -> &[DefId] {
        self.program
            .exprs_by_mod
            .get(&mod_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Iterate over every classified `impl Dtt::Expr` entry.
    pub fn all_exprs(&self) -> impl Iterator<Item = (DefId, &ExprEntry<'tcx>)> {
        self.program.exprs.iter().map(|(&d, e)| (d, e))
    }

    /// All local `Gate` / `Sealed` impls collected for ABI privacy checks.
    pub fn local_gate_impls(&self) -> &[GateImpl<'tcx>] {
        &self.program.local_gate_impls
    }

    /// All `InferType` impls collected for closed-world checks.
    pub fn infer_type_impls(&self) -> &[InferImpl<'tcx>] {
        &self.program.infer_type_impls
    }

    /// Structural ABI errors discovered during collection.
    pub fn abi_errors(&self) -> &[AbiError] {
        &self.program.abi_errors
    }

    /// Borrow the underlying [`Program<'tcx>`] table during incremental migration.
    pub fn program(&self) -> &'a Program<'tcx> {
        self.program
    }

    /// Collect all `impl Dtt::MacroIrMeta` JSON payloads emitted under
    /// `#[cfg(du_t3_dump_ir)]`.
    pub fn macro_ir_snapshot(&self, include_deps: bool) -> MacroIrSnapshot {
        let Some(trait_id) = self.program.kernel.macro_ir_meta else {
            return MacroIrSnapshot {
                invocations: Vec::new(),
            };
        };
        let mut invocations = Vec::new();
        for impl_id in self.tcx.all_impls(trait_id) {
            if !include_deps && !impl_id.is_local() {
                continue;
            }
            let Some((_, const_id, _)) = compat::assoc_items(self.tcx, trait_id)
                .into_iter()
                .find(|(n, _, k)| {
                    n.as_str() == "JSON" && matches!(k, ty::AssocKind::Const { .. })
                })
            else {
                continue;
            };
            let Some(impl_const) = compat::assoc_items(self.tcx, impl_id)
                .into_iter()
                .find(|(n, _, k)| {
                    n.as_str() == "JSON" && matches!(k, ty::AssocKind::Const { .. })
                })
                .map(|(_, d, _)| d)
            else {
                continue;
            };
            let _ = const_id;
            let raw_json = eval_str_const(self.tcx, impl_const);
            let parsed = raw_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
            let span = self.tcx.def_span(impl_id);
            let span_str = format!("{}", self.tcx.sess.source_map().span_to_diagnostic_string(span));
            invocations.push(MacroIrInvocation {
                impl_path: compat::clean_def_path(self.tcx, impl_id),
                is_local: impl_id.is_local(),
                span: span_str,
                ir: parsed.unwrap_or(serde_json::Value::Null),
            });
        }
        invocations.sort_by(|a, b| a.impl_path.cmp(&b.impl_path));
        MacroIrSnapshot { invocations }
    }

    /// Run ABI-level checks (`abi_errors`, closed-world `InferType`, `Gate`/`Sealed`).
    pub fn check_abi(&self, sink: &DiagSink) {
        crate::checks::check_abi_layer(self.tcx, self.program, sink);
    }

    /// Build the owned, `serde`-serializable [`ABISnapshot`].
    pub fn snapshot(&self, include_deps: bool) -> ABISnapshot {
        snapshot::build_abi_snapshot(self, include_deps)
    }

    /// Reconstruct the semantic [`DttIR<'a, 'tcx>`] query view from this `ABI`.
    pub fn reconstruct_ir(self) -> DttIR<'a, 'tcx> {
        DttIR::from_abi(self)
    }
}

/// Evaluate a `&'static str` associated constant `DefId` into an owned `String`.
fn eval_str_const<'tcx>(tcx: TyCtxt<'tcx>, def_id: DefId) -> Option<String> {
    let val = tcx
        .const_eval_poly(def_id)
        .ok()?;
    let rustc_middle::mir::ConstValue::Slice { alloc_id, meta } = val else {
        return None;
    };
    let len = usize::try_from(meta).ok()?;
    let alloc = tcx.global_alloc(alloc_id).unwrap_memory();
    let bytes = alloc.inner().inspect_with_uninit_and_ptr_outside_interpreter(0..len);
    std::str::from_utf8(bytes).ok().map(ToOwned::to_owned)
}
