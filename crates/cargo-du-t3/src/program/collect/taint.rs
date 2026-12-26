//! Transitive hole-dependency analysis for Phase 2B solver skipping.

use std::collections::{HashMap, HashSet};

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{Ty, TyCtxt, TyKind};

use crate::program::ids::{BlockId, HoleId, MatchId, StructLitId, ZfnId};
use crate::program::types::{BlockDef, ExprEntry, MatchDef, StructLitDef, ZfnDef};
use crate::program::HoleInfo;

/// Collect every `DefId` reachable from `ty` through `Adt` nodes and args.
fn collect_type_defs(ty: Ty<'_>, out: &mut HashSet<DefId>) {
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            out.insert(adt.did());
            for arg in args.types() {
                collect_type_defs(arg, out);
            }
        }
        TyKind::Alias(_, alias) => {
            for arg in alias.args.types() {
                collect_type_defs(arg, out);
            }
        }
        TyKind::Tuple(tys) => {
            for t in tys.iter() {
                collect_type_defs(t, out);
            }
        }
        TyKind::Array(t, _) | TyKind::Slice(t) | TyKind::Ref(_, t, _) => {
            collect_type_defs(*t, out);
        }
        _ => {}
    }
}

/// Find the owning local `zfn` of `expr_did` by walking parent modules.
fn owning_zfn(
    tcx: TyCtxt<'_>,
    module_owner: &HashMap<DefId, ZfnId>,
    mut cur: DefId,
) -> Option<ZfnId> {
    loop {
        if let Some(&zid) = module_owner.get(&cur) {
            return Some(zid);
        }
        cur = tcx.opt_parent(cur)?;
    }
}

/// Compute the set of expression carrier `DefId`s that syntactically contain a
/// named typed hole or transitively depend on a `zfn` whose body contains one.
pub(super) fn compute_hole_dependent_defs<'tcx>(
    tcx: TyCtxt<'tcx>,
    exprs: &HashMap<DefId, ExprEntry<'tcx>>,
    zfns: &HashMap<ZfnId, ZfnDef>,
    matches: &HashMap<MatchId, MatchDef<'tcx>>,
    blocks: &HashMap<BlockId, BlockDef<'tcx>>,
    struct_lits: &HashMap<StructLitId, StructLitDef<'tcx>>,
    holes: &HashMap<HoleId, HoleInfo<'tcx>>,
) -> HashSet<DefId> {
    let mut module_owner: HashMap<DefId, ZfnId> = HashMap::new();
    let mut direct_owner: HashMap<DefId, ZfnId> = HashMap::new();
    let mut zfn_carriers: HashMap<ZfnId, Vec<DefId>> = HashMap::new();
    for zfn in zfns.values() {
        module_owner.insert(zfn.id.0, zfn.id);
        zfn_carriers.entry(zfn.id).or_default().push(zfn.as_term);
        if let Some(app) = zfn.app_struct {
            direct_owner.insert(app, zfn.id);
            zfn_carriers.entry(zfn.id).or_default().push(app);
        }
    }
    for m in matches.values() {
        module_owner.insert(m.id.0, m.root_fn);
        direct_owner.insert(m.matcher_struct, m.root_fn);
        for arm in &m.arms {
            if let Some(arm_struct) = arm.arm_struct {
                direct_owner.insert(arm_struct, m.root_fn);
            }
        }
    }
    for blk in blocks.values() {
        module_owner.insert(blk.id.0, blk.owner_fn);
    }
    for sl in struct_lits.values() {
        module_owner.insert(sl.id.0, sl.owner_fn);
    }

    let mut owner_by_expr: HashMap<DefId, ZfnId> = HashMap::new();
    let mut refs_by_expr: HashMap<DefId, HashSet<DefId>> = HashMap::new();
    for (&expr_did, entry) in exprs {
        let owner = direct_owner
            .get(&expr_did)
            .copied()
            .or_else(|| {
                tcx.opt_parent(expr_did)
                    .and_then(|parent| owning_zfn(tcx, &module_owner, parent))
            });
        let Some(owner) = owner else {
            continue;
        };
        owner_by_expr.insert(expr_did, owner);
        let mut refs = HashSet::new();
        collect_type_defs(entry.kind.ty(), &mut refs);
        refs_by_expr.insert(expr_did, refs);
    }

    let mut tainted_zfns: HashSet<ZfnId> =
        holes.values().map(|hole| hole.owner_fn).collect();
    let mut tainted_defs: HashSet<DefId> =
        holes.values().map(|hole| hole.hole_struct).collect();
    for &zid in &tainted_zfns {
        if let Some(carriers) = zfn_carriers.get(&zid) {
            tainted_defs.extend(carriers.iter().copied());
        }
    }

    loop {
        let mut changed = false;
        for (&expr_did, refs) in &refs_by_expr {
            if !tainted_defs.contains(&expr_did)
                && refs.iter().any(|did| tainted_defs.contains(did))
                && tainted_defs.insert(expr_did)
            {
                changed = true;
            }
        }
        for (&expr_did, &owner) in &owner_by_expr {
            if tainted_zfns.contains(&owner) || !tainted_defs.contains(&expr_did) {
                continue;
            }
            if tainted_zfns.insert(owner) {
                changed = true;
            }
            if let Some(carriers) = zfn_carriers.get(&owner) {
                for &carrier in carriers {
                    if tainted_defs.insert(carrier) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    tainted_defs
}
