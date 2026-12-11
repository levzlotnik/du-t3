//! Phase 1 — Eager collection of the crate's DTT world (`TyCtxt<'tcx>` →
//! `Program<'tcx>`) using the self-hosted `du_t3_core::Dtt::IsDtt` discovery
//! trait (re-exported as `du_t3::Dtt::IsDtt`).

#![allow(dead_code)]

use std::collections::HashMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt, TyKind};

mod collect;
mod expr_kind;
mod types;

#[allow(unused_imports)]
pub use expr_kind::{ExprKind, classify_expr_kind, decode_expr_kind};
#[allow(unused_imports)]
pub use types::{
    ArmDef, AttachmentDef, ComputeBlockDef, CtorDef, DeclZfnDef, Domain, DuplicateArm, GateImpl,
    InferImpl, KernelDefs, StructItemDef, StructLitDef, ZenumDef, ZfnDef, ZfnKind, ZstructDef,
};

/// Unified cross-linked DTT program IR collected once in `after_expansion`.
pub struct Program<'tcx> {
    /// Kernel `DefId`s.
    pub kernel: KernelDefs,
    /// All discovered DTT domains (local + upstream), keyed by domain module `DefId`.
    pub domains: HashMap<DefId, Domain>,
    /// Reverse index: `AsType` struct `DefId` → domain module `DefId`.
    pub as_type_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: `AsTrait` trait `DefId` → domain module `DefId`.
    pub as_trait_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: `formation::Gate` or `seal::Sealed` trait `DefId` → domain module `DefId`.
    pub gate_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: `zstruct`/`decl zfn` `Interface` trait `DefId` → domain module `DefId`.
    pub iface_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: constructor struct `DefId` → `(domain_mod_id, ctor_index)`.
    pub ctor_to_domain: HashMap<DefId, (DefId, usize)>,
    /// All discovered functions (local + upstream top-level `zfn` +
    /// local `_match_k`), keyed by function module `DefId`.
    pub functions: HashMap<DefId, ZfnDef<'tcx>>,
    /// Deterministic order of local function module `DefId`s for diagnostics.
    pub local_fn_order: Vec<DefId>,
    /// All `impl InferType` across local + upstream crates.
    pub infer_type_impls: Vec<InferImpl<'tcx>>,
    /// All local impls of any DTT domain's `Gate` or `seal::Sealed`.
    pub local_gate_impls: Vec<GateImpl<'tcx>>,
    /// All discovered ad-hoc signature attachments (local + upstream).
    pub attachments: Vec<AttachmentDef<'tcx>>,
}

impl<'tcx> Program<'tcx> {
    /// Eagerly collect the entire DTT program from `tcx`. Returns `None` if
    /// the kernel crate (`du_t3_core`, or the `du_t3` facade re-exporting it)
    /// is not linked (or is the kernel itself before `Dtt` meta-traits apply
    /// to user items).
    pub fn collect(tcx: TyCtxt<'tcx>) -> Option<Self> {
        collect::collect_program(tcx)
    }

    /// Resolve a trait `DefId` (or `TypeCheck<Dom::AsType<...>>`) to its
    /// owning DTT `Domain` module `DefId`.
    pub fn domain_of_bound(&self, clause: ty::Clause<'tcx>) -> Option<DefId> {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            return None;
        };
        let tr = tp.def_id();
        if let Some(&dom) = self.as_trait_to_domain.get(&tr) {
            return Some(dom);
        }
        if tr == self.kernel.type_check {
            if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                if let TyKind::Adt(adt, _) = arg_ty.kind() {
                    return self.as_type_to_domain.get(&adt.did()).copied();
                }
            }
        }
        None
    }
}
