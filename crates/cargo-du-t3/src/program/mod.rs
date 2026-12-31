//! Phase 1 — Unified eager collection of the crate's DTT world (`TyCtxt<'tcx>`
//! → `Program<'tcx>`) in a single pass over `tcx.all_impls(du_t3_core::Expr)`
//! producing deep-embedded [`ExprKind`] trees and statically typed module IDs.

#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, HashSet};

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};

mod collect;
mod expr_decode;
mod expr_kind;
mod ids;
mod types;

#[allow(unused_imports)]
pub use crate::holes::{
    DirectObligation, HoleBinding, HoleGoal, HoleInfo, HoleSite, HoleSuggestions,
    IndirectObligation,
};
#[allow(unused_imports)]
pub use expr_decode::classify_expr_kind;
#[allow(unused_imports)]
pub use expr_kind::{
    BRecMatcherExpr, BRecMotiveExpr, BRecStepImplExpr, BelowEntryExpr, BelowLargeMatcherExpr,
    BelowMotiveFamilyExpr, BelowPairExpr, BelowPairTypeExpr, BlockExpr, DefaultMotiveExpr,
    DomainTypeExpr, ExprKind, HoleEnclosingExpr, HoleExpr, IndexPlaceholderExpr, MatchArmExpr,
    MatchAsTypeExpr, MatchExpr, MatcherExpr, MatcherLikeExpr, MotiveExpr, MotiveLikeExpr,
    PiAppExpr, PiLambdaExpr, PiMotiveLamExpr, PiMotiveStepExpr, PiTypeExpr, SortBumpExpr,
    SortWrapExpr, StructCarrierExpr, TypeSortExpr, ZenumCtorExpr, ZenumTypeExpr, ZfnAppExpr,
    ZfnTermExpr, ZstructDataExpr, ZstructTypeExpr,
};
#[allow(unused_imports)]
pub use ids::{
    AttachmentId, BlockId, DeclZfnId, DomainId, DomainRef, HoleId, MatchId, MatchKind, MatchOwner,
    MatchScrut, ModuleId, ModuleRef, StructLitId, ZenumId, ZfnBody, ZfnId, ZfnTarget, ZstructId,
};
#[allow(unused_imports)]
pub use types::{
    AbiError, ArmDef, AttachmentDef, BlockDef, CtorDef, DeclZfnDef, DuplicateArm, ExprEntry,
    GateImpl, InferImpl, KernelDefs, MatchDef, StdDefs, StructItemDef, StructLitDef, ZenumDef,
    ZfnDef, ZstructDef,
};

