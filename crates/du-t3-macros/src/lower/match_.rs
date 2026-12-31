//! Match lowering under the MLTT + NbE ABI: lowers top-level, nested, and
//! expression-scrutinee `match` expressions into `MatchCaptureSpec` (`_match_k`)
//! with capture stripping, arm-level bound restoration, same-block index
//! unification, synthetic `ArmCheck::__RetIdx_<Idx>` non-vacuous return-index
//! checking, `=> !` impossible arms, and definition-time scrutinee ATB checks.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::cancall::lower_cancall_expr;
use crate::analyze::recursion::{
    DescentEntry, RecContext, RecStrategy, classify_top_match, collect_needed_roots_for_match,
    rewrite_structural_self_calls, same_scrut_domain,
};
use crate::analyze::{
    BoundMode, Oblig, ScrutType, bound_implies_has_eval, capture_closure, dedup_obligs,
    resolve_scrut, scan_match, scan_match_arms_and_ty, scrut_canonical_bound, scrut_elim_no_atbs,
    scrut_intro_no_atbs, scrut_value_no_atbs, split_scrut_type, strip_value_atbs, token_occurs,
    translate_bound, translate_bound_with_retidx,
};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::ir::{ChildMod, MatchCaptureSpec, MatchKind, RetKind, Telescope, TypeParam};
use crate::lower::body::LoweredExpr;
use crate::lower::carrier::rewrite_inline_struct_lits;
use crate::lower::holes::{body_contains_hole, carrier_in_path, rewrite_holes};
use crate::lower::match_arm::{ArmLowerEnv, lower_match_arms};
use crate::lower::match_atb::{
    build_scrut_atb_check, compute_match_as_type_nf, resolve_dom_indices, resolve_dom_param_decls,
};
use crate::lower::ret::{
    apply_self_map, index_preds_for_bound, named_self_map, parse_ret_spec, selfify_param_bounds,
};
use crate::lower::{Amb, LowerCtx};
use crate::syntax::{Body, LifetimeParam, Match};
use crate::tokens::{app, path_ts, single_ident};

/// Delegation metadata returned to the owning `zfn` or outer arm.
pub(crate) struct MatchDelegation {
    /// Scrutinee expression (`N`, `Double<N>`, etc.).
    pub scrut_expr: TokenStream,
    /// Domain module path (`TNat`, `TList`, `Tree`, ...).
    pub dom_path: TokenStream,
    /// Eliminator trait `Dom::Elim<Params...>`.
    pub dom_elim: TokenStream,
    /// Positional domain arguments (`Params...`).
    pub dom_params: Vec<TokenStream>,
    /// Index names of the scrutinee domain (empty for non-indexed domains).
    pub scrut_indices: Vec<Ident>,
    /// Arguments passed to `_match_k::Matcher<...>` or `_match_k::StepImpl<...>`.
    pub matcher_args: Vec<TokenStream>,
    /// Scrutinee evaluation + self-call obligations.
    pub obligs: Vec<Oblig>,
}

/// Filter `ambient` to entries selected by `capture_closure`, preserving `Amb` metadata.
fn filter_ambient(selected: &[(Ident, TokenStream)], ambient: &[Amb]) -> Vec<Amb> {
    ambient
        .iter()
        .filter(|a| selected.iter().any(|(n, _)| *n == a.name))
        .cloned()
        .collect()
}

