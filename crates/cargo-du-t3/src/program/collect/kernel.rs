//! Phase 1 bootstrap resolvers for fixed `du_t3_core` ([`KernelDefs`]) and
//! `du_t3::std` ([`StdDefs`]) `DefId`s.

use std::collections::HashMap;

use rustc_hir::def_id::{CrateNum, DefId};
use rustc_middle::ty::{self, TyCtxt};

use crate::compat;
use crate::program::ids::ZenumId;
use crate::program::types::{KernelDefs, StdDefs, ZenumDef};

/// Locate the kernel crate (`du_t3_core` strictly — zero fallback to `du_t3`)
/// and resolve all fixed judgement traits, `Dtt::Evaluator`, the 27 global
/// `Dtt::*` marker traits, `Dtt::BelowPairProj`, and all 30 `Dtt::ExprKind`
/// tags.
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
    let has_eval_trait = compat::find_child(tcx, root, "HasEval")?.0;
    let nf_assoc = single_assoc_type(has_eval_trait)?;
    let normal_form_trait = compat::find_child(tcx, root, "Normalizes")?.0;
    let is_def_eq = compat::find_child(tcx, root, "IsDefEq")?.0;
    let type_trait = compat::find_child(tcx, root, "Type")?.0;
    let infer_type = compat::find_child(tcx, root, "InferType")?.0;
    let infer_type_assoc = single_assoc_type(infer_type)?;
    let of_type = compat::find_child(tcx, root, "OfType")?.0;

    let dtt_mod = compat::find_child_mod(tcx, root, "Dtt")?;
    let dtt_evaluator = compat::find_child(tcx, dtt_mod, "Evaluator")?.0;
    let dtt_can_compute = compat::find_child(tcx, dtt_mod, "CanCompute")?.0;
    let dtt_intro = compat::find_child(tcx, dtt_mod, "Intro")?.0;
    let dtt_elim = compat::find_child(tcx, dtt_mod, "Elim")?.0;
    let dtt_small_elim = compat::find_child(tcx, dtt_mod, "SmallEliminator")?.0;
    let dtt_large_elim = compat::find_child(tcx, dtt_mod, "LargeEliminator")?.0;
    let dtt_canonical = compat::find_child(tcx, dtt_mod, "Value")?.0;
    let dtt_term = compat::find_child(tcx, dtt_mod, "Term")?.0;
    let dtt_value = expr_trait;
    let dtt_motive = compat::find_child(tcx, dtt_mod, "Motive")?.0;
    let dtt_small_motive = compat::find_child(tcx, dtt_mod, "SmallMotive")?.0;
    let dtt_large_motive = compat::find_child(tcx, dtt_mod, "LargeMotive")?.0;
    let dtt_matcher = compat::find_child(tcx, dtt_mod, "Matcher")?.0;
    let dtt_small_matcher = compat::find_child(tcx, dtt_mod, "SmallMatcher")?.0;
    let dtt_large_matcher = compat::find_child(tcx, dtt_mod, "LargeMatcher")?.0;
    let dtt_larger_type = compat::find_child(tcx, dtt_mod, "LargerType")?.0;
    let dtt_large_infer = compat::find_child(tcx, dtt_mod, "LargeInfer")?.0;
    let dtt_interface = compat::find_child(tcx, dtt_mod, "Interface")?.0;
    let dtt_pi_interface = compat::find_child(tcx, dtt_mod, "PiInterface")?.0;
    let dtt_pi_arg = compat::find_child(tcx, dtt_mod, "PiArg")?.0;
    let dtt_pi_apply_where = compat::find_child(tcx, dtt_mod, "PiApplyWhere")?.0;
    let dtt_compute_block = compat::find_child(tcx, dtt_mod, "ComputeBlock")?.0;
    let dtt_compute_block_layer = compat::find_child(tcx, dtt_mod, "ComputeBlockLayer")?.0;
    let dtt_match_input = compat::find_child(tcx, dtt_mod, "MatchInput")?.0;
    let dtt_arm_check = compat::find_child(tcx, dtt_mod, "ArmCheck")?.0;
    let dtt_return_check = compat::find_child(tcx, dtt_mod, "ReturnCheck")?.0;
    let dtt_below_motive_family = compat::find_child(tcx, dtt_mod, "BelowMotiveFamily")?.0;
    let dtt_brec_step = compat::find_child(tcx, dtt_mod, "BRecStep")?.0;

    let below_pair_proj = compat::find_child(tcx, dtt_mod, "BelowPairProj")?.0;
    let below_pair_fst_assoc = compat::assoc_items(tcx, below_pair_proj)
        .into_iter()
        .find(|(n, _, kind)| n.as_str() == "Fst" && matches!(kind, ty::AssocKind::Type { .. }))
        .map(|(_, d, _)| d)?;
    let below_lookup = compat::find_child(tcx, dtt_mod, "BelowLookup")?.0;
    let macro_ir_meta = compat::find_child(tcx, dtt_mod, "MacroIrMeta").map(|(d, _)| d);

    let expr_kind_mod = compat::find_child_mod(tcx, dtt_mod, "ExprKind")?;
    let ek_intro = compat::find_child_mod(tcx, expr_kind_mod, "intro")?;

    Some(KernelDefs {
        kernel_crate,
        expr_trait,
        expr_kind_assoc,
        has_eval_trait,
        nf_assoc,
        normal_form_trait,
        is_def_eq,
        type_trait,
        infer_type,
        infer_type_assoc,
        of_type,
        dtt_evaluator,
        dtt_can_compute,
        dtt_intro,
        dtt_elim,
        dtt_small_elim,
        dtt_large_elim,
        dtt_canonical,
        dtt_term,
        dtt_value,
        dtt_motive,
        dtt_small_motive,
        dtt_large_motive,
        dtt_matcher,
        dtt_small_matcher,
        dtt_large_matcher,
        dtt_larger_type,
        dtt_large_infer,
        dtt_interface,
        dtt_pi_interface,
        dtt_pi_arg,
        dtt_pi_apply_where,
        dtt_compute_block,
        dtt_compute_block_layer,
        dtt_match_input,
        dtt_arm_check,
        dtt_return_check,
        dtt_below_motive_family,
        dtt_brec_step,
        below_pair_proj,
        below_pair_fst_assoc,
        below_lookup,
        macro_ir_meta,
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
        expr_kind_motive: compat::find_child(tcx, ek_intro, "Motive")?.0,
        expr_kind_matcher: compat::find_child(tcx, ek_intro, "Matcher")?.0,
        expr_kind_match_arm: compat::find_child(tcx, ek_intro, "MatchArm")?.0,
        expr_kind_struct_carrier: compat::find_child(tcx, ek_intro, "StructCarrier")?.0,
        expr_kind_block: compat::find_child(tcx, ek_intro, "Block")?.0,
        expr_kind_match: compat::find_child(tcx, ek_intro, "Match")?.0,
        expr_kind_pi_motive_step: compat::find_child(tcx, ek_intro, "PiMotiveStep")?.0,
        expr_kind_pi_motive_lam: compat::find_child(tcx, ek_intro, "PiMotiveLam")?.0,
        expr_kind_match_as_type: compat::find_child(tcx, ek_intro, "MatchAsType")?.0,
        expr_kind_type_sort: compat::find_child(tcx, ek_intro, "TypeSort")?.0,
        expr_kind_index_placeholder: compat::find_child(tcx, ek_intro, "IndexPlaceholder")?.0,
        expr_kind_hole: compat::find_child(tcx, ek_intro, "Hole")?.0,
        expr_kind_sort_bump: compat::find_child(tcx, ek_intro, "SortBump")?.0,
        expr_kind_sort_wrap: compat::find_child(tcx, ek_intro, "SortWrap")?.0,
        expr_kind_default_motive: compat::find_child(tcx, ek_intro, "DefaultMotive")?.0,
        expr_kind_below_large_matcher: compat::find_child(tcx, ek_intro, "BelowLargeMatcher")?.0,
        expr_kind_brec_motive: compat::find_child(tcx, ek_intro, "BRecMotive")?.0,
        expr_kind_brec_matcher: compat::find_child(tcx, ek_intro, "BRecMatcher")?.0,
        expr_kind_below_motive_family: compat::find_child(tcx, ek_intro, "BelowMotiveFamily")?.0,
        expr_kind_brec_step_impl: compat::find_child(tcx, ek_intro, "BRecStepImpl")?.0,
        expr_kind_below_pair_type: compat::find_child(tcx, ek_intro, "BelowPairType")?.0,
        expr_kind_below_pair: compat::find_child(tcx, ek_intro, "BelowPair")?.0,
        expr_kind_below_entry: compat::find_child(tcx, ek_intro, "BelowEntry")?.0,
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
