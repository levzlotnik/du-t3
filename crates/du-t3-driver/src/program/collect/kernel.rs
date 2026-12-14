//! Phase 1 bootstrap resolvers for fixed `du_t3_core` ([`KernelDefs`]) and
//! `du_t3::std` ([`StdDefs`]) `DefId`s.

use std::collections::HashMap;

use rustc_hir::def_id::{CrateNum, DefId};
use rustc_middle::ty::{self, TyCtxt};

use crate::compat;
use crate::program::ids::ZenumId;
use crate::program::types::{KernelDefs, StdDefs, ZenumDef};

/// Locate the kernel crate (`du_t3_core` strictly — zero fallback to `du_t3`)
/// and resolve all fixed judgement traits, the 10 global `Dtt::*` marker
/// traits, and all 17 `Dtt::ExprKind` tags.
pub(super) fn discover_kernel(tcx: TyCtxt<'_>) -> Option<KernelDefs> {
    let Some(kernel_crate) = compat::find_crate(tcx, "du_t3_core") else {
        if compat::find_crate(tcx, "du_t3").is_some() {
            tcx.dcx().err(
                "[dtt] crate links `du_t3` without its required kernel crate `du_t3_core`",
            );
        }
        return None;
    };
    let root = kernel_crate.as_def_id();

    let Some(defs) = resolve_kernel_defs(tcx, kernel_crate, root) else {
        tcx.dcx().err(
            "[dtt] linked `du_t3_core` kernel crate is missing required judgement traits, global `Dtt::*` markers, or `Dtt::ExprKind` constructors",
        );
        return None;
    };
    Some(defs)
}

/// Resolve all fixed kernel `DefId`s inside `du_t3_core`.
fn resolve_kernel_defs(tcx: TyCtxt<'_>, kernel_crate: CrateNum, root: DefId) -> Option<KernelDefs> {
    let single_assoc_type = |trait_did: DefId| -> Option<DefId> {
        compat::assoc_items(tcx, trait_did)
            .into_iter()
            .find(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(_, d, _)| d)
    };

    let expr_trait = compat::find_child(tcx, root, "Expr")?.0;
    let expr_kind_assoc = single_assoc_type(expr_trait)?;
    let eval_trait = compat::find_child(tcx, root, "Eval")?.0;
    let eval_out_assoc = single_assoc_type(eval_trait)?;
    let is_def_eq = compat::find_child(tcx, root, "IsDefEq")?.0;
    let type_trait = compat::find_child(tcx, root, "Type")?.0;
    let infer_type = compat::find_child(tcx, root, "InferType")?.0;
    let infer_type_assoc = single_assoc_type(infer_type)?;
    let type_check = compat::find_child(tcx, root, "TypeCheck")?.0;

    let dtt_mod = compat::find_child_mod(tcx, root, "Dtt")?;
    let dtt_as_trait = compat::find_child(tcx, dtt_mod, "AsTrait")?.0;
    let dtt_motive = compat::find_child(tcx, dtt_mod, "Motive")?.0;
    let dtt_matcher = compat::find_child(tcx, dtt_mod, "Matcher")?.0;
    let dtt_has_elim = compat::find_child(tcx, dtt_mod, "HasElim")?.0;
    let dtt_interface = compat::find_child(tcx, dtt_mod, "Interface")?.0;
    let dtt_can_call = compat::find_child(tcx, dtt_mod, "CanCall")?.0;
    let dtt_compute_block = compat::find_child(tcx, dtt_mod, "ComputeBlock")?.0;
    let dtt_match_input = compat::find_child(tcx, dtt_mod, "MatchInput")?.0;
    let dtt_arm_check = compat::find_child(tcx, dtt_mod, "ArmCheck")?.0;
    let dtt_return_check = compat::find_child(tcx, dtt_mod, "ReturnCheck")?.0;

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
        infer_type_assoc,
        type_check,
        dtt_as_trait,
        dtt_motive,
        dtt_matcher,
        dtt_has_elim,
        dtt_interface,
        dtt_can_call,
        dtt_compute_block,
        dtt_match_input,
        dtt_arm_check,
        dtt_return_check,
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

/// Locate the canonical `du_t3::std` `DefId`s (`TNat`, `TFin`, `TList`, `TVec`)
/// once during Phase 1 so `pretty.rs` folds literals strictly by `DefId`.
pub(super) fn discover_std_defs(
    tcx: TyCtxt<'_>,
    zenums: &HashMap<ZenumId, ZenumDef>,
) -> Option<StdDefs> {
    let du_t3_crate = compat::find_crate(tcx, "du_t3")?;
    let std_root = compat::find_child_mod(tcx, du_t3_crate.as_def_id(), "std")?;

    let find_std_zenum = |submod: &str, mod_name: &str| -> Option<&ZenumDef> {
        let mod_id = compat::find_child_mod(tcx, std_root, mod_name).or_else(|| {
            let sub = compat::find_child_mod(tcx, std_root, submod)?;
            compat::find_child_mod(tcx, sub, mod_name)
        })?;
        zenums.get(&ZenumId(mod_id))
    };
    let find_ctor = |z: &ZenumDef, ctor_name: &str| -> Option<DefId> {
        z.ctors
            .iter()
            .find(|c| c.name.as_str() == ctor_name)
            .map(|c| c.def_id)
    };

    let tnat = find_std_zenum("tnat", "TNat")?;
    let tfin = find_std_zenum("tfin", "TFin")?;
    let tlist = find_std_zenum("tlist", "TList")?;
    let tvec = find_std_zenum("tvec", "TVec")?;

    Some(StdDefs {
        tnat: tnat.id,
        tnat_zero: find_ctor(tnat, "Zero")?,
        tnat_succ: find_ctor(tnat, "Succ")?,
        tfin: tfin.id,
        tfin_fzero: find_ctor(tfin, "FZero")?,
        tfin_fsucc: find_ctor(tfin, "FSucc")?,
        tlist: tlist.id,
        tlist_nil: find_ctor(tlist, "Nil")?,
        tlist_cons: find_ctor(tlist, "Cons")?,
        tvec: tvec.id,
        tvec_vnil: find_ctor(tvec, "VNil")?,
        tvec_vcons: find_ctor(tvec, "VCons")?,
    })
}
