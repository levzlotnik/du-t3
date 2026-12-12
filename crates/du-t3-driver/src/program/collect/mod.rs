//! Phase 1 unified collection orchestrated through three symmetric, pure
//! layers:
//! - **Trait layer (`traits.rs`)**: [`traits::GlobalTraitCollect`] discovers
//!   all subtraits of the 10 global `Dtt::*` kernel markers into typed fields
//!   of [`traits::GlobalTraits`].
//! - **Expr layer (`expr_kind.rs`)**: `ExprDecode` / `ExprView` decodes every
//!   `impl Dtt::Expr` into its deep-embedded `ExprKind<'tcx>` tree.
//! - **Entity layer (`domains.rs`, `funcs.rs`)**: [`DriverCollect`] lets each
//!   entity table collect itself from an immutable [`CollectCtx`].

mod domains;
mod funcs;
mod kernel;
pub mod traits;

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};

use crate::compat;
use crate::holes::HoleInfo;

use super::Program;
use super::expr_decode::{ExprView, RawExprMap, decode_raw_expr};
use super::ids::{
    AttachmentId, BlockId, CanCallOwner, DeclZfnId, DomainId, HoleId, MatchId, MatchScrut,
    ModuleId, StructLitId, ZenumId, ZfnBody, ZfnId, ZfnTarget, ZstructId,
};
use super::types::{
    AbiError, AttachmentDef, BlockDef, DeclZfnDef, ExprEntry, GateImpl, InferImpl, KernelDefs,
    MatchDef, StructLitDef, ZenumDef, ZfnDef, ZstructDef,
};
use traits::GlobalTraits;

/// Pure return value of collecting one typed Phase 1 table.
pub(super) struct Collected<Id, T> {
    /// Collected entity table.
    pub items: HashMap<Id, T>,
    /// Structural ABI violations discovered while collecting `items`.
    pub errors: Vec<AbiError>,
}

/// Uniform Phase 1 entity collection trait: each entity table in [`Program`]
/// collects itself from `tcx` and immutable [`CollectCtx`].
pub(super) trait DriverCollect<'tcx>: Sized {
    /// Typed module key (`ZenumId`, `ZstructId`, `DeclZfnId`, `ZfnId`,
    /// `MatchId`, `BlockId`, `StructLitId`, `AttachmentId`, `HoleId`).
    type Id: Copy + Eq + Hash;

    /// Collect all instances of `Self` from `tcx` and immutable `ctx`.
    fn collect_all(tcx: TyCtxt<'tcx>, ctx: &CollectCtx<'tcx>) -> Collected<Self::Id, Self>;
}

/// Immutable Phase 1 collection context advanced through clean value stages.
pub(super) struct CollectCtx<'tcx> {
    pub kernel: KernelDefs,
    pub global_traits: GlobalTraits,
    pub ctor_infer_map: HashMap<DefId, DefId>,
    pub raw_exprs: RawExprMap<'tcx>,
    pub deferred_match_exprs: Vec<(DefId, DefId, Ty<'tcx>)>,
    pub deferred_holes: Vec<(DefId, DefId, Ty<'tcx>, Ty<'tcx>)>,
    pub exprs: HashMap<DefId, ExprEntry<'tcx>>,
    pub exprs_by_mod: HashMap<DefId, Vec<DefId>>,
    pub zenums: HashMap<ZenumId, ZenumDef>,
    pub zstructs: HashMap<ZstructId, ZstructDef>,
    pub decl_zfns: HashMap<DeclZfnId, DeclZfnDef>,
    pub zfns: HashMap<ZfnId, ZfnDef>,
    pub blocks: HashMap<BlockId, BlockDef<'tcx>>,
    pub struct_lits: HashMap<StructLitId, StructLitDef<'tcx>>,
    pub ill_formed_matchers: Vec<(MatchId, DefId, DomainId)>,
}

