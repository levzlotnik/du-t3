//! Match lowering: lowers top-level, nested, and expression-scrutinee `match`
//! expressions into `MatchCaptureSpec` (`_match_k`) with B2 capture stripping,
//! arm-level bound restoration, same-block index unification, `=> !`
//! impossible arms, and definition-time ATB checks.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{format_ident, quote};

use crate::analyze::{
    Oblig, ScrutType, arm_field_bound, capture_closure, collect_calls, dedup_obligs, has_interface,
    is_recursive_arm_field, resolve_scrut, scan_match, scan_match_arms_and_ty,
    scrut_has_elim_no_atbs, split_pat_args, split_scrut_type, strip_astrait_atbs,
    strip_scrut_atb_bounds, subst_idents, subst_param, token_occurs,
};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::ir::{
    ArmBody, ArmSpec, ChildMod, MatchCaptureSpec, ScrutAtbCheck, Telescope, TypeParam,
};
use crate::lower::LowerCtx;
use crate::lower::body::{LoweredExpr, lower_body};
use crate::lower::carrier::rewrite_inline_struct_lits;
use crate::lower::holes::{body_contains_hole, carrier_in_path, rewrite_holes};
use crate::lower::precond::{extract_ret_spec, input_preds, named_self_map, selfify_param_bounds};
use crate::syntax::{Body, LifetimeParam, Match};
use crate::tokens::{
    app, is_lifetime, leading_path, path_ts, single_ident, split_commas, trailing_angle_start,
};

/// Delegation metadata returned to the owning `zfn` or outer arm.
pub(crate) struct MatchDelegation {
    /// Scrutinee expression (`N`, `Double::Call<N>`, etc.).
    pub scrut_expr: TokenStream,
    /// Eliminator trait `Dom::HasElim<Params...>`.
    pub dom_has_elim: TokenStream,
    /// Arguments passed to `_match_k::Matcher<...>`.
    pub matcher_args: Vec<TokenStream>,
    /// Any obligations needed to form the scrutinee expression itself.
    pub obligs: Vec<Oblig>,
}