/// Lower a top-level parameter `match` into `_match_0`.
pub(crate) fn lower_top_match(
    m: &Match,
    lifetimes: &[LifetimeParam],
    top_amb: &[Amb],
    ret_bound: &TokenStream,
    user_where: &[TokenStream],
    ctx: &mut LowerCtx<'_>,
) -> Result<(MatchCaptureSpec, MatchDelegation), Error> {
    let mod_name = ctx.next_match();
    let amb_pairs = Amb::as_pairs(top_amb);
    let resolved = resolve_scrut(m, &amb_pairs)?;
    let scrut_id = single_ident(&m.scrut).expect("checked param match");
    let scrut_pos = top_amb
        .iter()
        .position(|a| a.name == scrut_id)
        .expect("checked param match");
    let strategy = classify_top_match(m, &resolved.parsed, &ctx.self_call, scrut_pos);
    let dom_path = path_ts(&resolved.parsed.dom);
    let dom_short = resolved
        .parsed
        .dom
        .last()
        .map(|i| i.to_string())
        .unwrap_or_default();
    let is_type_ret = matches!(ctx.self_call.ret.kind, RetKind::Type);
    let no_holes_or_imp = !body_contains_hole(&Body::Match(m.clone()))
        && !m.arms.iter().any(|a| matches!(a.body, Body::Impossible(_)));
    let match_kind = if is_type_ret && no_holes_or_imp {
        match strategy {
            RecStrategy::None | RecStrategy::PureIh
                if m.arms.iter().all(|a| matches!(a.body, Body::Expr(_))) =>
            {
                MatchKind::Large
            }
            RecStrategy::BelowBRec => MatchKind::LargeBelow,
            _ => MatchKind::Small,
        }
    } else if strategy == RecStrategy::BelowBRec {
        MatchKind::SmallBelow
    } else {
        MatchKind::Small
    };
    let scrut_indices: Vec<Ident> = resolve_dom_indices(&resolved.parsed, ctx.domain_table)?
        .into_iter()
        .map(|i| i.name)
        .collect();
    ctx.rec = RecContext {
        strategy,
        scrut_pos,
        dom_path,
        dom_short,
        dom_params: resolved.parsed.params.clone(),
        scrut_indices,
        raw_ih_type: None,
        match_kind,
        entries: Vec::new(),
        pi_fixed_args: Vec::new(),
        pi_changing_pos: Vec::new(),
    };

    lower_match_core(
        mod_name,
        m,
        &resolved.parsed,
        lifetimes,
        top_amb,
        top_amb.to_vec(),
        scrut_id.clone(),
        quote! { #scrut_id },
        Vec::new(),
        true,
        true,
        false,
        match_kind,
        None,
        ret_bound,
        user_where,
        ctx,
    )
}

/// Lower a nested variable `match` or an expression-scrutinee `match` into a
/// child `_match_k` module, returning its `ArmCheck::Result` projection and
/// obligation.
pub(crate) fn lower_nested_match(
    inner: &Match,
    lifetimes: &[LifetimeParam],
    ambient: &[Amb],
    ret_bound: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let mod_name = ctx.next_match();
    let amb_pairs = Amb::as_pairs(ambient);
    let resolved = resolve_scrut(inner, &amb_pairs)?;
    let scrut_ty = &resolved.ty;
    let st = &resolved.parsed;
    let has_hole = body_contains_hole(&Body::Match(inner.clone()));

    let ambient_ident =
        single_ident(&inner.scrut).filter(|id| ambient.iter().any(|a| a.name == *id));

    let needed_roots = collect_needed_roots_for_match(inner, &ctx.self_call, &ctx.rec);

    let (full_amb, scrut_param, scrut_expr, scrut_cancalls, scrut_obligs, is_var) =
        match &ambient_ident {
            Some(scrut_id) => {
                let telescope = if has_hole {
                    ambient.to_vec()
                } else {
                    let mut scan = scan_match(inner, scrut_ty);
                    scan.extend(ret_bound.clone());
                    scan.extend(quote! { #scrut_id });
                    scan.extend(needed_roots.clone());
                    let selected = capture_closure(&scan, &amb_pairs);
                    filter_ambient(&selected, ambient)
                };
                if !telescope.iter().any(|a| a.name == *scrut_id) {
                    return Err(Error::new(
                        inner.span,
                        "du_t3::program!: match scrutinee identifier not in scope",
                    ));
                }
                (
                    telescope,
                    scrut_id.clone(),
                    quote! { #scrut_id },
                    Vec::new(),
                    Vec::new(),
                    true,
                )
            }
            None => {
                let scrut_lit = crate::lower::body::rewrite_literal_suffixes(&inner.scrut);
                let scrut_lowered =
                    rewrite_inline_struct_lits(&scrut_lit, lifetimes, ambient, ctx)?;
                let mut matcher_path = ctx.mod_path.clone();
                matcher_path.push(mod_name.clone());
                let matcher_ident = Ident::new("Matcher", inner.span);
                let matcher_cap_idents: Vec<Ident> =
                    ambient.iter().map(|a| a.name.clone()).collect();
                let prev_enc = std::mem::replace(
                    &mut ctx.hole_enclosing,
                    carrier_in_path(&matcher_path, &matcher_ident, lifetimes, &matcher_cap_idents),
                );
                let scrut = rewrite_holes(&scrut_lowered.expr, lifetimes, &amb_pairs, ctx)?;
                ctx.hole_enclosing = prev_enc;
                let (scrut, rec_obligs) = rewrite_structural_self_calls(
                    &scrut,
                    &ctx.self_call,
                    &ctx.rec,
                    ctx.domain_table,
                );
                let mut obligs = scrut_lowered.obligs;
                obligs.extend(rec_obligs);

                let mut telescope = if has_hole {
                    ambient.to_vec()
                } else {
                    let mut scan = scan_match_arms_and_ty(inner, scrut_ty);
                    scan.extend(ret_bound.clone());
                    scan.extend(needed_roots.clone());
                    let selected = capture_closure(&scan, &amb_pairs);
                    filter_ambient(&selected, ambient)
                };
                let scrut_param = Ident::new("__Scrut", inner.span);
                let stripped_ty = scrut_value_no_atbs(st);
                telescope.push(Amb {
                    name: scrut_param.clone(),
                    bound: stripped_ty,
                    canon: None,
                    is_let: false,
                });
                (
                    telescope,
                    scrut_param,
                    scrut,
                    scrut_lowered.cancalls,
                    obligs,
                    false,
                )
            }
        };

    let parent_descent = ambient_ident.as_ref().and_then(|id| {
        if !ctx.rec.is_recursor_first() {
            return None;
        }
        let entry = ctx.rec.entries.iter().find(|e| e.var == *id)?;
        same_scrut_domain(st, &ctx.rec.dom_short, &ctx.rec.dom_params).then(|| entry.clone())
    });

    let has_parent_descent = parent_descent.is_some();

    let nested_kind = if ctx.rec.match_kind == MatchKind::LargeBelow
        && matches!(parse_ret_spec(ret_bound, ctx.domain_table).kind, RetKind::Type)
    {
        MatchKind::LargeBelow
    } else {
        MatchKind::Small
    };

    let emit_match_carrier = !has_parent_descent && nested_kind == MatchKind::Small;

    let (spec, delegation) = lower_match_core(
        mod_name.clone(),
        inner,
        st,
        lifetimes,
        ambient,
        full_amb,
        scrut_param.clone(),
        scrut_expr.clone(),
        scrut_obligs,
        is_var,
        false,
        emit_match_carrier,
        nested_kind,
        parent_descent,
        ret_bound,
        &[],
        ctx,
    )?;

    if emit_match_carrier {
        let mut match_args: Vec<TokenStream> = life_names(lifetimes);
        for (pname, _) in &spec.raw_input_pairs {
            if *pname == scrut_param {
                if is_var {
                    match_args.push(scrut_expr.clone());
                } else {
                    match_args.push(quote! { Eval<#scrut_expr> });
                }
            } else {
                match_args.push(quote! { #pname });
            }
        }
        ctx.child_mods.push(ChildMod::Match(Box::new(spec)));
        return Ok(LoweredExpr {
            expr: app(quote! { #mod_name::Match }, &match_args),
            cancalls: scrut_cancalls,
            obligs: Vec::new(),
        });
    }

    let scrut_expr = delegation.scrut_expr;
    let dom_elim = delegation.dom_elim;
    let dom_path = delegation.dom_path;
    let matcher = app(quote! { #mod_name::Matcher }, &delegation.matcher_args);
    let scrut_is_canonical = ambient_ident
        .as_ref()
        .and_then(|id| ambient.iter().find(|a| a.name == *id))
        .and_then(|a| crate::analyze::parse_value_bound(&a.bound))
        .is_some_and(|vp| vp.last == names::VALUE);
    let elim = if scrut_is_canonical {
        quote! { <#scrut_expr as #dom_elim>::Rec<#matcher> }
    } else {
        quote! { <Eval<#scrut_expr> as #dom_elim>::Rec<#matcher> }
    };
    let mut obligs = delegation.obligs;
    if nested_kind == MatchKind::LargeBelow {
        let mut sort_args = delegation.dom_params.clone();
        for iname in &delegation.scrut_indices {
            sort_args.push(quote! { #scrut_expr::#iname });
        }
        let sort_bump = app(quote! { #dom_path::elim::large::SortBump }, &sort_args);
        let mut li_args = delegation.dom_params.clone();
        li_args.push(sort_bump);
        let large_infer = app(quote! { #dom_path::elim::large::LargeInfer }, &li_args);
        obligs.push(Oblig {
            pred: quote! { #elim: #large_infer },
        });
        ctx.child_mods.push(ChildMod::Match(Box::new(spec)));
        return Ok(LoweredExpr {
            expr: quote! { <#elim as #large_infer>::__DttUnwrap },
            cancalls: scrut_cancalls,
            obligs: dedup_obligs(obligs),
        });
    }
    let mut arm_check_args: Vec<TokenStream> = life_names(lifetimes);
    for cap in &spec.captures {
        let name_str = cap.name.to_string();
        if token_occurs(&name_str, ret_bound) {
            let n = &cap.name;
            arm_check_args.push(quote! { #n = #n });
        }
    }
    if !spec.ret_idx_items.is_empty() {
        let nested_ret = parse_ret_spec(ret_bound, ctx.domain_table);
        if let RetKind::Value(info) = &nested_ret.kind {
            let eval_subj = quote! { Dtt::Evaluator };
            for (iname, uses_def_eq) in &spec.ret_idx_items {
                if let Some(entry) = info.indices.iter().find(|i| i.name == *iname) {
                    let assoc = format_ident!("__RetIdx_{}", iname);
                    let val = &entry.value;
                    if *uses_def_eq && has_parent_descent {
                        arm_check_args.push(quote! { #assoc: IsDefEq<#val> });
                        let mut ccs = Vec::new();
                        let _ = lower_cancall_expr(
                            val,
                            &eval_subj,
                            false,
                            &amb_pairs,
                            ctx.self_call.dom.as_ref(),
                            ctx.domain_table,
                            &mut ccs,
                        );
                        for cc in ccs {
                            obligs.push(Oblig {
                                pred: quote! { Dtt::Evaluator: #cc },
                            });
                        }
                    } else {
                        arm_check_args.push(quote! { #assoc = #val });
                    }
                }
            }
        }
    }
    let arm_check_bound = app(quote! { #mod_name::ArmCheck }, &arm_check_args);
    let arm_check_proj = app(quote! { #mod_name::ArmCheck }, &life_names(lifetimes));
    obligs.push(Oblig {
        pred: quote! { #elim: #arm_check_bound },
    });
    ctx.child_mods.push(ChildMod::Match(Box::new(spec)));
    Ok(LoweredExpr {
        expr: quote! { <#elim as #arm_check_proj>::Result },
        cancalls: scrut_cancalls,
        obligs: dedup_obligs(obligs),
    })
}

/// Core match lowering shared by top-level, nested, and expression-scrutinee
/// matches.
#[allow(clippy::too_many_arguments)]
fn lower_match_core(
    mod_name: Ident,
    m: &Match,
    st: &ScrutType,
    lifetimes: &[LifetimeParam],
    enclosing_ambient: &[Amb],
    full_amb: Vec<Amb>,
    scrut_param: Ident,
    scrut_expr: TokenStream,
    mut scrut_obligs: Vec<Oblig>,
    is_var_scrut: bool,
    is_top_match: bool,
    emit_match_carrier: bool,
    match_kind: MatchKind,
    parent_descent: Option<DescentEntry>,
    ret_bound: &TokenStream,
    user_where: &[TokenStream],
    ctx: &mut LowerCtx<'_>,
) -> Result<(MatchCaptureSpec, MatchDelegation), Error> {
    let use_below_step = is_top_match && match_kind.is_below();
    let use_large_elim = match_kind == MatchKind::Large;
    let is_large_below = match_kind == MatchKind::LargeBelow;
    let current_dom = ctx.self_call.dom.as_ref();
    let table = ctx.domain_table;
    let dom_path = path_ts(&st.dom);
    let dom_params = st.params.clone();
    let dom_elim = scrut_elim_no_atbs(st);
    let dom_intro = scrut_intro_no_atbs(st);
    let dom_indices = resolve_dom_indices(st, table)?;
    let dom_param_decls = resolve_dom_param_decls(st, &full_amb, table);
    let scrut_str = scrut_param.to_string();

    let mut stripped_pairs: Vec<(Ident, TokenStream)> = Vec::with_capacity(full_amb.len());
    for a in &full_amb {
        if a.name == scrut_param {
            stripped_pairs.push((a.name.clone(), scrut_value_no_atbs(st)));
        } else if token_occurs(&scrut_str, &a.bound) {
            let stripped = strip_value_atbs(&a.bound);
            if token_occurs(&scrut_str, &stripped) {
                stripped_pairs.push((a.name.clone(), TokenStream::new()));
            } else {
                stripped_pairs.push((a.name.clone(), stripped));
            }
        } else {
            stripped_pairs.push((a.name.clone(), a.bound.clone()));
        }
    }

    let stripped_mode = if matches!(match_kind, MatchKind::Small | MatchKind::SmallBelow) {
        BoundMode::Canonical
    } else {
        BoundMode::RawValue
    };
    let translated_stripped: Vec<(Ident, TokenStream)> = stripped_pairs
        .iter()
        .map(|(n, b)| (n.clone(), translate_bound(b, stripped_mode, Some(table))))
        .collect();
    let input_telescope = Telescope::from_pairs(lifetimes.to_vec(), &translated_stripped);

    let captures: Vec<TypeParam> = input_telescope
        .params
        .iter()
        .filter(|p| p.name != scrut_param)
        .cloned()
        .collect();

    let raw_captures: Vec<(Ident, TokenStream)> = stripped_pairs
        .iter()
        .filter(|(n, _)| *n != scrut_param)
        .cloned()
        .collect();

    let mut capture_let_canons: Vec<(Ident, TokenStream)> = Vec::new();
    let mut capture_index_preds: Vec<Oblig> = Vec::new();
    for a in &full_amb {
        if a.name == scrut_param {
            continue;
        }
        if a.is_let {
            if let Some(c) = &a.canon {
                capture_let_canons.push((a.name.clone(), c.clone()));
            }
        }
        if let Some((_, sb)) = stripped_pairs.iter().find(|(n, _)| *n == a.name) {
            capture_index_preds.extend(index_preds_for_bound(
                sb,
                &raw_captures,
                true,
                current_dom,
                table,
            ));
        }
    }
    let capture_index_preds = dedup_obligs(capture_index_preds);

    let ret_spec = parse_ret_spec(ret_bound, table);
    let mut canon_input_names: Vec<Ident> = vec![scrut_param.clone()];
    if let RetKind::Value(info) = &ret_spec.kind {
        let pos_ts: TokenStream = info.positional.iter().cloned().collect();
        for (n, _) in &stripped_pairs {
            if token_occurs(&n.to_string(), &pos_ts) && !canon_input_names.contains(n) {
                canon_input_names.push(n.clone());
            }
        }
    }
    for (_, b) in &stripped_pairs {
        if let Some(vp) = crate::analyze::parse_value_bound(b) {
            let pos_ts: TokenStream = vp.positional.iter().cloned().collect();
            for (n, _) in &stripped_pairs {
                if token_occurs(&n.to_string(), &pos_ts) && !canon_input_names.contains(n) {
                    canon_input_names.push(n.clone());
                }
            }
        }
    }
    let self_map = named_self_map(&stripped_pairs);
    let self_input_bounds =
        selfify_param_bounds(&stripped_pairs, &self_map, &canon_input_names, Some(table));
    let ret_idx_items: Vec<(Ident, bool)> = match &ret_spec.kind {
        RetKind::Value(info) => info
            .indices
            .iter()
            .map(|i| (i.name.clone(), i.uses_def_eq))
            .collect(),
        _ => Vec::new(),
    };
    let ret_idx_assoc = |name: &Ident| format_ident!("__RetIdx_{}", name);
    let self_ret_raw = apply_self_map(ret_bound, &self_map);
    let arm_check_where: Vec<Oblig> = Vec::new();
    let self_ret = if ret_idx_items.is_empty() {
        translate_bound(&self_ret_raw, BoundMode::RawValue, Some(table))
    } else {
        translate_bound_with_retidx(&self_ret_raw, &ret_idx_items, &ret_idx_assoc)
    };

    let atbs_trivial = st.atbs.iter().all(|a| {
        let iname = &a.name;
        crate::tokens::same_tokens(&a.value, &quote! { #scrut_param::#iname })
    });
    let scrut_atb_check = if is_var_scrut && !st.atbs.is_empty() && !atbs_trivial {
        Some(build_scrut_atb_check(
            m,
            st,
            lifetimes,
            enclosing_ambient,
            &scrut_param,
            current_dom,
            table,
        ))
    } else {
        None
    };

    let scrut_orig_bound = full_amb
        .iter()
        .find(|a| a.name == scrut_param)
        .map(|a| a.bound.clone())
        .unwrap_or_default();
    let scrut_orig_atbs: Vec<(String, TokenStream)> = split_scrut_type(&scrut_orig_bound)
        .map(|parsed| {
            parsed
                .atbs
                .into_iter()
                .map(|a| (a.name.to_string(), a.value))
                .collect()
        })
        .unwrap_or_default();

    let dom_short_name = st.dom.last().map(|i| i.to_string()).unwrap_or_default();
    let match_as_type_nf = if match_kind.is_large() {
        None
    } else {
        compute_match_as_type_nf(
            ret_bound,
            &scrut_str,
            &dom_indices,
            &dom_param_decls,
            &captures,
            lifetimes,
            table,
        )
    };
    let mut match_ctx = ctx.child(mod_name.clone());
    if is_top_match && match_ctx.rec.is_recursor_first() {
        match_ctx.rec.raw_ih_type = match_as_type_nf.as_ref().map(|m| m.raw_ty.clone());
    }
    let mat_extra_names: Vec<TokenStream> = match_as_type_nf
        .as_ref()
        .map(|m| {
            m.extra_params
                .iter()
                .map(|(n, _)| quote! { #n })
                .collect()
        })
        .unwrap_or_default();
    let mat_param_names: Vec<TokenStream> = match_as_type_nf
        .as_ref()
        .map(|m| {
            m.mat_params
                .iter()
                .map(|(n, _)| quote! { #n })
                .collect()
        })
        .unwrap_or_default();
    let motive_fam_app = app(quote! { MotiveFam }, &mat_extra_names);
    let match_as_type_path = {
        let fn_id = Ident::new(names::FN_ALIAS, m.span);
        let mat_id = Ident::new(names::MATCH_AS_TYPE, m.span);
        let segs = &match_ctx.mod_path;
        quote! { #fn_id::#(#segs::)*#mat_id }
    };

    let arm_env = ArmLowerEnv {
        st,
        lifetimes,
        full_amb: &full_amb,
        stripped_pairs: &stripped_pairs,
        scrut_param: &scrut_param,
        scrut_str: &scrut_str,
        dom_path: &dom_path,
        dom_short_name: &dom_short_name,
        dom_intro: &dom_intro,
        dom_params: &dom_params,
        dom_indices: &dom_indices,
        captures: &captures,
        raw_captures: &raw_captures,
        capture_let_canons: &capture_let_canons,
        scrut_orig_atbs: &scrut_orig_atbs,
        ret_bound,
        ret_idx_items: &ret_idx_items,
        user_where,
        match_kind,
        is_top_match,
        use_below_step,
        use_large_elim,
        is_large_below,
        parent_descent: parent_descent.as_ref(),
        mat_param_names: &mat_param_names,
        motive_fam_app: &motive_fam_app,
        match_as_type_path: &match_as_type_path,
        current_dom,
        table,
    };
    let arms = lower_match_arms(&m.arms, &arm_env, ctx, &mut match_ctx)?;

    let scrut_is_canonical_param = is_var_scrut
        && enclosing_ambient
            .iter()
            .find(|a| a.name == scrut_param)
            .and_then(|a| crate::analyze::parse_value_bound(&a.bound))
            .is_some_and(|vp| vp.last == names::VALUE);
    let atbs_trivial = st.atbs.iter().all(|a| {
        let iname = &a.name;
        crate::tokens::same_tokens(&a.value, &quote! { #scrut_param::#iname })
    });
    let scrut_is_already_value = is_var_scrut
        && (st.atbs.is_empty() || (scrut_is_canonical_param && atbs_trivial))
        && enclosing_ambient
            .iter()
            .find(|a| a.name == scrut_param)
            .is_some_and(|a| !a.is_let);
    if !scrut_is_already_value && !is_top_match && !emit_match_carrier {
        let scrut_canon = scrut_canonical_bound(st, Some(table));
        scrut_obligs.push(Oblig {
            pred: quote! { #scrut_expr: HasEval<__NF: #scrut_canon> },
        });
    }
    let eval_subj = quote! { Dtt::Evaluator };
    let enc_pairs = Amb::as_pairs(enclosing_ambient);
    for a in &st.atbs {
        let uses_def_eq = match &a.bound {
            Some(b) => bound_implies_has_eval(b),
            None => table
                .domain(&dom_short_name)
                .and_then(|d| d.indices.iter().find(|p| p.name == a.name))
                .and_then(|p| p.bound.as_ref())
                .map_or(true, bound_implies_has_eval),
        };
        if uses_def_eq && !is_top_match && !emit_match_carrier {
            let mut ccs = Vec::new();
            let _ = lower_cancall_expr(
                &a.value,
                &eval_subj,
                false,
                &enc_pairs,
                current_dom,
                table,
                &mut ccs,
            );
            for cc in ccs {
                scrut_obligs.push(Oblig {
                    pred: quote! { Dtt::Evaluator: #cc },
                });
            }
        }
    }

    let mut matcher_args: Vec<TokenStream> = life_names(lifetimes);
    matcher_args.extend(captures.iter().map(|c| {
        let n = &c.name;
        quote! { #n }
    }));

    let scrut_indices: Vec<Ident> = dom_indices.iter().map(|i| i.name.clone()).collect();
    let spec = MatchCaptureSpec {
        mod_name,
        span: m.span,
        dom_path: dom_path.clone(),
        dom_intro,
        dom_params: dom_params.clone(),
        dom_param_decls,
        dom_indices,
        input_telescope,
        raw_input_pairs: stripped_pairs,
        scrut_param,
        dom_elim: dom_elim.clone(),
        ret_spec,
        current_dom: current_dom.cloned(),
        emit_match_carrier,
        self_input_bounds,
        captures,
        raw_captures,
        capture_let_canons,
        capture_index_preds,
        self_ret,
        arm_check_where,
        ret_idx_items,
        arms,
        scrut_atb_check,
        kind: match_kind,
        is_top_match,
        match_as_type_nf,
        child_mods: match_ctx.child_mods,
    };

    let delegation = MatchDelegation {
        scrut_expr,
        dom_path,
        dom_elim,
        dom_params,
        scrut_indices,
        matcher_args,
        obligs: dedup_obligs(scrut_obligs),
    };

    Ok((spec, delegation))
}
