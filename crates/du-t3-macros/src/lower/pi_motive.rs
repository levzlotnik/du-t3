//! Lowering for `RecStrategy::PiMotive`: lowers a changing-argument top-level
//! parameter `match` into a synthesized `_pi_motive` `DeclZfn` + outer
//! `OuterMatcher` (`_match_0`) with zero recursive self-calls.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::cancall::{lower_cancall_expr, push_unique_ts};
use crate::analyze::recursion::{
    DescentEntry, RecContext, RecStrategy, classify_pi_motive_params,
};
use crate::analyze::{
    arm_field_bounds, canonical_from_bound, has_interface, is_recursive_arm_field, resolve_scrut,
    scrut_elim_no_atbs, scrut_intro_no_atbs, split_pat_args, subst_param_with_indices,
};
use crate::diagnostics::Error;
use crate::ir::{
    DomainIndexInfo, DomainIndexTable, MatchKind, PiArmSpec, PiMotiveSpec, TypeParam,
};
use crate::lower::body::lower_body;
use crate::lower::holes::carrier_in_path;
use crate::lower::match_atb::resolve_dom_indices;
use crate::lower::ret::parse_ret_spec;
use crate::lower::{Amb, LowerCtx};
use crate::syntax::{DeclZfn, LifetimeParam, Match, Param};
use crate::tokens::{app, path_ts, single_ident};

