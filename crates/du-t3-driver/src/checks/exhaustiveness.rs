//! Phase 2A, Check 1 — Match exhaustiveness & duplicate arms.
//!
//! Preempts rustc's `E0046` on `_match_k_check` and `E0119` on conflicting
//! `Eval` clauses with surface-framed diagnostics and paste-ready arm
//! skeletons.

use std::collections::HashMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{TyCtxt, TyKind};
use rustc_span::Span;

use crate::compat;
use crate::program::{CtorDef, Domain, Program, ZfnDef, ZfnKind};

/// Display name of the user-facing function owning `zfn` (unwrapping `_match_k`
/// to its enclosing top-level function name).
fn display_fn_name<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, zfn: &ZfnDef<'tcx>) -> String {
    let mut cur = zfn;
    while let ZfnKind::NestedMatch { parent, .. } = cur.kind {
        if let Some(p) = prog.functions.get(&parent) {
            cur = p;
        } else {
            break;
        }
    }
    compat::clean_def_path(tcx, cur.mod_id)
}

/// Format a paste-ready arm skeleton for a missing `zenum` constructor.
fn ctor_skeleton(tcx: TyCtxt<'_>, ctor: &CtorDef) -> String {
    let bounds_owner = ctor.infer_impl.unwrap_or(ctor.def_id);
    let gens = tcx.generics_of(bounds_owner);
    if gens.own_params.is_empty() {
        return format!("{} => ...", ctor.name);
    }
    let preds = compat::predicates_of(tcx, bounds_owner);
    let mut parts = Vec::new();
    for (i, param) in gens.own_params.iter().enumerate() {
        if matches!(param.kind, rustc_middle::ty::GenericParamDefKind::Lifetime) {
            parts.push(format!("'{}", param.name));
        } else if i < ctor.coord_count {
            parts.push(param.name.as_str().to_string());
        } else {
            let mut bounds = Vec::new();
            for (clause, _) in &preds {
                if let rustc_middle::ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
                    if let TyKind::Param(p) = tp.self_ty().kind() {
                        if p.index as usize == i {
                            let tr_name = compat::clean_def_path(tcx, tp.def_id());
                            if tr_name.ends_with("::Sized") || tr_name == "Sized" {
                                continue;
                            }
                            let args: Vec<String> = tp
                                .trait_ref
                                .args
                                .types()
                                .skip(1)
                                .map(|t| compat::format_dtt_ty(tcx, t))
                                .collect();
                            if args.is_empty() {
                                bounds.push(tr_name);
                            } else {
                                bounds.push(format!("{tr_name}<{}>", args.join(", ")));
                            }
                        }
                    }
                }
            }
            if bounds.is_empty() {
                parts.push(format!("{}: ...", param.name));
            } else {
                parts.push(format!("{}: {}", param.name, bounds.join(" + ")));
            }
        }
    }
    format!("{}<{}> => ...", ctor.name, parts.join(", "))
}

/// Check exhaustiveness and duplicate arms across all local matching functions.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) {
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let (Some(slot), Some(scrut_dom_id)) = (zfn.scrut_slot, zfn.scrut_dom) else {
            continue;
        };
        let Some(dom) = prog.domains.get(&scrut_dom_id) else {
            continue;
        };

        let fn_name = display_fn_name(tcx, prog, zfn);
        let dom_name = compat::clean_def_path(tcx, dom.mod_id());

        let mut seen: HashMap<DefId, Span> = HashMap::new();
        for clause in &zfn.clauses {
            let Some(scrut_arg) = clause.eval_args.get(slot) else {
                continue;
            };
            let Some(scrut_ty) = scrut_arg.as_type() else {
                continue;
            };
            let TyKind::Adt(adt, _) = scrut_ty.kind() else {
                continue;
            };
            let ctor_did = adt.did();
            if let Some(&first_span) = seen.get(&ctor_did) {
                let ctor_name = tcx.item_name(ctor_did);
                let mut err = tcx.dcx().struct_span_err(
                    clause.span,
                    format!("[dtt] duplicate match arm for `{ctor_name}` in `{fn_name}`"),
                );
                err.span_note(first_span, format!("first `{ctor_name}` arm defined here"));
                err.note("DTT clause-functions must be deterministic: each constructor may appear at most once");
                err.emit();
            } else {
                seen.insert(ctor_did, clause.span);
            }
        }

        match dom {
            Domain::Zenum(z) => {
                if !z.indices.is_empty() {
                    let missing_atbs: Vec<String> = z
                        .indices
                        .iter()
                        .filter(|idx| !zfn.match_atbs.contains(idx))
                        .map(|idx| format!("`{idx}`"))
                        .collect();
                    if !missing_atbs.is_empty() {
                        let example_atbs: Vec<String> = z
                            .indices
                            .iter()
                            .map(|idx| format!("{idx} = ..."))
                            .collect();
                        let mut err = tcx.dcx().struct_span_err(
                            zfn.span,
                            format!(
                                "[dtt] match on indexed domain `{dom_name}` in `{fn_name}` must explicitly bind index {} via `Idx = ...`",
                                missing_atbs.join(", ")
                            ),
                        );
                        err.help(format!(
                            "write `{dom_name}::AsTrait<..., {}>` in the `match ... as ...` scrutinee type",
                            example_atbs.join(", ")
                        ));
                        err.emit();
                    }
                }

                let missing: Vec<&CtorDef> = z
                    .ctors
                    .iter()
                    .filter(|c| !seen.contains_key(&c.def_id))
                    .collect();
                if !missing.is_empty() {
                    let missing_names: Vec<String> =
                        missing.iter().map(|c| format!("`{}`", c.name)).collect();
                    let skeletons: Vec<String> =
                        missing.iter().map(|c| ctor_skeleton(tcx, c)).collect();
                    let mut err = tcx.dcx().struct_span_err(
                        zfn.span,
                        format!(
                            "[dtt] non-exhaustive match on `{dom_name}` in `{fn_name}`: missing {}",
                            missing_names.join(", ")
                        ),
                    );
                    err.help(format!(
                        "add the missing arm(s):\n    {}",
                        skeletons.join(",\n    ")
                    ));
                    err.emit();
                }
            }
            Domain::Zstruct(s) => {
                if !seen.contains_key(&s.data) {
                    let mut err = tcx.dcx().struct_span_err(
                        zfn.span,
                        format!(
                            "[dtt] non-exhaustive match on `{dom_name}` in `{fn_name}`: missing `Data`"
                        ),
                    );
                    err.help(format!(
                        "add the `Data` arm: `{dom_name}::Data<..., I: {dom_name}::Interface<...>> => ...`"
                    ));
                    err.emit();
                }
            }
            Domain::DeclZfn(_) => {}
        }
    }
}