impl<'tcx> CollectCtx<'tcx> {
    /// Iterate all decoded `impl Dtt::Expr` entries whose `ExprKind` payload
    /// matches `E`.
    pub(super) fn exprs_of<'a, E: ExprView<'tcx> + 'a>(
        &'a self,
    ) -> impl Iterator<Item = (&'a ExprEntry<'tcx>, &'a E)> {
        self.exprs
            .values()
            .filter_map(|entry| E::from_kind(&entry.kind).map(|e| (entry, e)))
    }

    /// Walk `tcx.parent` upward from a nested helper module to its enclosing
    /// standalone [`ZfnId`].
    pub(super) fn enclosing_zfn(&self, tcx: TyCtxt<'_>, mut cur: DefId) -> Option<ZfnId> {
        loop {
            let parent = tcx.opt_parent(cur)?;
            let candidate = ZfnId(parent);
            if self.zfns.contains_key(&candidate) {
                return Some(candidate);
            }
            cur = parent;
        }
    }

    /// Initial Phase 1 scan over `InferType` and `Expr` impls, decoding all
    /// non-deferred, non-hole expressions strictly from `raw_exprs`.
    fn scan(
        tcx: TyCtxt<'tcx>,
        kernel: KernelDefs,
        global_traits: GlobalTraits,
    ) -> (Self, Vec<InferImpl<'tcx>>) {
        let mut infer_type_impls = Vec::new();
        let mut ctor_infer_map = HashMap::new();
        for impl_id in tcx.all_impls(kernel.infer_type) {
            let trait_ref = compat::impl_trait_ref(tcx, impl_id);
            let target_ty = compat::impl_assoc_type_by_def(tcx, impl_id, kernel.infer_type_assoc)
                .map(|(_, ty, _)| ty);
            if let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() {
                ctor_infer_map.entry(self_adt.did()).or_insert(impl_id);
            }
            infer_type_impls.push(InferImpl {
                impl_def_id: impl_id,
                is_local: impl_id.is_local(),
                self_ty: trait_ref.self_ty(),
                target_ty,
                span: tcx.def_span(impl_id),
            });
        }

        let mut raw_exprs: RawExprMap<'tcx> = HashMap::new();
        let mut deferred_match_exprs = Vec::new();
        for impl_id in tcx.all_impls(kernel.expr_trait) {
            let trait_ref = compat::impl_trait_ref(tcx, impl_id);
            let self_ty = trait_ref.self_ty();
            let TyKind::Adt(self_adt, _) = self_ty.kind() else {
                continue;
            };
            let self_did = self_adt.did();
            if self_did.is_local() && global_traits.arm_checks.contains_key(&tcx.parent(self_did)) {
                deferred_match_exprs.push((self_did, impl_id, self_ty));
                continue;
            }
            let Some((_, kind_ty, _)) =
                compat::impl_assoc_type_by_def(tcx, impl_id, kernel.expr_kind_assoc)
            else {
                continue;
            };
            raw_exprs
                .entry(self_did)
                .or_insert((impl_id, self_ty, kind_ty));
        }

        let mut exprs = HashMap::with_capacity(raw_exprs.len());
        let mut exprs_by_mod: HashMap<DefId, Vec<DefId>> = HashMap::new();
        let mut deferred_holes = Vec::new();
        for (&def_id, &(impl_def_id, self_ty, kind_ty)) in &raw_exprs {
            if matches!(kind_ty.kind(), TyKind::Adt(kadt, _) if kadt.did() == kernel.expr_kind_hole)
            {
                deferred_holes.push((def_id, impl_def_id, self_ty, kind_ty));
                continue;
            }
            if let Some(kind) = decode_raw_expr(tcx, &kernel, &raw_exprs, self_ty, kind_ty) {
                let mod_id = tcx.parent(def_id);
                exprs_by_mod.entry(mod_id).or_default().push(def_id);
                exprs.insert(
                    def_id,
                    ExprEntry {
                        def_id,
                        impl_def_id,
                        mod_id,
                        span: tcx.def_span(def_id),
                        kind,
                    },
                );
            }
        }

        let ctx = Self {
            kernel,
            global_traits,
            ctor_infer_map,
            raw_exprs,
            deferred_match_exprs,
            deferred_holes,
            exprs,
            exprs_by_mod,
            zenums: HashMap::new(),
            zstructs: HashMap::new(),
            decl_zfns: HashMap::new(),
            zfns: HashMap::new(),
            blocks: HashMap::new(),
            struct_lits: HashMap::new(),
            ill_formed_matchers: Vec::new(),
        };
        (ctx, infer_type_impls)
    }

    /// Advance with top-level domain and `zfn` tables, then decode all
    /// well-formed deferred local `_match_k` and `Hole` expressions strictly
    /// from `raw_exprs` (zero solver fallback).
    fn with_top_level_and_decode_deferred(
        mut self,
        tcx: TyCtxt<'tcx>,
        zenums: HashMap<ZenumId, ZenumDef>,
        zstructs: HashMap<ZstructId, ZstructDef>,
        decl_zfns: HashMap<DeclZfnId, DeclZfnDef>,
        zfns: HashMap<ZfnId, ZfnDef>,
    ) -> Self {
        let mut matcher_to_domain = HashMap::new();
        let mut motive_to_domain = HashMap::new();
        for z in zenums.values() {
            let d = DomainId::Zenum(z.id);
            matcher_to_domain.insert(z.matcher_trait, d);
            motive_to_domain.insert(z.motive_trait, d);
        }

        let mut match_mod_ill_formed: HashMap<DefId, Option<(DomainId, DefId)>> = HashMap::new();
        for &(self_did, _, _) in &self.deferred_match_exprs {
            let match_mod = tcx.parent(self_did);
            match_mod_ill_formed.entry(match_mod).or_insert_with(|| {
                detect_missing_atb_match_dom(
                    tcx,
                    match_mod,
                    &zenums,
                    &matcher_to_domain,
                    &motive_to_domain,
                )
            });
        }

        let mut deferred_well_formed = Vec::new();
        for (self_did, impl_id, self_ty) in std::mem::take(&mut self.deferred_match_exprs) {
            let match_mod = tcx.parent(self_did);
            if let Some(Some((dom_id, matcher_did))) = match_mod_ill_formed.get(&match_mod) {
                if self_did == *matcher_did {
                    self.ill_formed_matchers
                        .push((MatchId(match_mod), self_did, *dom_id));
                }
                continue;
            }
            let Some((_, kind_ty, _)) =
                compat::impl_assoc_type_by_def(tcx, impl_id, self.kernel.expr_kind_assoc)
            else {
                continue;
            };
            self.raw_exprs
                .entry(self_did)
                .or_insert((impl_id, self_ty, kind_ty));
            deferred_well_formed.push((self_did, impl_id, self_ty, kind_ty));
        }

        for (def_id, impl_def_id, self_ty, kind_ty) in deferred_well_formed
            .into_iter()
            .chain(std::mem::take(&mut self.deferred_holes))
        {
            if let Some(kind) =
                decode_raw_expr(tcx, &self.kernel, &self.raw_exprs, self_ty, kind_ty)
            {
                let mod_id = tcx.parent(def_id);
                self.exprs_by_mod.entry(mod_id).or_default().push(def_id);
                self.exprs.insert(
                    def_id,
                    ExprEntry {
                        def_id,
                        impl_def_id,
                        mod_id,
                        span: tcx.def_span(def_id),
                        kind,
                    },
                );
            }
        }

        self.zenums = zenums;
        self.zstructs = zstructs;
        self.decl_zfns = decl_zfns;
        self.zfns = zfns;
        self
    }

    /// Attach collected `_block_k` and `_struct_k` tables before collecting
    /// `_match_k` (so `MatchDef::collect_all` resolves `MatchOwner` cleanly).
    fn with_blocks_and_struct_lits(
        mut self,
        blocks: HashMap<BlockId, BlockDef<'tcx>>,
        struct_lits: HashMap<StructLitId, StructLitDef<'tcx>>,
    ) -> Self {
        self.blocks = blocks;
        self.struct_lits = struct_lits;
        self
    }
}

