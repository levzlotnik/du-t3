//! Phase 1 unified collection: ONE pass over `tcx.all_impls(du_t3_core::Expr)`
//! decodes every `Expr` into its deep-embedded [`ExprKind`] tree and populates
//! every typed entity table and relational index of [`super::Program`].

mod domains;
mod funcs;

use std::collections::{BTreeMap, HashMap, HashSet};

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};

use crate::compat;

use super::Program;
use crate::holes::{HoleGoal, HoleInfo, HoleSuggestions};

use super::expr_kind::{ExprKind, RawExprMap, decode_raw_expr};
use super::ids::{
    AttachmentId, BlockId, DeclZfnId, DomainId, HoleId, MatchId, MatchOwner, MatchScrut, ModuleId,
    StructLitId, ZenumId, ZfnBody, ZfnId, ZfnTarget, ZstructId,
};
use super::types::{
    AttachmentDef, BlockDef, DeclZfnDef, ExprEntry, GateImpl, InferImpl, KernelDefs, MatchDef,
    StructLitDef, ZenumDef, ZfnDef, ZstructDef,
};

/// Eagerly collect the entire DTT program in one unified pass over
/// `tcx.all_impls(du_t3_core::Expr)`.
pub(in crate::program) fn collect_program<'tcx>(tcx: TyCtxt<'tcx>) -> Option<Program<'tcx>> {
    let kernel = discover_kernel(tcx)?;

    let mut infer_type_impls = Vec::new();
    let mut ctor_infer_map: HashMap<DefId, DefId> = HashMap::new();
    for impl_id in tcx.all_impls(kernel.infer_type) {
        let trait_ref = compat::impl_trait_ref(tcx, impl_id);
        let target_ty = compat::impl_assoc_type(tcx, impl_id, "Type").map(|(_, ty, _)| ty);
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
    let mut deferred_match_exprs: Vec<(DefId, DefId, Ty<'tcx>)> = Vec::new();
    for impl_id in tcx.all_impls(kernel.expr_trait) {
        let trait_ref = compat::impl_trait_ref(tcx, impl_id);
        let self_ty = trait_ref.self_ty();
        let TyKind::Adt(self_adt, _) = self_ty.kind() else {
            continue;
        };
        let self_did = self_adt.did();
        let parent_mod = tcx.parent(self_did);
        if self_did.is_local() && compat::find_child(tcx, parent_mod, "ArmCheck").is_some() {
            deferred_match_exprs.push((self_did, impl_id, self_ty));
            continue;
        }
        let Some((_, kind_ty, _)) = compat::impl_assoc_type(tcx, impl_id, "__DttExprKind") else {
            continue;
        };
        raw_exprs
            .entry(self_did)
            .or_insert((impl_id, self_ty, kind_ty));
    }

    let mut exprs: HashMap<DefId, ExprEntry<'tcx>> = HashMap::with_capacity(raw_exprs.len());
    let mut exprs_by_mod: HashMap<DefId, Vec<DefId>> = HashMap::new();
    for (&def_id, &(impl_def_id, self_ty, kind_ty)) in &raw_exprs {
        let Some(kind) = decode_raw_expr(tcx, &kernel, &raw_exprs, impl_def_id, self_ty, kind_ty)
        else {
            continue;
        };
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

    let mut modules: HashMap<DefId, ModuleId> = HashMap::new();
    let mut zenums: HashMap<ZenumId, ZenumDef> = HashMap::new();
    let mut zstructs: HashMap<ZstructId, ZstructDef> = HashMap::new();
    let mut decl_zfns: HashMap<DeclZfnId, DeclZfnDef> = HashMap::new();
    let mut zfns: HashMap<ZfnId, ZfnDef> = HashMap::new();
    let mut matches: HashMap<MatchId, MatchDef<'tcx>> = HashMap::new();
    let mut blocks: HashMap<BlockId, BlockDef<'tcx>> = HashMap::new();
    let mut struct_lits: HashMap<StructLitId, StructLitDef<'tcx>> = HashMap::new();
    let mut attachments: HashMap<AttachmentId, AttachmentDef<'tcx>> = HashMap::new();
    let mut holes: HashMap<HoleId, HoleInfo<'tcx>> = HashMap::new();

    let mut as_type_to_domain: HashMap<DefId, DomainId> = HashMap::new();
    let mut as_trait_to_domain: HashMap<DefId, DomainId> = HashMap::new();
    let mut gate_to_domain: HashMap<DefId, DomainId> = HashMap::new();
    let mut iface_to_domain: HashMap<DefId, DomainId> = HashMap::new();
    let mut matcher_trait_to_domain: HashMap<DefId, DomainId> = HashMap::new();
    let mut motive_trait_to_domain: HashMap<DefId, DomainId> = HashMap::new();
    let mut ctor_to_zenum: HashMap<DefId, (ZenumId, usize)> = HashMap::new();

    for entry in exprs.values() {
        match &entry.kind {
            ExprKind::Zenum(e) => {
                if zenums.contains_key(&e.mod_id) {
                    continue;
                }
                if let Some(z) = domains::collect_zenum(tcx, e.mod_id, e.def_id, &ctor_infer_map) {
                    let dom_id = DomainId::Zenum(z.id);
                    modules.insert(z.id.0, ModuleId::Zenum(z.id));
                    as_type_to_domain.insert(z.as_type, dom_id);
                    as_trait_to_domain.insert(z.as_trait, dom_id);
                    if let Some(g) = z.gate {
                        gate_to_domain.insert(g, dom_id);
                    }
                    if let Some(s) = z.sealed {
                        gate_to_domain.insert(s, dom_id);
                    }
                    if let Some(mt) = z.matcher_trait {
                        matcher_trait_to_domain.insert(mt, dom_id);
                    }
                    if let Some(mv) = z.motive_trait {
                        motive_trait_to_domain.insert(mv, dom_id);
                    }
                    for (idx, c) in z.ctors.iter().enumerate() {
                        ctor_to_zenum.insert(c.def_id, (z.id, idx));
                    }
                    zenums.insert(z.id, z);
                }
            }
            ExprKind::Zstruct(e) => {
                if zstructs.contains_key(&e.mod_id) {
                    continue;
                }
                if let Some(s) = domains::collect_zstruct(tcx, e.mod_id, e.def_id, &ctor_infer_map)
                {
                    let dom_id = DomainId::Zstruct(s.id);
                    modules.insert(s.id.0, ModuleId::Zstruct(s.id));
                    as_type_to_domain.insert(s.as_type, dom_id);
                    as_trait_to_domain.insert(s.as_trait, dom_id);
                    if let Some(g) = s.gate {
                        gate_to_domain.insert(g, dom_id);
                    }
                    if let Some(se) = s.sealed {
                        gate_to_domain.insert(se, dom_id);
                    }
                    if let Some(mt) = s.matcher_trait {
                        matcher_trait_to_domain.insert(mt, dom_id);
                    }
                    if let Some(mv) = s.motive_trait {
                        motive_trait_to_domain.insert(mv, dom_id);
                    }
                    iface_to_domain.insert(s.iface, dom_id);
                    zstructs.insert(s.id, s);
                }
            }
            ExprKind::Pi(e) => {
                if decl_zfns.contains_key(&e.mod_id) {
                    continue;
                }
                if let Some(d) = domains::collect_decl_zfn(tcx, e.mod_id, e.def_id) {
                    let dom_id = DomainId::DeclZfn(d.id);
                    modules.insert(d.id.0, ModuleId::DeclZfn(d.id));
                    as_type_to_domain.insert(d.as_type, dom_id);
                    as_trait_to_domain.insert(d.as_trait, dom_id);
                    if let Some(g) = d.gate {
                        gate_to_domain.insert(g, dom_id);
                    }
                    if let Some(se) = d.sealed {
                        gate_to_domain.insert(se, dom_id);
                    }
                    if let Some(mt) = d.matcher_trait {
                        matcher_trait_to_domain.insert(mt, dom_id);
                    }
                    if let Some(mv) = d.motive_trait {
                        motive_trait_to_domain.insert(mv, dom_id);
                    }
                    iface_to_domain.insert(d.iface, dom_id);
                    decl_zfns.insert(d.id, d);
                }
            }
            ExprKind::Zfn(e) => {
                if let ZfnTarget::Standalone(zfn_id) = e.target {
                    if zfns.contains_key(&zfn_id) {
                        continue;
                    }
                    let zfn = funcs::collect_zfn(tcx, &kernel, zfn_id, e.def_id);
                    modules.insert(zfn_id.0, ModuleId::Zfn(zfn_id));
                    zfns.insert(zfn_id, zfn);
                }
            }
            _ => {}
        }
    }

    let mut iface_impls_by_pair: HashMap<(DeclZfnId, DefId), DefId> = HashMap::new();
    for sig in decl_zfns.values() {
        for impl_id in tcx.all_impls(sig.iface) {
            let tr = compat::impl_trait_ref(tcx, impl_id);
            if let TyKind::Adt(target_adt, _) = tr.self_ty().kind() {
                iface_impls_by_pair
                    .entry((sig.id, target_adt.did()))
                    .or_insert(impl_id);
            }
        }
    }

    let mut matcher_candidates: Vec<(MatchId, DefId, DomainId)> = Vec::new();
    let mut matcher_structs: HashSet<DefId> = HashSet::new();
    let mut struct_lit_candidates: Vec<(StructLitId, ZstructId)> = Vec::new();

    let mut match_mod_ill_formed: HashMap<DefId, Option<(DomainId, DefId)>> = HashMap::new();
    for &(self_did, _, _) in &deferred_match_exprs {
        let match_mod = tcx.parent(self_did);
        if match_mod_ill_formed.contains_key(&match_mod) {
            continue;
        }
        let dom_if_missing_atb = detect_missing_atb_match_dom(
            tcx,
            match_mod,
            &zenums,
            &matcher_trait_to_domain,
            &motive_trait_to_domain,
        );
        match_mod_ill_formed.insert(match_mod, dom_if_missing_atb);
    }

    let mut deferred_well_formed: Vec<(DefId, DefId, Ty<'tcx>, Ty<'tcx>)> = Vec::new();
    for (self_did, impl_id, self_ty) in deferred_match_exprs {
        let match_mod = tcx.parent(self_did);
        if let Some(Some((dom_id, matcher_did))) = match_mod_ill_formed.get(&match_mod) {
            if self_did == *matcher_did {
                let mid = MatchId(match_mod);
                modules.insert(match_mod, ModuleId::Match(mid));
                matcher_structs.insert(self_did);
                matcher_candidates.push((mid, self_did, *dom_id));
            }
            continue;
        }
        let Some((_, kind_ty, _)) = compat::impl_assoc_type(tcx, impl_id, "__DttExprKind") else {
            continue;
        };
        raw_exprs
            .entry(self_did)
            .or_insert((impl_id, self_ty, kind_ty));
        deferred_well_formed.push((self_did, impl_id, self_ty, kind_ty));
    }

    for (def_id, impl_def_id, self_ty, kind_ty) in deferred_well_formed {
        let Some(kind) = decode_raw_expr(tcx, &kernel, &raw_exprs, impl_def_id, self_ty, kind_ty)
        else {
            continue;
        };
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

    for entry in exprs.values() {
        match &entry.kind {
            ExprKind::Block(b) if b.def_id.is_local() => {
                let Some(owner_fn) = b.owner.target.as_zfn() else {
                    continue;
                };
                let block_mod = tcx.parent(b.def_id);
                let bid = BlockId(block_mod);
                if blocks.contains_key(&bid) {
                    continue;
                }
                if let Some(blk) = funcs::collect_block(tcx, bid, owner_fn) {
                    modules.insert(block_mod, ModuleId::Block(bid));
                    blocks.insert(bid, blk);
                }
            }
            ExprKind::StructCarrier(sc) if sc.def_id.is_local() => {
                let sl_mod = tcx.parent(sc.def_id);
                let sid = StructLitId(sl_mod);
                modules.insert(sl_mod, ModuleId::StructLit(sid));
                struct_lit_candidates.push((sid, sc.of.mod_id));
            }
            ExprKind::Matcher(m)
                if m.def_id.is_local()
                    && enclosing_zfn(tcx, tcx.parent(m.def_id), &zfns).is_some() =>
            {
                let match_mod = tcx.parent(m.def_id);
                let mid = MatchId(match_mod);
                modules.insert(match_mod, ModuleId::Match(mid));
                matcher_structs.insert(m.def_id);
                matcher_candidates.push((mid, m.def_id, m.dom().domain_id()));
            }
            ExprKind::Hole(h) => {
                let Some(owner_fn) = h.owner.target.as_zfn() else {
                    continue;
                };
                let hole_mod = tcx.parent(h.def_id);
                let hid = HoleId(hole_mod);
                if holes.contains_key(&hid) {
                    continue;
                }
                modules.insert(hole_mod, ModuleId::Hole(hid));
                holes.insert(
                    hid,
                    HoleInfo {
                        id: hid,
                        hole_struct: h.def_id,
                        expr_impl: entry.impl_def_id,
                        name: h.name,
                        owner_fn,
                        enclosing: (*h.enclosing).clone(),
                        span: tcx.def_span(h.def_id),
                        is_local: h.def_id.is_local(),
                        site: None,
                        context: Vec::new(),
                        goal: HoleGoal::default(),
                        suggestions: HoleSuggestions::default(),
                    },
                );
            }
            ExprKind::PiAdapter(pa) => {
                let pi_mod = tcx.parent(pa.def_id);
                let aid = AttachmentId(pi_mod);
                if attachments.contains_key(&aid) {
                    continue;
                }
                let iface_impl = iface_impls_by_pair
                    .get(&(pa.sig.mod_id, pa.fn_term.def_id))
                    .copied();
                modules.insert(pi_mod, ModuleId::Attachment(aid));
                attachments.insert(
                    aid,
                    AttachmentDef {
                        id: aid,
                        sig_id: pa.sig.mod_id,
                        target: pa.fn_term.target,
                        adapter_def: pa.def_id,
                        iface_impl,
                        is_local: entry.impl_def_id.is_local(),
                        span: tcx.def_span(entry.impl_def_id),
                        sig_ty: pa.sig.ty,
                        fn_term_ty: pa.fn_term.ty,
                    },
                );
            }
            _ => {}
        }
    }

    for (sid, target_dom) in struct_lit_candidates {
        if struct_lits.contains_key(&sid) {
            continue;
        }
        let Some(owner_fn) = enclosing_zfn(tcx, sid.0, &zfns) else {
            continue;
        };
        if let Some(sl) = funcs::collect_struct_lit(tcx, &kernel, sid, owner_fn, target_dom) {
            struct_lits.insert(sid, sl);
        }
    }

    for (mid, matcher_struct, scrut_dom) in matcher_candidates {
        if matches.contains_key(&mid) {
            continue;
        }
        let Some(root_fn) = enclosing_zfn(tcx, mid.0, &zfns) else {
            continue;
        };
        let owner = match_owner_of(tcx, mid.0, &modules, root_fn);
        let (dom_matcher_trait, dom_motive_trait) = match scrut_dom {
            DomainId::Zenum(id) => zenums
                .get(&id)
                .map(|z| (z.matcher_trait, z.motive_trait))
                .unwrap_or((None, None)),
            DomainId::Zstruct(id) => zstructs
                .get(&id)
                .map(|s| (s.matcher_trait, s.motive_trait))
                .unwrap_or((None, None)),
            DomainId::DeclZfn(id) => decl_zfns
                .get(&id)
                .map(|d| (d.matcher_trait, d.motive_trait))
                .unwrap_or((None, None)),
        };
        if let Some(m) = funcs::collect_match(
            tcx,
            &kernel,
            mid,
            matcher_struct,
            root_fn,
            owner,
            scrut_dom,
            dom_matcher_trait,
            dom_motive_trait,
        ) {
            matches.insert(mid, m);
        }
    }

    let mut top_match_pairs: Vec<(ZfnId, MatchId)> = Vec::new();
    for zfn in zfns.values() {
        if let Some(mid) =
            funcs::detect_top_match(tcx, &kernel, &exprs, &matcher_structs, zfn, &matches)
        {
            top_match_pairs.push((zfn.id, mid));
        }
    }
    for (zfn_id, mid) in top_match_pairs {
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

    let mut local_zfns: Vec<ZfnId> = zfns
        .values()
        .filter(|z| z.is_local)
        .map(|z| z.id)
        .collect();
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
        let root = matches[&mid].root_fn;
        if let Some(zfn) = zfns.get_mut(&root) {
            zfn.matches.push(mid);
        }
    }
    for &bid in &local_blocks {
        let root = blocks[&bid].owner_fn;
        if let Some(zfn) = zfns.get_mut(&root) {
            zfn.blocks.push(bid);
        }
    }
    for &sid in &local_struct_lits {
        let root = struct_lits[&sid].owner_fn;
        if let Some(zfn) = zfns.get_mut(&root) {
            zfn.struct_lits.push(sid);
        }
    }
    for &hid in &local_holes {
        let root = holes[&hid].owner_fn;
        if let Some(zfn) = zfns.get_mut(&root) {
            zfn.holes.push(hid);
        }
    }

    populate_expr_scrutinees(
        tcx,
        &exprs,
        &matcher_structs,
        &zfns,
        &mut matches,
        &blocks,
        &struct_lits,
    );

    let mut holes_by_name: BTreeMap<String, Vec<HoleId>> = BTreeMap::new();
    for &hid in &local_holes {
        let name = holes[&hid].name.as_str().to_string();
        holes_by_name.entry(name).or_default().push(hid);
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

    let mut local_gate_impls = Vec::new();
    for item_id in tcx.hir_crate_items(()).free_items() {
        let impl_local = item_id.owner_id.def_id;
        if !matches!(tcx.def_kind(impl_local), DefKind::Impl { .. }) {
            continue;
        }
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if let Some(&dom_id) = gate_to_domain.get(&trait_ref.def_id) {
            local_gate_impls.push(GateImpl {
                impl_def_id: impl_local,
                dom_id,
                self_ty: trait_ref.self_ty(),
                span: tcx.def_span(impl_local),
            });
        }
    }

    let mut prog = Program {
        kernel,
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
        gate_to_domain,
        iface_to_domain,
        ctor_to_zenum,
        infer_type_impls,
        local_gate_impls,
    };
    crate::holes::analyze_program_holes(tcx, &mut prog);
    Some(prog)
}

/// Check if a local `_match_k` module is matching an indexed `zenum` without
/// binding all required ATB indices (in which case its `Motive`/`Matcher`
/// `__DttExprKind` omits index args on `Dom::AsType` and calling `type_of` on
/// `__DttExprKind` would trigger an incidental `E0107` before Phase 2A runs).
/// Returns `Some((DomainId, matcher_struct_def_id))` when an ATB index is
/// missing, `None` otherwise.
fn detect_missing_atb_match_dom(
    tcx: TyCtxt<'_>,
    match_mod: DefId,
    zenums: &HashMap<ZenumId, ZenumDef>,
    matcher_trait_to_domain: &HashMap<DefId, DomainId>,
    motive_trait_to_domain: &HashMap<DefId, DomainId>,
) -> Option<(DomainId, DefId)> {
    let local_mod = match_mod.as_local()?;
    let mut matcher_info: Option<(ZenumId, DefId)> = None;
    let mut motive_atbs: Vec<rustc_span::Symbol> = Vec::new();

    for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if let Some(&DomainId::Zenum(zid)) = matcher_trait_to_domain.get(&trait_ref.def_id) {
            if let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() {
                matcher_info = Some((zid, self_adt.did()));
            }
        } else if motive_trait_to_domain.contains_key(&trait_ref.def_id) {
            for (name, _, kind) in compat::assoc_items(tcx, impl_local.to_def_id()) {
                if matches!(kind, ty::AssocKind::Type { .. }) && name.as_str() != "At" {
                    motive_atbs.push(name);
                }
            }
        }
    }

    let (zid, matcher_did) = matcher_info?;
    let z = zenums.get(&zid)?;
    if z.indices.is_empty() {
        return None;
    }
    if z.indices.iter().any(|idx| !motive_atbs.contains(idx)) {
        Some((DomainId::Zenum(zid), matcher_did))
    } else {
        None
    }
}

/// Deterministic sort key for local DTT modules.
fn def_sort_key(tcx: TyCtxt<'_>, def_id: DefId) -> (rustc_span::BytePos, u32, u32) {
    (
        tcx.def_span(def_id).lo(),
        def_id.krate.as_u32(),
        def_id.index.as_u32(),
    )
}

/// Walk `tcx.parent` upward from a nested helper module to its enclosing
/// standalone [`ZfnId`].
fn enclosing_zfn(
    tcx: TyCtxt<'_>,
    mut cur: DefId,
    zfns: &HashMap<ZfnId, ZfnDef>,
) -> Option<ZfnId> {
    loop {
        let parent = tcx.opt_parent(cur)?;
        let candidate = ZfnId(parent);
        if zfns.contains_key(&candidate) {
            return Some(candidate);
        }
        cur = parent;
    }
}

/// Resolve the immediate [`MatchOwner`] of a `_match_k` module.
fn match_owner_of(
    tcx: TyCtxt<'_>,
    match_mod: DefId,
    modules: &HashMap<DefId, ModuleId>,
    root_fn: ZfnId,
) -> MatchOwner {
    let parent = tcx.parent(match_mod);
    match modules.get(&parent).copied() {
        Some(ModuleId::Zfn(id)) => MatchOwner::Zfn(id),
        Some(ModuleId::Match(id)) => MatchOwner::Match(id),
        Some(ModuleId::Block(id)) => MatchOwner::Block(id),
        Some(ModuleId::StructLit(id)) => MatchOwner::StructLit(id),
        _ => MatchOwner::Zfn(root_fn),
    }
}

/// Populate `MatchScrut::Expr { scrut_ty }` for expression-scrutinee matches by
/// scanning the enclosing `zfn` tree's impl `where`-clauses for
/// `<Scrut as HasElim>::Elim<_match_k::Matcher<...>>`.
fn populate_expr_scrutinees<'tcx>(
    tcx: TyCtxt<'tcx>,
    exprs: &HashMap<DefId, ExprEntry<'tcx>>,
    matcher_structs: &HashSet<DefId>,
    zfns: &HashMap<ZfnId, ZfnDef>,
    matches: &mut HashMap<MatchId, MatchDef<'tcx>>,
    blocks: &HashMap<BlockId, BlockDef<'tcx>>,
    struct_lits: &HashMap<StructLitId, StructLitDef<'tcx>>,
) {
    let mut found: HashMap<MatchId, Ty<'tcx>> = HashMap::new();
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
                for arm in &m.arms {
                    if let Some(im) = arm.eval_impl {
                        impls.push(im);
                    }
                }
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
                if let Some((match_mod, scrut_ty)) =
                    funcs::extract_elim_matcher(tcx, exprs, matcher_structs, tp.self_ty())
                {
                    found.entry(MatchId(match_mod)).or_insert(scrut_ty);
                }
            }
        }
    }
    for (mid, scrut_ty) in found {
        if let Some(m) = matches.get_mut(&mid) {
            if let MatchScrut::Expr {
                scrut_ty: slot_ty, ..
            } = &mut m.scrut
            {
                *slot_ty = Some(scrut_ty);
            }
        }
    }
}