/// Unified cross-linked DTT program IR collected once in `after_expansion` from
/// a single pass over `tcx.all_impls(Dtt::Expr)` and the 27 global `Dtt::*`
/// marker traits.
pub struct Program<'tcx> {
    /// Kernel `DefId`s (`Expr`, `HasEval`, `Normalizes`, `IsDefEq`, `Type`,
    /// `InferType`, `OfType`, `Dtt::Evaluator`, the 27 global `Dtt::*` marker
    /// traits, `BelowPairProj`, and all 30 `ExprKind` tags).
    pub kernel: KernelDefs,
    /// `du_t3::std` `DefId`s for exact literal pretty-printing (`None` only when
    /// `du_t3::std` is not enabled).
    pub std_defs: Option<StdDefs>,
    /// Structural ABI errors discovered during Phase 1 collection (emitted as
    /// hard `[dtt]` diagnostics in Phase 2A).
    pub abi_errors: Vec<AbiError>,
    /// All classified `impl Dtt::Expr` entries keyed by `Self` ADT `DefId`.
    pub exprs: HashMap<DefId, ExprEntry<'tcx>>,
    /// Classified `Self` ADT `DefId`s grouped by immediate enclosing module `DefId`.
    pub exprs_by_mod: HashMap<DefId, Vec<DefId>>,
    /// Uniform typed module index: any DTT module `DefId` → [`ModuleId`].
    pub modules: HashMap<DefId, ModuleId>,
    /// All discovered `zenum` domains (local + upstream).
    pub zenums: HashMap<ZenumId, ZenumDef>,
    /// All discovered `zstruct` domains (local + upstream).
    pub zstructs: HashMap<ZstructId, ZstructDef>,
    /// All discovered `decl zfn` Pi signatures (local + upstream).
    pub decl_zfns: HashMap<DeclZfnId, DeclZfnDef>,
    /// All discovered standalone `zfn` clause-functions (local + upstream).
    pub zfns: HashMap<ZfnId, ZfnDef>,
    /// All discovered local `_match_k` capture modules.
    pub matches: HashMap<MatchId, MatchDef<'tcx>>,
    /// All discovered local `_block_k` compute-block modules.
    pub blocks: HashMap<BlockId, BlockDef<'tcx>>,
    /// All discovered local `_struct_k` struct-literal carrier modules.
    pub struct_lits: HashMap<StructLitId, StructLitDef<'tcx>>,
    /// All discovered Pi signature attachments (local + upstream).
    pub attachments: HashMap<AttachmentId, AttachmentDef<'tcx>>,
    /// All discovered named typed holes (`?name`) with deep-embedded `'tcx` analysis.
    pub holes: HashMap<HoleId, HoleInfo<'tcx>>,
    /// Deterministic local standalone `zfn` order.
    pub local_zfns: Vec<ZfnId>,
    /// Deterministic local `_match_k` order.
    pub local_matches: Vec<MatchId>,
    /// Deterministic local `_block_k` order.
    pub local_blocks: Vec<BlockId>,
    /// Deterministic local `_struct_k` order.
    pub local_struct_lits: Vec<StructLitId>,
    /// Deterministic local `?name` hole order.
    pub local_holes: Vec<HoleId>,
    /// Named holes grouped by surface hole name (`name` → holes across functions).
    pub holes_by_name: BTreeMap<String, Vec<HoleId>>,
    /// Attachments grouped by target `decl zfn` signature.
    pub attachments_by_sig: HashMap<DeclZfnId, Vec<AttachmentId>>,
    /// Attachments grouped by target standalone `zfn`.
    pub attachments_by_zfn: HashMap<ZfnId, Vec<AttachmentId>>,
    /// Reverse index: `AsType` struct `DefId` → [`DomainId`].
    pub as_type_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `intro::Intro` trait `DefId` → [`DomainId`].
    pub intro_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: canonical `Value` judgement trait `DefId` → [`DomainId`].
    pub canonical_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `Term` trait `DefId` → [`DomainId`].
    pub term_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `Expr` judgement trait `DefId` → [`DomainId`] (the
    /// field name is historical; these are the `Dtt::Expr` subtraits).
    pub value_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::{small,large}::Motive` trait `DefId` → [`DomainId`].
    pub motive_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::{small,large}::Matcher` trait `DefId` → [`DomainId`].
    pub matcher_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::{small,large}::Elim` trait `DefId` → [`DomainId`].
    pub elim_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::{small,large}::Elim::Rec` assoc `DefId` → [`DomainId`].
    pub elim_assoc_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::large::LargerType` trait `DefId` → [`DomainId`].
    pub larger_type_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::large::LargeInfer` trait `DefId` → [`DomainId`].
    pub large_infer_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `elim::large::LargeInfer::__DttUnwrap` assoc `DefId` → [`DomainId`].
    pub large_unwrap_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `below::BRecMatcher` struct `DefId` → [`ZenumId`].
    pub brec_matcher_to_zenum: HashMap<DefId, ZenumId>,
    /// Reverse index: `below::BRecStep` trait `DefId` → [`ZenumId`].
    pub brec_step_to_zenum: HashMap<DefId, ZenumId>,
    /// Reverse index: `formation::Gate` or `seal::Sealed` trait `DefId` → [`DomainId`].
    pub gate_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `zstruct` / `decl zfn` `Interface` trait `DefId` → [`DomainId`].
    pub iface_to_domain: HashMap<DefId, DomainId>,
    /// Reverse index: `zstruct` `intro::Data` carrier `DefId` → [`ZstructId`].
    pub data_to_zstruct: HashMap<DefId, ZstructId>,
    /// Reverse index: return [`DomainId`] → `zfn`s whose `InferType::Type`
    /// targets that domain, pre-sorted local-first then by `clean_def_path`.
    pub zfns_by_return_domain: HashMap<DomainId, Vec<ZfnId>>,
    /// Reverse index: domain [`DomainId`] → `zfn`s defined inside its
    /// `impl Dom { ... }` module, pre-sorted local-first then by path.
    pub zfns_by_domain: HashMap<DomainId, Vec<ZfnId>>,
    /// Expression carrier `DefId`s that contain a named hole or transitively
    /// depend on a `zfn` whose body contains one.
    pub hole_dependent_defs: HashSet<DefId>,
    /// Reverse index: `zstruct` nominal field-projection struct `DefId` → [`ZstructId`].
    pub field_proj_to_zstruct: HashMap<DefId, ZstructId>,
    /// Reverse index: bare `pub struct Fn<...>` `DefId` → [`ZfnId`].
    pub app_struct_to_zfn: HashMap<DefId, ZfnId>,
    /// Reverse index: `__du_t3_compute_<Fn>::__LocalEval` alias `DefId` → [`ZfnId`].
    pub step_alias_to_zfn: HashMap<DefId, ZfnId>,
    /// Reverse index: `_block_k::Block__CanCall` trait `DefId` → [`BlockId`].
    pub compute_block_to_block: HashMap<DefId, BlockId>,
    /// Reverse index: `_block_k::_Let_d` layer supertrait `DefId` → [`BlockId`].
    pub capture_to_block: HashMap<DefId, BlockId>,
    /// Reverse index: `_match_k::Matcher` / `_match_k::StepImpl` struct `DefId` → [`MatchId`].
    pub matcher_struct_to_match: HashMap<DefId, MatchId>,
    /// Reverse index: `_match_k::Input` trait `DefId` → [`MatchId`].
    pub match_input_to_match: HashMap<DefId, MatchId>,
    /// Reverse index: `_match_k::ArmCheck` trait `DefId` → [`MatchId`].
    pub arm_check_to_match: HashMap<DefId, MatchId>,
    /// Reverse index: `zfn::_ReturnCheck` trait `DefId` → [`ZfnId`].
    pub return_check_to_zfn: HashMap<DefId, ZfnId>,
    /// Reverse index: `decl zfn::ReturnCheck` trait `DefId` → [`DeclZfnId`].
    pub return_check_to_sig: HashMap<DefId, DeclZfnId>,
    /// Reverse index: `zenum` constructor struct `DefId` → `(ZenumId, ctor_index)`.
    pub ctor_to_zenum: HashMap<DefId, (ZenumId, usize)>,
    /// All `impl InferType` across local + upstream crates.
    pub infer_type_impls: Vec<InferImpl<'tcx>>,
    /// All local impls of any DTT domain's `Gate` or `seal::Sealed`.
    pub local_gate_impls: Vec<GateImpl<'tcx>>,
}