/// Eagerly collect the entire DTT [`Program`] in one unified pass.
pub(in crate::program) fn collect_program<'tcx>(tcx: TyCtxt<'tcx>) -> Option<Program<'tcx>> {
    let kernel = kernel::discover_kernel(tcx)?;
    let (global_traits, mut abi_errors) = GlobalTraits::discover(tcx, &kernel);
    let (ctx, infer_type_impls) = CollectCtx::scan(tcx, kernel, global_traits);

    let zenums = ZenumDef::collect_all(tcx, &ctx);
    let zstructs = ZstructDef::collect_all(tcx, &ctx);
    let decl_zfns = DeclZfnDef::collect_all(tcx, &ctx);
    let zfns = ZfnDef::collect_all(tcx, &ctx);
    abi_errors.extend(zenums.errors);
    abi_errors.extend(zstructs.errors);
    abi_errors.extend(decl_zfns.errors);
    abi_errors.extend(zfns.errors);

    let ctx = ctx.with_top_level_and_decode_deferred(
        tcx,
        zenums.items,
        zstructs.items,
        decl_zfns.items,
        zfns.items,
    );

    let blocks = BlockDef::collect_all(tcx, &ctx);
    let struct_lits = StructLitDef::collect_all(tcx, &ctx);
    abi_errors.extend(blocks.errors);
    abi_errors.extend(struct_lits.errors);
    let ctx = ctx.with_blocks_and_struct_lits(blocks.items, struct_lits.items);

    let matches = MatchDef::collect_all(tcx, &ctx);
    let attachments = AttachmentDef::collect_all(tcx, &ctx);
    let holes = HoleInfo::collect_all(tcx, &ctx);
    abi_errors.extend(matches.errors);
    abi_errors.extend(attachments.errors);
    abi_errors.extend(holes.errors);

    let mut prog = build_program(
        tcx,
        ctx,
        matches.items,
        attachments.items,
        holes.items,
        infer_type_impls,
        abi_errors,
    );
    crate::holes::analyze_program_holes(tcx, &mut prog);
    Some(prog)
}