/// Locate the kernel crate (`du_t3_core`, or `du_t3` fallback) and all fixed
/// judgement and `Dtt::ExprKind` `DefId`s.
fn discover_kernel(tcx: TyCtxt<'_>) -> Option<KernelDefs> {
    let kernel_crate =
        compat::find_crate(tcx, "du_t3_core").or_else(|| compat::find_crate(tcx, "du_t3"))?;
    let root = kernel_crate.as_def_id();

    let expr_trait = compat::find_child(tcx, root, "Expr")?.0;
    let expr_kind_assoc = compat::assoc_items(tcx, expr_trait)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "__DttExprKind")?
        .1;
    let eval_trait = compat::find_child(tcx, root, "Eval")?.0;
    let eval_out_assoc = compat::assoc_items(tcx, eval_trait)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "__DttEvalOut")?
        .1;
    let is_def_eq = compat::find_child(tcx, root, "IsDefEq")?.0;
    let type_trait = compat::find_child(tcx, root, "Type")?.0;
    let infer_type = compat::find_child(tcx, root, "InferType")?.0;
    let type_check = compat::find_child(tcx, root, "TypeCheck")?.0;

    let dtt_mod = compat::find_child_mod(tcx, root, "Dtt")?;
    let expr_kind_mod = compat::find_child_mod(tcx, dtt_mod, "ExprKind")?;
    let ek_intro = compat::find_child_mod(tcx, expr_kind_mod, "intro")?;

    Some(KernelDefs {
        kernel_crate,
        expr_trait,
        expr_kind_assoc,
        eval_trait,
        eval_out_assoc,
        is_def_eq,
        type_trait,
        infer_type,
        type_check,
        expr_kind_mod,
        expr_kind_zenum: compat::find_child(tcx, ek_intro, "Zenum")?.0,
        expr_kind_zenum_ctor: compat::find_child(tcx, ek_intro, "ZenumCtor")?.0,
        expr_kind_zstruct: compat::find_child(tcx, ek_intro, "Zstruct")?.0,
        expr_kind_zstruct_data: compat::find_child(tcx, ek_intro, "ZstructData")?.0,
        expr_kind_pi: compat::find_child(tcx, ek_intro, "Pi")?.0,
        expr_kind_pi_lambda: compat::find_child(tcx, ek_intro, "PiLambda")?.0,
        expr_kind_zfn: compat::find_child(tcx, ek_intro, "Zfn")?.0,
        expr_kind_zfn_app: compat::find_child(tcx, ek_intro, "ZfnApp")?.0,
        expr_kind_pi_app: compat::find_child(tcx, ek_intro, "PiApp")?.0,
        expr_kind_pi_adapter: compat::find_child(tcx, ek_intro, "PiAdapter")?.0,
        expr_kind_motive: compat::find_child(tcx, ek_intro, "Motive")?.0,
        expr_kind_matcher: compat::find_child(tcx, ek_intro, "Matcher")?.0,
        expr_kind_match_arm: compat::find_child(tcx, ek_intro, "MatchArm")?.0,
        expr_kind_struct_carrier: compat::find_child(tcx, ek_intro, "StructCarrier")?.0,
        expr_kind_block: compat::find_child(tcx, ek_intro, "Block")?.0,
        expr_kind_internal_type: compat::find_child(tcx, ek_intro, "InternalType")?.0,
        expr_kind_hole: compat::find_child(tcx, ek_intro, "Hole")?.0,
    })
}