impl<'tcx> Program<'tcx> {
    /// Eagerly collect the entire DTT program from `tcx`. Returns `None` if
    /// the kernel crate (`du_t3_core`) is not linked.
    pub fn collect(tcx: TyCtxt<'tcx>) -> Option<Self> {
        collect::collect_program(tcx)
    }

    /// Collect the DTT program without running per-hole goal/suggestion
    /// analysis; [`Self::holes`] still carries every hole's name, owner, and
    /// span for fast baseline and non-hole check passes.
    pub fn collect_light(tcx: TyCtxt<'tcx>) -> Option<Self> {
        collect::collect_program_light(tcx)
    }

    /// Look up any DTT module by its `DefId`, returning a typed [`ModuleRef`].
    pub fn module(&self, def_id: DefId) -> Option<ModuleRef<'_, 'tcx>> {
        match *self.modules.get(&def_id)? {
            ModuleId::Zenum(id) => self.zenums.get(&id).map(ModuleRef::Zenum),
            ModuleId::Zstruct(id) => self.zstructs.get(&id).map(ModuleRef::Zstruct),
            ModuleId::DeclZfn(id) => self.decl_zfns.get(&id).map(ModuleRef::DeclZfn),
            ModuleId::Zfn(id) => self.zfns.get(&id).map(ModuleRef::Zfn),
            ModuleId::Match(id) => self.matches.get(&id).map(ModuleRef::Match),
            ModuleId::Block(id) => self.blocks.get(&id).map(ModuleRef::Block),
            ModuleId::StructLit(id) => self.struct_lits.get(&id).map(ModuleRef::StructLit),
            ModuleId::Attachment(id) => self.attachments.get(&id).map(ModuleRef::Attachment),
            ModuleId::Hole(id) => self.holes.get(&id).map(ModuleRef::Hole),
        }
    }