/// Derive all typed module indexes, reverse `DefId` maps, deterministic local
/// orders, top-level matches, expression scrutinees, and `StdDefs` from the
/// collected Phase 1 tables.
fn build_program<'tcx>(
    tcx: TyCtxt<'tcx>,
    ctx: CollectCtx<'tcx>,
    mut matches: HashMap<MatchId, MatchDef<'tcx>>,
    attachments: HashMap<AttachmentId, AttachmentDef<'tcx>>,
    holes: HashMap<HoleId, HoleInfo<'tcx>>,
    infer_type_impls: Vec<InferImpl<'tcx>>,
    abi_errors: Vec<AbiError>,
) -> Program<'tcx> {
    let CollectCtx {
        kernel,
        exprs,
        exprs_by_mod,
        zenums,
        zstructs,
        decl_zfns,
        mut zfns,
        blocks,
        struct_lits,
        ..
    } = ctx;

    let mut modules = HashMap::new();
    let mut as_type_to_domain = HashMap::new();
    let mut as_trait_to_domain = HashMap::new();
    let mut motive_to_domain = HashMap::new();
    let mut matcher_to_domain = HashMap::new();
    let mut has_elim_to_domain = HashMap::new();
    let mut elim_assoc_to_domain = HashMap::new();
    let mut gate_to_domain = HashMap::new();
    let mut iface_to_domain = HashMap::new();
    let mut can_call_to_owner = HashMap::new();
    let mut can_call_out_to_owner = HashMap::new();
    let mut compute_block_to_block = HashMap::new();
    let mut capture_to_block = HashMap::new();
    let mut matcher_struct_to_match = HashMap::new();
    let mut match_input_to_match = HashMap::new();
    let mut arm_check_to_match = HashMap::new();
    let mut return_check_to_zfn = HashMap::new();
    let mut return_check_to_sig = HashMap::new();
    let mut ctor_to_zenum = HashMap::new();

    for z in zenums.values() {
        let dom = DomainId::Zenum(z.id);
        modules.insert(z.id.0, ModuleId::Zenum(z.id));
        as_type_to_domain.insert(z.as_type, dom);
        as_trait_to_domain.insert(z.as_trait, dom);
        motive_to_domain.insert(z.motive_trait, dom);
        matcher_to_domain.insert(z.matcher_trait, dom);
        has_elim_to_domain.insert(z.has_elim, dom);
        elim_assoc_to_domain.insert(z.elim_assoc, dom);
        if let Some(g) = z.gate {
            gate_to_domain.insert(g, dom);
        }
        if let Some(s) = z.sealed {
            gate_to_domain.insert(s, dom);
        }
        for (idx, c) in z.ctors.iter().enumerate() {
            ctor_to_zenum.insert(c.def_id, (z.id, idx));
        }
    }
    for s in zstructs.values() {
        let dom = DomainId::Zstruct(s.id);
        modules.insert(s.id.0, ModuleId::Zstruct(s.id));
        as_type_to_domain.insert(s.as_type, dom);
        as_trait_to_domain.insert(s.as_trait, dom);
        motive_to_domain.insert(s.motive_trait, dom);
        matcher_to_domain.insert(s.matcher_trait, dom);
        has_elim_to_domain.insert(s.has_elim, dom);
        elim_assoc_to_domain.insert(s.elim_assoc, dom);
        iface_to_domain.insert(s.iface, dom);
        if let Some(g) = s.gate {
            gate_to_domain.insert(g, dom);
        }
        if let Some(seal) = s.sealed {
            gate_to_domain.insert(seal, dom);
        }
    }
    for d in decl_zfns.values() {
        let dom = DomainId::DeclZfn(d.id);
        modules.insert(d.id.0, ModuleId::DeclZfn(d.id));
        as_type_to_domain.insert(d.as_type, dom);
        as_trait_to_domain.insert(d.as_trait, dom);
        motive_to_domain.insert(d.motive_trait, dom);
        matcher_to_domain.insert(d.matcher_trait, dom);
        has_elim_to_domain.insert(d.has_elim, dom);
        elim_assoc_to_domain.insert(d.elim_assoc, dom);
        iface_to_domain.insert(d.iface, dom);
        if let Some(cc) = d.can_call {
            can_call_to_owner.insert(cc, CanCallOwner::DeclZfn(d.id));
        }
        if let Some(out) = d.out_assoc {
            can_call_out_to_owner.insert(out, CanCallOwner::DeclZfn(d.id));
        }
        if let Some(rc) = d.return_check {
            return_check_to_sig.insert(rc, d.id);
        }
        if let Some(g) = d.gate {
            gate_to_domain.insert(g, dom);
        }
        if let Some(seal) = d.sealed {
            gate_to_domain.insert(seal, dom);
        }
    }
    for zfn in zfns.values() {
        modules.insert(zfn.id.0, ModuleId::Zfn(zfn.id));
        if let Some(cc) = zfn.can_call {
            can_call_to_owner.insert(cc, CanCallOwner::Zfn(zfn.id));
        }
        if let Some(out) = zfn.out_assoc {
            can_call_out_to_owner.insert(out, CanCallOwner::Zfn(zfn.id));
        }
        if let Some(rc) = zfn.return_check_trait {
            return_check_to_zfn.insert(rc, zfn.id);
        }
    }
    for blk in blocks.values() {
        modules.insert(blk.id.0, ModuleId::Block(blk.id));
        compute_block_to_block.insert(blk.compute_trait, blk.id);
        if let Some(cap) = blk.capture_trait {
            capture_to_block.insert(cap, blk.id);
        }
    }
    for sl in struct_lits.values() {
        modules.insert(sl.id.0, ModuleId::StructLit(sl.id));
    }
    for m in matches.values() {
        modules.insert(m.id.0, ModuleId::Match(m.id));
        matcher_struct_to_match.insert(m.matcher_struct, m.id);
        if let Some(inp) = m.input_trait {
            match_input_to_match.insert(inp, m.id);
        }
        if let Some(ac) = m.arm_check_trait {
            arm_check_to_match.insert(ac, m.id);
        }
    }
    for a in attachments.values() {
        modules.insert(a.id.0, ModuleId::Attachment(a.id));
    }
    for h in holes.values() {
        modules.insert(h.id.0, ModuleId::Hole(h.id));
    }

    let top_pairs: Vec<(ZfnId, MatchId)> = zfns
        .values()
        .filter_map(|zfn| {
            funcs::detect_top_match(
                tcx,
                &kernel,
                &elim_assoc_to_domain,
                &matcher_struct_to_match,
                zfn,
            )
            .map(|mid| (zfn.id, mid))
        })
        .collect();
    for (zfn_id, mid) in top_pairs {
        if let Some(zfn) = zfns.get_mut(&zfn_id) {
            let eval_impl = match zfn.body {
                ZfnBody::Direct { eval_impl, .. } | ZfnBody::Match { eval_impl, .. } => eval_impl,
            };
            zfn.body = ZfnBody::Match {
                eval_impl,
                match_id: mid,
            };
        }
        if let Some(m) = matches.get_mut(&mid) {
            m.is_top_match = true;
        }
    }

    let mut local_zfns: Vec<ZfnId> = zfns.values().filter(|z| z.is_local).map(|z| z.id).collect();
    local_zfns.sort_by_key(|id| def_sort_key(tcx, id.0));

    let mut local_matches: Vec<MatchId> = matches
        .values()
        .filter(|m| m.is_local)
        .map(|m| m.id)
        .collect();
    local_matches.sort_by_key(|id| def_sort_key(tcx, id.0));

    let mut local_blocks: Vec<BlockId> = blocks.keys().copied().collect();
    local_blocks.sort_by_key(|id| def_sort_key(tcx, id.0));

    let mut local_struct_lits: Vec<StructLitId> = struct_lits.keys().copied().collect();
    local_struct_lits.sort_by_key(|id| def_sort_key(tcx, id.0));

    let mut local_holes: Vec<HoleId> = holes
        .values()
        .filter(|h| h.is_local)
        .map(|h| h.id)
        .collect();
    local_holes.sort_by_key(|id| {
        let h = &holes[id];
        (h.span.lo(), h.hole_struct.krate.as_u32(), h.hole_struct.index.as_u32())
    });

    for &mid in &local_matches {
        if let Some(zfn) = zfns.get_mut(&matches[&mid].root_fn) {
            zfn.matches.push(mid);
        }
    }
    for &bid in &local_blocks {
        if let Some(zfn) = zfns.get_mut(&blocks[&bid].owner_fn) {
            zfn.blocks.push(bid);
        }
    }
    for &sid in &local_struct_lits {
        if let Some(zfn) = zfns.get_mut(&struct_lits[&sid].owner_fn) {
            zfn.struct_lits.push(sid);
        }
    }
    for &hid in &local_holes {
        if let Some(zfn) = zfns.get_mut(&holes[&hid].owner_fn) {
            zfn.holes.push(hid);
        }
    }

    let found_scrutinees = discover_expr_scrutinees(
        tcx,
        &elim_assoc_to_domain,
        &matcher_struct_to_match,
        &zfns,
        &matches,
        &blocks,
        &struct_lits,
    );
    for (mid, scrut_ty) in found_scrutinees {
        if let Some(m) = matches.get_mut(&mid) {
            if let MatchScrut::Expr { scrut_ty: slot, .. } = &mut m.scrut {
                *slot = Some(scrut_ty);
            }
        }
    }

    let mut holes_by_name: BTreeMap<String, Vec<HoleId>> = BTreeMap::new();
    for &hid in &local_holes {
        holes_by_name
            .entry(holes[&hid].name.as_str().to_string())
            .or_default()
            .push(hid);
    }

    let mut att_ids: Vec<AttachmentId> = attachments.keys().copied().collect();
    att_ids.sort_by_key(|id| {
        let a = &attachments[id];
        (
            a.is_local,
            a.span.lo(),
            a.adapter_def.krate.as_u32(),
            a.adapter_def.index.as_u32(),
        )
    });
    let mut attachments_by_sig: HashMap<DeclZfnId, Vec<AttachmentId>> = HashMap::new();
    let mut attachments_by_zfn: HashMap<ZfnId, Vec<AttachmentId>> = HashMap::new();
    for aid in att_ids {
        let a = &attachments[&aid];
        attachments_by_sig.entry(a.sig_id).or_default().push(aid);
        if let ZfnTarget::Standalone(zid) = a.target {
            attachments_by_zfn.entry(zid).or_default().push(aid);
        }
    }

    let local_gate_impls = collect_local_gate_impls(tcx, &gate_to_domain);
    let std_defs = kernel::discover_std_defs(tcx, &zenums);

    Program {
        kernel,
        std_defs,
        abi_errors,
        exprs,
        exprs_by_mod,
        modules,
        zenums,
        zstructs,
        decl_zfns,
        zfns,
        matches,
        blocks,
        struct_lits,
        attachments,
        holes,
        local_zfns,
        local_matches,
        local_blocks,
        local_struct_lits,
        local_holes,
        holes_by_name,
        attachments_by_sig,
        attachments_by_zfn,
        as_type_to_domain,
        as_trait_to_domain,
        motive_to_domain,
        matcher_to_domain,
        has_elim_to_domain,
        elim_assoc_to_domain,
        gate_to_domain,
        iface_to_domain,
        can_call_to_owner,
        can_call_out_to_owner,
        compute_block_to_block,
        capture_to_block,
        matcher_struct_to_match,
        match_input_to_match,
        arm_check_to_match,
        return_check_to_zfn,
        return_check_to_sig,
        ctor_to_zenum,
        infer_type_impls,
        local_gate_impls,
    }
}

