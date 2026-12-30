//! Semantic program query view (`DttIR<'tcx>`).
//!
//! `DttIR<'tcx>` is reconstructed from an [`ABI<'tcx>`] and exposes
//! method-driven queries over semantic DTT entities (`zenum`, `zstruct`,
//! `decl zfn`, `zfn`, `match`, `block`, `struct_lit`, `attachment`, `hole`)
//! rather than exposing raw internal tables.

use std::collections::HashSet;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{Ty, TyCtxt};

use crate::abi::ABI;
use crate::diag::DiagSink;
use crate::holes::HoleInfo;
use crate::pretty;
use crate::program::{
    AttachmentDef, AttachmentId, BlockDef, BlockId, DeclZfnDef, DeclZfnId, HoleId, MatchDef,
    MatchId, ModuleId, Program, StructLitDef, StructLitId, ZenumDef, ZenumId, ZfnDef, ZfnId,
    ZstructDef, ZstructId,
};
use crate::snapshot::{self, DttIRSnapshot};

/// Semantic query handle over a reconstructed DTT program.
pub struct DttIR<'a, 'tcx> {
    /// Underlying raw trait-level ABI handle.
    abi: ABI<'a, 'tcx>,
    /// Precomputed O(1) set of macro-generated `DefId`s.
    generated_defs: HashSet<DefId>,
}

impl<'a, 'tcx> DttIR<'a, 'tcx> {
    /// Construct `DttIR<'a, 'tcx>` from a collected [`ABI<'a, 'tcx>`].
    pub fn from_abi(abi: ABI<'a, 'tcx>) -> Self {
        let prog = abi.program();
        let mut generated_defs = HashSet::new();
        for &did in prog.modules.keys() {
            generated_defs.insert(did);
        }
        for zfn in prog.zfns.values() {
            if let Some(d) = zfn.surface_alias {
                generated_defs.insert(d);
            }
            if let Some(d) = zfn.app_struct {
                generated_defs.insert(d);
            }
            generated_defs.insert(zfn.as_term);
        }
        for att in prog.attachments.values() {
            generated_defs.insert(att.lambda_def);
            generated_defs.insert(att.iface_impl);
        }
        Self {
            abi,
            generated_defs,
        }
    }

    /// The underlying raw trait-level [`ABI<'a, 'tcx>`] handle.
    pub fn abi(&self) -> &ABI<'a, 'tcx> {
        &self.abi
    }

    /// The backing `rustc` typing context.
    pub fn tcx(&self) -> TyCtxt<'tcx> {
        self.abi.tcx()
    }

    /// Borrow the underlying [`Program<'tcx>`] table during incremental migration.
    pub fn program(&self) -> &Program<'tcx> {
        self.abi.program()
    }

    /// Look up the [`ModuleId`] for any DTT module `DefId`.
    pub fn module(&self, def_id: DefId) -> Option<ModuleId> {
        self.abi.program().modules.get(&def_id).copied()
    }

    /// Look up a `zenum` domain definition.
    pub fn zenum(&self, id: ZenumId) -> Option<&ZenumDef> {
        self.abi.program().zenums.get(&id)
    }

    /// Look up a `zstruct` domain definition.
    pub fn zstruct(&self, id: ZstructId) -> Option<&ZstructDef> {
        self.abi.program().zstructs.get(&id)
    }

    /// Look up a `decl zfn` Pi signature definition.
    pub fn decl_zfn(&self, id: DeclZfnId) -> Option<&DeclZfnDef> {
        self.abi.program().decl_zfns.get(&id)
    }

    /// Look up a standalone `zfn` definition.
    pub fn zfn(&self, id: ZfnId) -> Option<&ZfnDef> {
        self.abi.program().zfns.get(&id)
    }

    /// Look up a local `_match_k` definition.
    pub fn match_def(&self, id: MatchId) -> Option<&MatchDef<'tcx>> {
        self.abi.program().matches.get(&id)
    }

    /// Look up a local `_block_k` definition.
    pub fn block(&self, id: BlockId) -> Option<&BlockDef<'tcx>> {
        self.abi.program().blocks.get(&id)
    }

    /// Look up a local `_struct_k` struct-literal definition.
    pub fn struct_lit(&self, id: StructLitId) -> Option<&StructLitDef<'tcx>> {
        self.abi.program().struct_lits.get(&id)
    }

    /// Look up a Pi signature attachment definition.
    pub fn attachment(&self, id: AttachmentId) -> Option<&AttachmentDef<'tcx>> {
        self.abi.program().attachments.get(&id)
    }

    /// Look up a named typed hole (`?name`) definition.
    pub fn hole(&self, id: HoleId) -> Option<&HoleInfo<'tcx>> {
        self.abi.program().holes.get(&id)
    }

    /// Deterministic order of local standalone `zfn` IDs.
    pub fn local_zfns(&self) -> &[ZfnId] {
        &self.abi.program().local_zfns
    }

    /// Deterministic order of local `_match_k` IDs.
    pub fn local_matches(&self) -> &[MatchId] {
        &self.abi.program().local_matches
    }

    /// Deterministic order of local `_block_k` IDs.
    pub fn local_blocks(&self) -> &[BlockId] {
        &self.abi.program().local_blocks
    }

    /// Deterministic order of local `_struct_k` IDs.
    pub fn local_struct_lits(&self) -> &[StructLitId] {
        &self.abi.program().local_struct_lits
    }

    /// Whether `def_id` belongs to macro-generated DTT lowering or a surface alias.
    pub fn is_generated_def(&self, def_id: DefId) -> bool {
        if self.generated_defs.contains(&def_id) {
            return true;
        }
        let tcx = self.tcx();
        let mut cur = tcx.opt_parent(def_id);
        while let Some(parent) = cur {
            if self.abi.program().modules.contains_key(&parent) {
                return true;
            }
            cur = tcx.opt_parent(parent);
        }
        false
    }

    /// Render a `rustc` type in surface DTT syntax.
    pub fn pretty_ty(&self, ty: Ty<'tcx>) -> String {
        pretty::pretty_ty_structural(self.tcx(), self.abi.program(), ty)
    }

    /// Run ABI-level checks (`checks::abi`).
    pub fn check_abi(&self, sink: &DiagSink) {
        self.abi.check_abi(sink);
    }

    /// Run semantic IR checks (`checks::ir`).
    pub fn check_ir(&self, sink: &DiagSink) {
        crate::checks::check_ir_layer(self.tcx(), self.abi.program(), sink);
    }

    /// Run both ABI and semantic IR checks.
    pub fn check_all(&self, sink: &DiagSink) {
        crate::checks::run_all(self.tcx(), self.abi.program(), sink);
    }

    /// Build the owned, `serde`-serializable [`DttIRSnapshot`].
    pub fn snapshot(&self, item_filter: Option<&str>, include_deps: bool) -> DttIRSnapshot {
        snapshot::build_driver_snapshot(self, item_filter, include_deps)
    }
}