    /// Look up any domain (`zenum`, `zstruct`, or `decl zfn`) by its [`DomainId`].
    pub fn domain(&self, id: DomainId) -> Option<DomainRef<'_>> {
        match id {
            DomainId::Zenum(id) => self.zenums.get(&id).map(DomainRef::Zenum),
            DomainId::Zstruct(id) => self.zstructs.get(&id).map(DomainRef::Zstruct),
            DomainId::DeclZfn(id) => self.decl_zfns.get(&id).map(DomainRef::DeclZfn),
        }
    }

    /// Iterate over all discovered domains (`zenum`, `zstruct`, `decl zfn`).
    pub fn all_domains(&self) -> impl Iterator<Item = DomainRef<'_>> {
        self.zenums
            .values()
            .map(DomainRef::Zenum)
            .chain(self.zstructs.values().map(DomainRef::Zstruct))
            .chain(self.decl_zfns.values().map(DomainRef::DeclZfn))
    }

    /// Resolve a domain point-judgement trait (`Value`, `Canonical`, or `Term`)
    /// to its owning [`DomainId`].
    pub fn domain_judgement_to_domain(&self, tr_did: DefId) -> Option<DomainId> {
        self.value_to_domain
            .get(&tr_did)
            .or_else(|| self.canonical_to_domain.get(&tr_did))
            .or_else(|| self.term_to_domain.get(&tr_did))
            .copied()
    }

    /// Resolve a domain's surface display `DefId` for a `zfn` (`app_struct`
    /// when available, else `zfn_id.0`).
    pub fn zfn_display_def_id(&self, id: ZfnId) -> DefId {
        self.zfns
            .get(&id)
            .map(ZfnDef::display_def_id)
            .unwrap_or(id.0)
    }

    /// Classify an arbitrary `Ty<'tcx>` in `param_env` into its deep-embedded
    /// [`ExprKind`] tree.
    pub fn classify_expr(
        &self,
        tcx: TyCtxt<'tcx>,
        param_env: ty::ParamEnv<'tcx>,
        ty: Ty<'tcx>,
    ) -> Option<ExprKind<'tcx>> {
        classify_expr_kind(tcx, &self.kernel, param_env, ty)
    }

    /// Whether `ty` is or transitively contains a named typed-hole carrier or
    /// an expression carrier that depends on one.
    pub fn ty_contains_hole(&self, ty: Ty<'tcx>) -> bool {
        match ty.kind() {
            TyKind::Adt(adt, args) => {
                self.hole_dependent_defs.contains(&adt.did())
                    || args.types().any(|t| self.ty_contains_hole(t))
            }
            TyKind::Alias(_, alias) => alias.args.types().any(|t| self.ty_contains_hole(t)),
            TyKind::Tuple(tys) => tys.iter().any(|t| self.ty_contains_hole(t)),
            TyKind::Array(t, _) | TyKind::Slice(t) => self.ty_contains_hole(*t),
            TyKind::Ref(_, t, _) => self.ty_contains_hole(*t),
            _ => false,
        }
    }

    /// Whether `def_id` is the kernel's self-hosted `du_t3_core::Dtt::ExprKind`
    /// meta-domain module (excluded from user-facing domain listings).
    pub fn is_kernel_meta_domain(&self, def_id: DefId) -> bool {
        def_id == self.kernel.expr_kind_mod
    }

    /// Whether `ty` is an associated-type projection or carrier ADT defined
    /// inside a lowered helper module (`_match_k`, `_block_k`, or `_struct_k`).
    pub fn is_child_helper_proj(&self, tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> bool {
        if let TyKind::Adt(adt, _) = ty.kind() {
            if matches!(
                self.exprs.get(&adt.did()).map(|e| &e.kind),
                Some(ExprKind::Match(_) | ExprKind::Block(_))
            ) {
                return true;
            }
        }
        let Some((did, _)) = crate::compat::as_projection(ty) else {
            return false;
        };
        let parent_mod = tcx.parent(tcx.parent(did));
        matches!(
            self.modules.get(&parent_mod),
            Some(ModuleId::Match(_) | ModuleId::Block(_) | ModuleId::StructLit(_))
        )
    }

    /// Resolve a trait `DefId` (`Value`/`Canonical`/`Term` or `OfType<Dom::AsType<...>>`)
    /// to its owning DTT [`DomainId`].
    pub fn domain_of_bound(&self, clause: ty::Clause<'tcx>) -> Option<DomainId> {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            return None;
        };
        let tr = tp.def_id();
        if let Some(dom) = self.domain_judgement_to_domain(tr) {
            return Some(dom);
        }
        if tr == self.kernel.of_type {
            if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                if let TyKind::Adt(adt, _) = arg_ty.kind() {
                    return self.as_type_to_domain.get(&adt.did()).copied();
                }
            }
        }
        None
    }
}