/// Collect all local `impl Gate` / `impl Sealed` items for closed-world checks.
fn collect_local_gate_impls<'tcx>(
    tcx: TyCtxt<'tcx>,
    gate_to_domain: &HashMap<DefId, DomainId>,
) -> Vec<GateImpl<'tcx>> {
    let mut out = Vec::new();
    for item_id in tcx.hir_crate_items(()).free_items() {
        let impl_local = item_id.owner_id.def_id;
        if !matches!(tcx.def_kind(impl_local), DefKind::Impl { .. })
            || !tcx.impl_is_of_trait(impl_local)
        {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if let Some(&dom_id) = gate_to_domain.get(&trait_ref.def_id) {
            out.push(GateImpl {
                impl_def_id: impl_local,
                dom_id,
                self_ty: trait_ref.self_ty(),
                span: tcx.def_span(impl_local),
            });
        }
    }
    out
}

/// Check if a local `_match_k` module matches an indexed `zenum` without
/// binding all required ATB indices (so we skip `__DttExprKind` decoding and
/// let Phase 2A emit the clean `[dtt]` missing-ATB diagnostic).
fn detect_missing_atb_match_dom(
    tcx: TyCtxt<'_>,
    match_mod: DefId,
    zenums: &HashMap<ZenumId, ZenumDef>,
    matcher_to_domain: &HashMap<DefId, DomainId>,
    motive_to_domain: &HashMap<DefId, DomainId>,
) -> Option<(DomainId, DefId)> {
    let local_mod = match_mod.as_local()?;
    let mut matcher_info = None;
    let mut motive_atbs = Vec::new();

    for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if let Some(&DomainId::Zenum(zid)) = matcher_to_domain.get(&trait_ref.def_id) {
            if let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() {
                matcher_info = Some((zid, self_adt.did()));
            }
        } else if motive_to_domain.contains_key(&trait_ref.def_id) {
            for (name, did, kind) in compat::assoc_items(tcx, impl_local.to_def_id()) {
                if matches!(kind, ty::AssocKind::Type { .. })
                    && tcx.generics_of(did).own_params.is_empty()
                {
                    motive_atbs.push(name);
                }
            }
        }
    }

    let (zid, matcher_did) = matcher_info?;
    let z = zenums.get(&zid)?;
    (!z.indices.is_empty() && z.indices.iter().any(|idx| !motive_atbs.contains(idx)))
        .then_some((DomainId::Zenum(zid), matcher_did))
}