/// Lower a top-level parameter `match` into `_match_0`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lower_top_match(
    m: &Match,
    lifetimes: &[LifetimeParam],
    tel_pairs: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    enclosing_sig_obligs: &[Oblig],
    user_obligs: &[Oblig],
    ctx: &mut LowerCtx<'_>,
) -> Result<(MatchCaptureSpec, MatchDelegation), Error> {
    let (_, mod_name) = ctx.next_match();
    let resolved = resolve_scrut(m, tel_pairs)?;
    let scrut_id = single_ident(&m.scrut).expect("checked param match");

    lower_match_core(
        mod_name,
        m,
        &resolved.parsed,
        lifetimes,
        tel_pairs,
        tel_pairs.to_vec(),
        scrut_id.clone(),
        quote! { #scrut_id },
        Vec::new(),
        true,
        ret_bound,
        enclosing_sig_obligs,
        user_obligs,
        ctx,
    )
}

/// Lower a nested variable `match` or an expression-scrutinee `match` into a
/// child `_match_k` module, returning its `ArmCheck::Result` projection and
/// obligation.
pub(crate) fn lower_nested_match(
    inner: &Match,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let (_, mod_name) = ctx.next_match();
    let resolved = resolve_scrut(inner, ambient)?;
    let scrut_ty = &resolved.ty;
    let st = &resolved.parsed;
    let has_hole = body_contains_hole(&Body::Match(inner.clone()));

    let ambient_ident =
        single_ident(&inner.scrut).filter(|id| ambient.iter().any(|(n, _)| n == id));

    let (full_telescope, scrut_param, scrut_expr, scrut_obligs, is_var) = match ambient_ident {
        Some(scrut_id) => {
            let telescope = if has_hole {
                ambient.to_vec()
            } else {
                let mut scan = scan_match(inner, scrut_ty);
                scan.extend(ret_bound.clone());
                scan.extend(quote! { #scrut_id });
                capture_closure(&scan, ambient)
            };
            if !telescope.iter().any(|(n, _)| n == &scrut_id) {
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
                true,
            )
        }
        None => {
            let scrut_lowered =
                rewrite_inline_struct_lits(&inner.scrut, lifetimes, ambient, ctx)?;
            let mut matcher_path = ctx.mod_path.clone();
            matcher_path.push(mod_name.clone());
            let matcher_ident = Ident::new("Matcher", inner.span);
            let matcher_cap_idents: Vec<Ident> = ambient.iter().map(|(n, _)| n.clone()).collect();
            let prev_enc = std::mem::replace(
                &mut ctx.hole_enclosing,
                carrier_in_path(&matcher_path, &matcher_ident, lifetimes, &matcher_cap_idents),
            );
            let prev_obligs = std::mem::take(&mut ctx.hole_enclosing_obligs);
            let scrut = rewrite_holes(&scrut_lowered.expr, lifetimes, ambient, ctx)?;
            ctx.hole_enclosing = prev_enc;
            ctx.hole_enclosing_obligs = prev_obligs;
            let mut obligs = scrut_lowered.obligs;
            obligs.extend(ctx.recursion.instantiate(&scrut));
            obligs.extend(collect_calls(&scrut, ambient));

            let mut telescope = if has_hole {
                ambient.to_vec()
            } else {
                let mut scan = scan_match_arms_and_ty(inner, scrut_ty);
                scan.extend(ret_bound.clone());
                capture_closure(&scan, ambient)
            };
            let scrut_param = Ident::new("__Scrut", inner.span);
            let stripped_ty = strip_scrut_atb_bounds(st);
            telescope.push((scrut_param.clone(), stripped_ty));
            (telescope, scrut_param, scrut, obligs, false)
        }
    };

    let mut sig_obligs: Vec<Oblig> = Vec::new();
    for (_, b) in ambient {
        if !b.is_empty() {
            sig_obligs.extend(collect_calls(b, ambient));
        }
    }
    let (spec, delegation) = lower_match_core(
        mod_name.clone(),
        inner,
        st,
        lifetimes,
        ambient,
        full_telescope,
        scrut_param,
        scrut_expr,
        scrut_obligs,
        is_var,
        ret_bound,
        &dedup_obligs(sig_obligs),
        &[],
        ctx,
    )?;

    let scrut_expr = delegation.scrut_expr;
    let dom_has_elim = delegation.dom_has_elim;
    let matcher = app(quote! { #mod_name::Matcher }, &delegation.matcher_args);
    let elim = quote! { <#scrut_expr as #dom_has_elim>::Elim<#matcher> };
    let mut arm_check_args: Vec<TokenStream> = life_names(lifetimes);
    for cap in &spec.captures {
        let name_str = cap.name.to_string();
        if token_occurs(&name_str, ret_bound) {
            let n = &cap.name;
            arm_check_args.push(quote! { #n = #n });
        }
    }
    let arm_check_bound = app(quote! { #mod_name::ArmCheck }, &arm_check_args);
    let arm_check_proj = app(quote! { #mod_name::ArmCheck }, &life_names(lifetimes));
    let mut obligs = delegation.obligs;
    obligs.extend(collect_calls(ret_bound, ambient));
    obligs.push(Oblig {
        pred: quote! { #elim: #arm_check_bound },
    });
    ctx.child_mods.push(ChildMod::Match(Box::new(spec)));
    Ok(LoweredExpr {
        expr: quote! { <#elim as #arm_check_proj>::Result },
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
    enclosing_ambient: &[(Ident, TokenStream)],
    full_telescope: Vec<(Ident, TokenStream)>,
    scrut_param: Ident,
    scrut_expr: TokenStream,
    scrut_obligs: Vec<Oblig>,
    is_var_scrut: bool,
    ret_bound: &TokenStream,
    enclosing_sig_obligs: &[Oblig],
    user_obligs: &[Oblig],
    ctx: &mut LowerCtx<'_>,
) -> Result<(MatchCaptureSpec, MatchDelegation), Error> {
    let dom_path = path_ts(&st.dom);
    let dom_params = st.params.clone();
    let dom_has_elim = scrut_has_elim_no_atbs(st);
    let dom_indices: Vec<TypeParam> = st
        .atbs
        .iter()
        .map(|a| TypeParam {
            name: a.name.clone(),
            bound: a.bound.clone(),
        })
        .collect();
    let scrut_str = scrut_param.to_string();

    let mut stripped_pairs: Vec<(Ident, TokenStream)> = Vec::with_capacity(full_telescope.len());
    for (name, bound) in &full_telescope {
        if *name == scrut_param {
            stripped_pairs.push((name.clone(), strip_astrait_atbs(bound)));
        } else if token_occurs(&scrut_str, bound) {
            let stripped = strip_astrait_atbs(bound);
            if token_occurs(&scrut_str, &stripped) {
                stripped_pairs.push((name.clone(), TokenStream::new()));
            } else {
                stripped_pairs.push((name.clone(), stripped));
            }
        } else {
            stripped_pairs.push((name.clone(), bound.clone()));
        }
    }

    let input_telescope = Telescope::from_pairs(lifetimes.to_vec(), &stripped_pairs);
    let captures: Vec<TypeParam> = input_telescope
        .params
        .iter()
        .filter(|p| p.name != scrut_param)
        .cloned()
        .collect();

    let non_scrut_user: Vec<Oblig> = user_obligs
        .iter()
        .filter(|o| !token_occurs(&scrut_str, &o.pred))
        .cloned()
        .collect();
    let self_map = named_self_map(&stripped_pairs);
    let self_input_bounds = selfify_param_bounds(&stripped_pairs, &self_map);
    let input_plain_preds = input_preds(&stripped_pairs, &non_scrut_user);
    let ret = extract_ret_spec(ret_bound, &self_map);

    let scrut_atb_check = if is_var_scrut && !st.atbs.is_empty() {
        Some(build_scrut_atb_check(
            m,
            st,
            lifetimes,
            enclosing_ambient,
            &scrut_param,
            enclosing_sig_obligs,
        ))
    } else {
        None
    };

    let scrut_orig_bound = full_telescope
        .iter()
        .find(|(n, _)| *n == scrut_param)
        .map(|(_, b)| b.clone())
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
    let mut match_ctx = ctx.child(mod_name.clone());
    let match_as_type_path = {
        let fn_id = Ident::new(names::FN_ALIAS, m.span);
        let mat_id = Ident::new(names::MATCH_AS_TYPE, m.span);
        let segs = &match_ctx.mod_path;
        quote! { #fn_id::#(#segs::)*#mat_id }
    };
    let mut seen_ctors: Vec<String> = Vec::new();
    let mut arms: Vec<ArmSpec> = Vec::with_capacity(m.arms.len());

    for arm in &m.arms {
        let ctor_name = arm
            .ctor
            .last()
            .expect("constructor path has at least one segment")
            .clone();
        let ctor_str = ctor_name.to_string();
        let first_for_ctor = !seen_ctors.contains(&ctor_str);
        if first_for_ctor {
            seen_ctors.push(ctor_str.clone());
        }
        let arm_struct_name = format_ident!("{}{}", names::ARM_PREFIX, ctor_name, span = arm.span);

        let (bare, typed) = split_pat_args(&arm.args);
        let ctor_ts = path_ts(&arm.ctor);
        let mut ctor_args: Vec<TokenStream> = st
            .params
            .iter()
            .filter(|p| is_lifetime(p))
            .cloned()
            .collect();
        ctor_args.extend(bare.into_iter().filter(|t| !is_lifetime(t)));
        for (n, _) in &typed {
            ctor_args.push(quote! { #n });
        }
        let ctor_app = app(ctor_ts, &ctor_args);

        let arm_field_names: Vec<String> = typed.iter().map(|(n, _)| n.to_string()).collect();
        let ambient_capture_names: Vec<String> = captures
            .iter()
            .map(|c| c.name.to_string())
            .filter(|name| !arm_field_names.contains(name))
            .collect();
        let matcher_fields: Vec<(Ident, TokenStream)> = typed
            .iter()
            .map(|(n, b)| (n.clone(), arm_field_bound(b, st, &ambient_capture_names)))
            .collect();

        let ih_names: Vec<Ident> = typed
            .iter()
            .filter(|(_, b)| !has_interface(b) && is_recursive_arm_field(b, st))
            .map(|(n, _)| format_ident!("IH_{}", n))
            .collect();

        let derived = derive_captures_from_indices(
            &dom_short_name,
            &ctor_str,
            &typed,
            &scrut_orig_atbs,
            &captures,
            &scrut_str,
            ctx.domain_table,
        );
        let is_derived = |name: &str| derived.iter().any(|(d, _)| d == name);

        let arm_captures: Vec<TypeParam> = captures
            .iter()
            .filter(|c| !is_derived(&c.name.to_string()))
            .cloned()
            .collect();

        let mut restored_where: Vec<Oblig> = Vec::new();
        let mut arm_ambient: Vec<(Ident, TokenStream)> = Vec::new();
        for (cname, orig_bound) in &full_telescope {
            if *cname == scrut_param || is_derived(&cname.to_string()) {
                continue;
            }
            let subst_bound = if orig_bound.is_empty() {
                TokenStream::new()
            } else {
                let s1 = subst_param(orig_bound, &scrut_str, &ctor_app, Some(&dom_has_elim));
                subst_idents(&s1, &derived)
            };
            arm_ambient.push((cname.clone(), subst_bound.clone()));
            if !orig_bound.is_empty()
                && (token_occurs(&scrut_str, orig_bound) || !derived.is_empty())
            {
                restored_where.push(Oblig {
                    pred: quote! { #cname: #subst_bound },
                });
            }
        }
        arm_ambient.extend(typed.iter().cloned());
        for ih in &ih_names {
            arm_ambient.push((ih.clone(), quote! { TypeCheck<#match_as_type_path> }));
        }

        for ob in user_obligs {
            let p1 = subst_param(&ob.pred, &scrut_str, &ctor_app, Some(&dom_has_elim));
            let p2 = subst_idents(&p1, &derived);
            restored_where.push(Oblig { pred: p2 });
        }
        let restored_where = dedup_obligs(restored_where);

        let input_assigns: Vec<(Ident, TokenStream)> = full_telescope
            .iter()
            .map(|(n, _)| {
                if *n == scrut_param {
                    (n.clone(), ctor_app.clone())
                } else if let Some((_, expr)) = derived.iter().find(|(d, _)| *d == n.to_string()) {
                    (n.clone(), expr.clone())
                } else {
                    (n.clone(), quote! { #n })
                }
            })
            .collect();

        let arm_body = match &arm.body {
            Body::Impossible(_) => ArmBody::Impossible,
            other => {
                let arm_ret = {
                    let r1 = subst_param(ret_bound, &scrut_str, &ctor_app, Some(&dom_has_elim));
                    subst_idents(&r1, &derived)
                };
                let mut arm_arg_idents: Vec<Ident> =
                    arm_captures.iter().map(|c| c.name.clone()).collect();
                arm_arg_idents.extend(typed.iter().map(|(n, _)| n.clone()));
                arm_arg_idents.extend(ih_names.iter().cloned());
                match_ctx.hole_enclosing =
                    carrier_in_path(&match_ctx.mod_path, &arm_struct_name, lifetimes, &arm_arg_idents);
                match_ctx.hole_enclosing_obligs = Vec::new();
                let lowered = lower_body(other, lifetimes, &arm_ambient, &arm_ret, &mut match_ctx)?;
                let mut body_obligs = lowered.obligs;
                for ob in collect_calls(ret_bound, &full_telescope) {
                    if !token_occurs(&scrut_str, &ob.pred) {
                        let p1 = subst_idents(&ob.pred, &derived);
                        body_obligs.push(Oblig { pred: p1 });
                    }
                }
                ArmBody::Compute {
                    rhs_span: arm.rhs_span,
                    expr: lowered.expr,
                    obligs: dedup_obligs(body_obligs),
                }
            }
        };

        arms.push(ArmSpec {
            span: arm.span,
            ctor_name,
            arm_struct_name,
            first_for_ctor,
            arm_captures,
            fields: typed,
            matcher_fields,
            ih_names,
            input_assigns,
            restored_where,
            body: arm_body,
        });
    }

    let mut matcher_args: Vec<TokenStream> = life_names(lifetimes);
    matcher_args.extend(captures.iter().map(|c| {
        let n = &c.name;
        quote! { #n }
    }));

    let spec = MatchCaptureSpec {
        mod_name,
        span: m.span,
        dom_path,
        dom_params,
        dom_indices,
        input_telescope,
        self_input_bounds,
        input_plain_preds,
        captures,
        ret,
        arms,
        scrut_atb_check,
        child_mods: match_ctx.child_mods,
    };

    let delegation = MatchDelegation {
        scrut_expr,
        dom_has_elim,
        matcher_args,
        obligs: scrut_obligs,
    };

    Ok((spec, delegation))
}

/// Build the definition-time scrutinee ATB check for a variable scrutinee with
/// explicit `Idx [: Bound] = Expr` bindings.
fn build_scrut_atb_check(
    m: &Match,
    st: &ScrutType,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    scrut_id: &Ident,
    sig_obligs: &[Oblig],
) -> ScrutAtbCheck {
    let mut param_scan = TokenStream::new();
    for p in &st.params {
        param_scan.extend(p.clone());
    }
    for a in &st.atbs {
        param_scan.extend(a.value.clone());
    }
    let assert_caps = capture_closure(&param_scan, ambient);
    let scrut_s = Ident::new("__S", m.span);
    let stripped_ty = strip_scrut_atb_bounds(st);
    let mut assert_pairs = assert_caps.clone();
    assert_pairs.push((scrut_s, stripped_ty));

    let mut check_call_args: Vec<TokenStream> = life_names(lifetimes);
    check_call_args.extend(assert_caps.iter().map(|(n, _)| quote! { #n }));
    check_call_args.push(quote! { #scrut_id });

    ScrutAtbCheck {
        assert_telescope: Telescope::from_pairs(lifetimes.to_vec(), &assert_pairs),
        check_telescope: Telescope::from_pairs(lifetimes.to_vec(), ambient),
        check_where: sig_obligs.to_vec(),
        check_call_args,
    }
}

/// Unify a refined scrutinee's index equalities (such as `N = TNat::Succ<K>`)
/// with a same-block `zenum` constructor's declared return index (such as
/// `N = TNat::Succ<Tail::N>`) to derive capture equalities (`K -> Tail::N`).
fn derive_captures_from_indices(
    dom_name: &str,
    ctor_name: &str,
    arm_fields: &[(Ident, TokenStream)],
    scrut_atbs: &[(String, TokenStream)],
    captures: &[TypeParam],
    scrut_str: &str,
    domain_table: &crate::ir::DomainIndexTable,
) -> Vec<(String, TokenStream)> {
    if scrut_atbs.is_empty() {
        return Vec::new();
    }
    let Some(dom) = domain_table.domain(dom_name) else {
        return Vec::new();
    };
    let Some(ctor) = dom.ctor(ctor_name) else {
        return Vec::new();
    };
    if arm_fields.len() != ctor.fields.len() {
        return Vec::new();
    }
    let field_map: Vec<(String, TokenStream)> = ctor
        .fields
        .iter()
        .zip(arm_fields.iter())
        .map(|(decl, (given, _))| (decl.clone(), quote! { #given }))
        .collect();

    let mut derived: Vec<(String, TokenStream)> = Vec::new();
    for (idx_name, scrut_val) in scrut_atbs {
        if token_occurs(scrut_str, scrut_val) {
            continue;
        }
        let Some((_, ctor_idx)) = ctor.ret_indices.iter().find(|(n, _)| n == idx_name) else {
            continue;
        };
        let ctor_idx_renamed = subst_idents(ctor_idx, &field_map);
        unify_exprs(scrut_val, &ctor_idx_renamed, captures, &mut derived);
    }
    derived
}

/// Structurally unify `pattern` (from the scrutinee's refined index) against
/// `target` (from the constructor's return index), binding captures in
/// `captures`.
fn unify_exprs(
    pattern: &TokenStream,
    target: &TokenStream,
    captures: &[TypeParam],
    out: &mut Vec<(String, TokenStream)>,
) {
    if let Some(id) = single_ident(pattern) {
        let s = id.to_string();
        if captures.iter().any(|c| c.name == id)
            && !token_occurs(&s, target)
            && !out.iter().any(|(k, _)| *k == s)
        {
            out.push((s, target.clone()));
        }
        return;
    }
    let Some((ph, pa)) = split_head_args(pattern) else {
        return;
    };
    let Some((th, ta)) = split_head_args(target) else {
        return;
    };
    if ph == th && pa.len() == ta.len() && !pa.is_empty() {
        for (a, b) in pa.iter().zip(ta.iter()) {
            unify_exprs(a, b, captures, out);
        }
    }
}

/// Split `Path<Arg0, Arg1, ...>` into `(final_path_segment, args)`.
fn split_head_args(ts: &TokenStream) -> Option<(String, Vec<TokenStream>)> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let angle_start = trailing_angle_start(&toks)?;
    if angle_start == toks.len() {
        return None;
    }
    let (segs, consumed) = leading_path(&toks[..angle_start])?;
    if consumed != angle_start {
        return None;
    }
    let inner: TokenStream = toks[angle_start + 1..toks.len() - 1]
        .iter()
        .cloned()
        .collect();
    let head = segs.last()?.to_string();
    Some((head, split_commas(&inner)))
}