/// Lower a top-level parameter `match` classified as `RecStrategy::PiMotive`
/// into `PiMotiveSpec` (`_pi_motive` + `_match_0`).
pub(crate) fn lower_pi_motive_match(
    m: &Match,
    lifetimes: &[LifetimeParam],
    top_amb: &[Amb],
    ret_bound: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<PiMotiveSpec, Error> {
    let mod_name = ctx.next_match();
    let amb_pairs = Amb::as_pairs(top_amb);
    let resolved = resolve_scrut(m, &amb_pairs)?;
    let scrut_name = single_ident(&m.scrut).expect("checked param match");
    let scrut_pos = top_amb
        .iter()
        .position(|a| a.name == scrut_name)
        .expect("checked param match");

    let (fixed_pos, changing_pos) = classify_pi_motive_params(m, &ctx.self_call, scrut_pos);
    let fixed_raw: Vec<(Ident, TokenStream)> = fixed_pos
        .iter()
        .map(|&p| (top_amb[p].name.clone(), top_amb[p].bound.clone()))
        .collect();
    let changing_raw_orig: Vec<(Ident, TokenStream)> = changing_pos
        .iter()
        .map(|&p| (top_amb[p].name.clone(), top_amb[p].bound.clone()))
        .collect();

    let dom_path = path_ts(&resolved.parsed.dom);
    let dom_short = resolved
        .parsed
        .dom
        .last()
        .map(ToString::to_string)
        .unwrap_or_default();
    let dom_params = resolved.parsed.params.clone();
    let dom_elim = scrut_elim_no_atbs(&resolved.parsed);
    let dom_intro = scrut_intro_no_atbs(&resolved.parsed);

    let dom_idx_params = resolve_dom_indices(&resolved.parsed, ctx.domain_table)?;
    let scrut_indices: Vec<(Ident, TokenStream)> = dom_idx_params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
        .collect();

    let scrut_str = scrut_name.to_string();
    let idx_to_bare: Vec<(String, TokenStream)> = scrut_indices
        .iter()
        .map(|(n, _)| (n.to_string(), quote! { #n }))
        .collect();

    let pi_targs: Vec<Param> = fixed_raw
        .iter()
        .map(|(n, b)| Param {
            name: n.clone(),
            bound: b.clone(),
        })
        .collect();
    let pi_indices: Vec<Param> = scrut_indices
        .iter()
        .map(|(n, b)| Param {
            name: n.clone(),
            bound: b.clone(),
        })
        .collect();
    let pi_iargs: Vec<Param> = changing_raw_orig
        .iter()
        .map(|(n, b)| Param {
            name: n.clone(),
            bound: subst_param_with_indices(b, &scrut_str, &quote! { #scrut_name }, Some(&dom_intro), &idx_to_bare),
        })
        .collect();
    let pi_ret = subst_param_with_indices(
        ret_bound,
        &scrut_str,
        &quote! { #scrut_name },
        Some(&dom_intro),
        &idx_to_bare,
    );

    let pi_decl = DeclZfn {
        attrs: TokenStream::new(),
        name: Ident::new("_pi_motive", m.span),
        lifetimes: lifetimes.to_vec(),
        targs: pi_targs,
        indices: pi_indices,
        iargs: pi_iargs,
        ret: pi_ret,
        where_preds: Vec::new(),
    };

    let mut local_table: DomainIndexTable = ctx.domain_table.clone();
    local_table.register_zfn("_pi_motive::App".to_string());
    if !scrut_indices.is_empty() {
        local_table.domains.push(DomainIndexInfo {
            name: "_pi_motive".to_string(),
            params: fixed_raw
                .iter()
                .map(|(n, b)| TypeParam {
                    name: n.clone(),
                    bound: (!b.is_empty()).then(|| b.clone()),
                })
                .collect(),
            indices: scrut_indices
                .iter()
                .map(|(n, b)| TypeParam {
                    name: n.clone(),
                    bound: (!b.is_empty()).then(|| b.clone()),
                })
                .collect(),
            ctors: Vec::new(),
        });
    }

    let fixed_arg_names: Vec<TokenStream> = fixed_raw.iter().map(|(n, _)| quote! { #n }).collect();
    let fixed_name_set: Vec<String> = fixed_raw.iter().map(|(n, _)| n.to_string()).collect();

    let mut arms_out: Vec<PiArmSpec> = Vec::with_capacity(m.arms.len());
    for arm in &m.arms {
        let ctor_name = arm.ctor.last().expect("non-empty ctor path").clone();
        let (coords, typed) = split_pat_args(&arm.args);

        let mut fields_raw: Vec<(Ident, TokenStream)> = Vec::with_capacity(typed.len());
        let mut ih_fields: Vec<(Ident, Ident, Vec<TokenStream>)> = Vec::new();
        let mut entries: Vec<DescentEntry> = Vec::new();

        for (fname, fbound) in &typed {
            let _ = arm_field_bounds(fname, fbound, &resolved.parsed, &fixed_name_set, Some(&local_table));
            fields_raw.push((fname.clone(), fbound.clone()));
            if !has_interface(fbound) && is_recursive_arm_field(fbound, &resolved.parsed) {
                let ih = format_ident!("IH_{}", fname);
                let f_idxs: Vec<TokenStream> = scrut_indices
                    .iter()
                    .map(|(iname, _)| quote! { #fname::#iname })
                    .collect();
                ih_fields.push((ih.clone(), fname.clone(), f_idxs));
                entries.push(DescentEntry {
                    var: fname.clone(),
                    root_param: ih,
                    steps: vec![(0, 1)],
                    destructured: false,
                });
            }
        }

        let mut ctor_app_args: Vec<TokenStream> = Vec::new();
        for c in &coords {
            ctor_app_args.push(c.clone());
        }
        for (fname, _) in &typed {
            ctor_app_args.push(quote! { #fname });
        }
        let ctor_app = app(quote! { #dom_path::#ctor_name }, &ctor_app_args);

        let ctor_ret_indices: Vec<(Ident, TokenStream)> = scrut_indices
            .iter()
            .map(|(iname, _)| {
                let val = local_table
                    .domain(&dom_short)
                    .and_then(|di| di.ctor(&ctor_name.to_string()))
                    .and_then(|ci| {
                        let idx_expr = ci
                            .ret_indices
                            .iter()
                            .find(|(k, _)| *k == iname.to_string())
                            .map(|(_, v)| v.clone())?;
                        let mut renamed = idx_expr;
                        for (decl_f, (pat_f, _)) in ci.fields.iter().zip(&typed) {
                            if *decl_f != pat_f.to_string() {
                                renamed = subst_param_with_indices(
                                    &renamed,
                                    decl_f,
                                    &quote! { #pat_f },
                                    None,
                                    &[],
                                );
                            }
                        }
                        Some(renamed)
                    })
                    .unwrap_or_else(|| quote! { <#ctor_app as #dom_intro>::#iname });
                (iname.clone(), val)
            })
            .collect();

        let ctor_idx_map: Vec<(String, TokenStream)> = ctor_ret_indices
            .iter()
            .map(|(n, v)| (n.to_string(), v.clone()))
            .collect();

        let arm_changing_raw: Vec<(Ident, TokenStream)> = changing_raw_orig
            .iter()
            .map(|(n, b)| {
                let bs = subst_param_with_indices(
                    b,
                    &scrut_str,
                    &ctor_app,
                    Some(&dom_intro),
                    &ctor_idx_map,
                );
                (n.clone(), bs)
            })
            .collect();

        let arm_ret_ts = subst_param_with_indices(
            ret_bound,
            &scrut_str,
            &ctor_app,
            Some(&dom_intro),
            &ctor_idx_map,
        );
        let arm_ret_spec = parse_ret_spec(&arm_ret_ts, &local_table);

        let mut arm_ambient: Vec<Amb> = Vec::new();
        for (n, b) in &fixed_raw {
            arm_ambient.push(Amb {
                name: n.clone(),
                bound: b.clone(),
                canon: canonical_from_bound(b, Some(&local_table)),
                is_let: false,
            });
        }
        for (n, b) in &fields_raw {
            arm_ambient.push(Amb {
                name: n.clone(),
                bound: b.clone(),
                canon: canonical_from_bound(b, Some(&local_table)),
                is_let: false,
            });
        }
        for (ih, _fname, f_idxs) in &ih_fields {
            let mut val_args: Vec<TokenStream> = fixed_arg_names.clone();
            for ((iname, _), fexpr) in scrut_indices.iter().zip(f_idxs) {
                val_args.push(quote! { #iname = #fexpr });
            }
            let ih_bound = app(quote! { __fn::_pi_motive::Value }, &val_args);
            arm_ambient.push(Amb {
                name: ih.clone(),
                bound: ih_bound.clone(),
                canon: canonical_from_bound(&ih_bound, Some(&local_table)),
                is_let: false,
            });
        }
        for (n, b) in &arm_changing_raw {
            arm_ambient.push(Amb {
                name: n.clone(),
                bound: b.clone(),
                canon: canonical_from_bound(b, Some(&local_table)),
                is_let: false,
            });
        }

        let mut arm_ctx = ctx.child(mod_name.clone());
        let step_name = format_ident!("Step_{}", ctor_name);
        let step_arg_idents: Vec<Ident> = arm_ambient.iter().map(|a| a.name.clone()).collect();
        arm_ctx.hole_enclosing = carrier_in_path(
            &arm_ctx.mod_path,
            &step_name,
            lifetimes,
            &step_arg_idents,
        );
        arm_ctx.domain_table = &local_table;
        arm_ctx.rec = RecContext {
            strategy: RecStrategy::PiMotive,
            scrut_pos,
            dom_path: dom_path.clone(),
            dom_short: dom_short.clone(),
            dom_params: dom_params.clone(),
            scrut_indices: scrut_indices.iter().map(|(n, _)| n.clone()).collect(),
            raw_ih_type: None,
            match_kind: MatchKind::Small,
            entries,
            pi_fixed_args: fixed_arg_names.clone(),
            pi_changing_pos: changing_pos.clone(),
        };

        let lowered = lower_body(&arm.body, lifetimes, &arm_ambient, &arm_ret_ts, &mut arm_ctx)?;

        let self_subj = quote! { Self };
        let arm_amb_pairs = Amb::as_pairs(&arm_ambient);
        let mut body_cancalls: Vec<TokenStream> = Vec::new();
        for c in &lowered.cancalls {
            push_unique_ts(&mut body_cancalls, c.clone());
        }
        let body_canon_expr = lower_cancall_expr(
            &lowered.expr,
            &self_subj,
            true,
            &arm_amb_pairs,
            arm_ctx.self_call.dom.as_ref(),
            &local_table,
            &mut body_cancalls,
        );

        arms_out.push(PiArmSpec {
            ctor_name,
            span: arm.span,
            rhs_span: arm.rhs_span,
            fields_raw,
            ih_fields,
            ctor_ret_indices,
            body_canon_expr,
            body_cancalls,
            body_obligs: lowered.obligs,
            changing_raw: arm_changing_raw,
            arm_ret_spec,
            child_mods: arm_ctx.child_mods,
        });
    }

    Ok(PiMotiveSpec {
        mod_name,
        span: m.span,
        lifetimes: lifetimes.to_vec(),
        fixed_raw,
        scrut_name,
        dom_path,
        dom_params,
        dom_elim,
        scrut_indices,
        changing_raw: changing_raw_orig,
        pi_decl,
        arms: arms_out,
        current_dom: ctx.self_call.dom.clone(),
    })
}