/// Deterministic sort key for local DTT modules.
fn def_sort_key(tcx: TyCtxt<'_>, def_id: DefId) -> (rustc_span::BytePos, u32, u32) {
    (
        tcx.def_span(def_id).lo(),
        def_id.krate.as_u32(),
        def_id.index.as_u32(),
    )
}

/// Discover `MatchScrut::Expr` scrutinee types by scanning each local `zfn`
/// tree's impl `where`-clauses for `<Scrut as HasElim>::Elim<Matcher<...>>`.
fn discover_expr_scrutinees<'tcx>(
    tcx: TyCtxt<'tcx>,
    elim_assoc_to_domain: &HashMap<DefId, DomainId>,
    matcher_struct_to_match: &HashMap<DefId, MatchId>,
    zfns: &HashMap<ZfnId, ZfnDef>,
    matches: &HashMap<MatchId, MatchDef<'tcx>>,
    blocks: &HashMap<BlockId, BlockDef<'tcx>>,
    struct_lits: &HashMap<StructLitId, StructLitDef<'tcx>>,
) -> HashMap<MatchId, Ty<'tcx>> {
    let mut found = HashMap::new();
    for zfn in zfns.values() {
        if !zfn.is_local {
            continue;
        }
        let mut impls: Vec<LocalDefId> = Vec::new();
        match zfn.body {
            ZfnBody::Direct { eval_impl, .. } | ZfnBody::Match { eval_impl, .. } => {
                if let Some(im) = eval_impl {
                    impls.push(im);
                }
            }
        }
        for &mid in &zfn.matches {
            if let Some(m) = matches.get(&mid) {
                impls.extend(m.arms.iter().filter_map(|arm| arm.eval_impl));
            }
        }
        for &bid in &zfn.blocks {
            if let Some(b) = blocks.get(&bid) {
                impls.push(b.impl_def_id);
            }
        }
        for &sid in &zfn.struct_lits {
            if let Some(s) = struct_lits.get(&sid) {
                impls.push(s.impl_def_id);
            }
        }
        for impl_local in impls {
            for (clause, _) in compat::explicit_predicates_of(tcx, impl_local.to_def_id()) {
                let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                    continue;
                };
                if let Some((mid, scrut_ty)) = funcs::extract_elim_matcher(
                    elim_assoc_to_domain,
                    matcher_struct_to_match,
                    tp.self_ty(),
                ) {
                    found.entry(mid).or_insert(scrut_ty);
                }
            }
        }
    }
    found
}
