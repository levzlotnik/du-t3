//! Match scrutinee ATB checking and same-block constructor index unification.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{format_ident, quote};

use crate::analyze::cancall::lower_cancall_expr;
use crate::analyze::{
    BoundMode, Oblig, ScrutAtb, ScrutType, bound_implies_has_eval, capture_closure, dedup_obligs,
    strip_scrut_atb_bounds, subst_idents, token_occurs, translate_bound,
};
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::ir::{DomainIndexTable, MatchAsTypeNf, RetKind, ScrutAtbCheck, Telescope, TypeParam};
use crate::lower::Amb;
use crate::lower::ret::{index_preds_for_bound, parse_ret_spec};
use crate::syntax::{LifetimeParam, Match};
use crate::tokens::{angle_end, app, is_lifetime, leading_path, single_ident, split_commas, trailing_angle_start};

/// Build the definition-time scrutinee ATB check for a variable scrutinee with
/// explicit `Idx [: Bound] = Expr` bindings.
pub(crate) fn build_scrut_atb_check(
    m: &Match,
    st: &ScrutType,
    lifetimes: &[LifetimeParam],
    ambient: &[Amb],
    scrut_id: &Ident,
    current_dom: Option<&Ident>,
    table: &DomainIndexTable,
) -> ScrutAtbCheck {
    let amb_pairs = Amb::as_pairs(ambient);
    let mut param_scan = TokenStream::new();
    for p in &st.params {
        param_scan.extend(p.clone());
    }
    for a in &st.atbs {
        param_scan.extend(a.value.clone());
    }
    let assert_caps = capture_closure(&param_scan, &amb_pairs);
    let assert_caps_tr: Vec<(Ident, TokenStream)> = assert_caps
        .iter()
        .map(|(n, b)| (n.clone(), translate_bound(b, BoundMode::Canonical, Some(table))))
        .collect();
    let scrut_s = Ident::new("__S", m.span);
    let stripped_ty = strip_scrut_atb_bounds(st, Some(table));
    let mut assert_pairs = assert_caps_tr;
    assert_pairs.push((scrut_s, stripped_ty));

    let check_pairs: Vec<(Ident, TokenStream)> = amb_pairs
        .iter()
        .map(|(n, b)| (n.clone(), translate_bound(b, BoundMode::Canonical, Some(table))))
        .collect();

    let eval_subj = quote! { Dtt::Evaluator };
    let mut check_where: Vec<Oblig> = Vec::new();
    for a in ambient {
        if a.is_let {
            if let Some(c) = &a.canon {
                let n = &a.name;
                check_where.push(Oblig {
                    pred: quote! { #n: HasEval<__NF: #c> },
                });
            }
        }
        check_where.extend(index_preds_for_bound(
            &a.bound,
            &amb_pairs,
            false,
            current_dom,
            table,
        ));
    }
    for a in &st.atbs {
        let v = &a.value;
        let uses_def_eq = match &a.bound {
            Some(b) => bound_implies_has_eval(b),
            None => table
                .domain(&st.dom.last().map(|i| i.to_string()).unwrap_or_default())
                .and_then(|d| d.indices.iter().find(|p| p.name == a.name))
                .and_then(|p| p.bound.as_ref())
                .map_or(true, bound_implies_has_eval),
        };
        if uses_def_eq {
            let mut ccs = Vec::new();
            let _ = lower_cancall_expr(
                v,
                &eval_subj,
                false,
                &amb_pairs,
                current_dom,
                table,
                &mut ccs,
            );
            for cc in ccs {
                check_where.push(Oblig {
                    pred: quote! { Dtt::Evaluator: #cc },
                });
            }
        }
    }

    let mut check_call_args: Vec<TokenStream> = life_names(lifetimes);
    check_call_args.extend(assert_caps.iter().map(|(n, _)| quote! { #n }));
    check_call_args.push(quote! { #scrut_id });

    ScrutAtbCheck {
        assert_telescope: Telescope::from_pairs(lifetimes.to_vec(), &assert_pairs),
        check_telescope: Telescope::from_pairs(lifetimes.to_vec(), &check_pairs),
        check_where: dedup_obligs(check_where),
        check_call_args,
    }
}

/// Unify a refined scrutinee's index equalities (such as `N = TNat::Succ<K>`)
/// with a same-block `zenum` constructor's declared return index (such as
/// `N = TNat::Succ<Tail::N>`), returning `(derived_captures, ctor_indices)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn derive_captures_from_indices(
    dom_name: &str,
    ctor_name: &str,
    arm_fields: &[(Ident, TokenStream)],
    scrut_orig_atbs: &[(String, TokenStream)],
    scrut_explicit_atbs: &[ScrutAtb],
    captures: &[TypeParam],
    scrut_str: &str,
    domain_table: &DomainIndexTable,
) -> (Vec<(String, TokenStream)>, Vec<(String, TokenStream)>) {
    let Some(dom) = domain_table.domain(dom_name) else {
        return (Vec::new(), Vec::new());
    };
    let Some(ctor) = dom.ctor(ctor_name) else {
        return (Vec::new(), Vec::new());
    };
    if arm_fields.len() != ctor.fields.len() {
        return (Vec::new(), Vec::new());
    }
    let field_map: Vec<(String, TokenStream)> = ctor
        .fields
        .iter()
        .zip(arm_fields.iter())
        .map(|(decl, (given, _))| (decl.clone(), quote! { #given }))
        .collect();

    let ctor_indices: Vec<(String, TokenStream)> = ctor
        .ret_indices
        .iter()
        .map(|(n, v)| (n.clone(), subst_idents(v, &field_map)))
        .collect();

    let mut derived: Vec<(String, TokenStream)> = Vec::new();
    let all_atbs: Vec<(String, TokenStream)> = scrut_orig_atbs
        .iter()
        .cloned()
        .chain(
            scrut_explicit_atbs
                .iter()
                .map(|a| (a.name.to_string(), a.value.clone())),
        )
        .collect();
    for (idx_name, scrut_val) in &all_atbs {
        if token_occurs(scrut_str, scrut_val) {
            continue;
        }
        let Some((_, ctor_idx)) = ctor_indices.iter().find(|(n, _)| n == idx_name) else {
            continue;
        };
        unify_exprs(scrut_val, ctor_idx, captures, &mut derived);
    }
    (derived, ctor_indices)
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
    let end = angle_end(&toks, angle_start)?;
    if end != toks.len() {
        return None;
    }
    let inner: TokenStream = toks[angle_start + 1..end - 1].iter().cloned().collect();
    let head = segs.last()?.to_string();
    Some((head, split_commas(&inner)))
}

/// Compute optional real-type `NormalForm` target for `_match_k::MatchAsType`
/// (`impl NormalForm for MatchAsType<...> { type __NF = <RetAsType>; }`).
///
/// Enabled for non-indexed `small` matches whose return bound is either a
/// non-indexed `Dom::Value<PosArgs...>` or a plain `OfType<T>` independent
/// of the scrutinee parameter and lifetimes, with every referenced capture
/// parameter satisfying a `NormalForm`-implying bound.
pub(crate) fn compute_match_as_type_nf(
    ret_bound: &TokenStream,
    scrut_str: &str,
    dom_indices: &[TypeParam],
    dom_param_decls: &[TypeParam],
    captures: &[TypeParam],
    lifetimes: &[LifetimeParam],
    table: &DomainIndexTable,
) -> Option<MatchAsTypeNf> {
    if !dom_indices.is_empty() {
        return None;
    }
    let ret_spec = parse_ret_spec(ret_bound, table);
    let (raw_ty, nf_body) = match ret_spec.kind {
        RetKind::Value(info) if !info.is_indexed => {
            if info.positional.iter().any(is_lifetime) {
                return None;
            }
            let dp = &info.dom_path;
            let raw = app(quote! { #dp::AsType }, &info.positional);
            let eval_args: Vec<TokenStream> = info
                .positional
                .iter()
                .map(|a| quote! { Eval<#a> })
                .collect();
            let nf = app(quote! { #dp::AsType }, &eval_args);
            (raw, nf)
        }
        RetKind::OfType(t) => {
            let toks: Vec<TokenTree> = t.clone().into_iter().collect();
            let is_plain = single_ident(&t).is_some()
                || leading_path(&toks).is_some_and(|(segs, _)| {
                    segs.last()
                        .is_some_and(|s| s == crate::convention::names::AS_TYPE)
                });
            if !is_plain {
                return None;
            }
            (t.clone(), quote! { Eval<#t> })
        }
        _ => return None,
    };

    if token_occurs(scrut_str, &raw_ty) {
        return None;
    }
    let raw_str = raw_ty.to_string();
    if lifetimes
        .iter()
        .any(|lt| raw_str.contains(&format!("'{}", lt.name)))
    {
        return None;
    }

    let mut mat_params: Vec<(Ident, TokenStream)> = Vec::new();
    let mut extra_params: Vec<(Ident, TokenStream)> = Vec::new();
    for p in dom_param_decls {
        if token_occurs(&p.name.to_string(), &raw_ty) {
            let b = p.bound.clone().unwrap_or_default();
            if !bound_implies_has_eval(&b) {
                return None;
            }
            mat_params.push((p.name.clone(), b));
        }
    }
    for c in captures {
        if dom_param_decls.iter().any(|p| p.name == c.name) {
            continue;
        }
        if token_occurs(&c.name.to_string(), &raw_ty) {
            let b = c.bound.clone().unwrap_or_default();
            if !bound_implies_has_eval(&b) {
                return None;
            }
            extra_params.push((c.name.clone(), b.clone()));
            mat_params.push((c.name.clone(), b));
        }
    }

    Some(MatchAsTypeNf {
        extra_params,
        mat_params,
        nf_body,
        raw_ty,
    })
}

/// Resolve domain index declarations `(name, bound)` for `Motive` / `Matcher::Motive`.
///
/// For same-block domains, reads the domain's declared indices from `table`.
/// For external domains, requires an explicit `: Bound` annotation on any ATB
/// binding written on the scrutinee.
pub(crate) fn resolve_dom_indices(
    st: &ScrutType,
    table: &DomainIndexTable,
) -> Result<Vec<TypeParam>, Error> {
    let dom_last = st.dom.last().map(|i| i.to_string()).unwrap_or_default();
    if let Some(info) = table.domain(&dom_last) {
        return Ok(info
            .indices
            .iter()
            .map(|p| TypeParam {
                name: p.name.clone(),
                bound: p
                    .bound
                    .as_ref()
                    .map(|b| translate_bound(b, BoundMode::RawValue, Some(table))),
            })
            .collect());
    }
    if !st.atbs.is_empty() {
        let mut out = Vec::with_capacity(st.atbs.len());
        for a in &st.atbs {
            let Some(bound) = &a.bound else {
                return Err(Error::new(
                    a.name.span(),
                    format!(
                        "du_t3::program!: external indexed-domain match scrutinee `{dom_last}` is missing index bound metadata; write `Idx: Bound = Expr` (for example `{}: TNat::Value = ...`)",
                        a.name
                    ),
                ));
            };
            out.push(TypeParam {
                name: a.name.clone(),
                bound: Some(translate_bound(bound, BoundMode::RawValue, Some(table))),
            });
        }
        return Ok(out);
    }
    Ok(Vec::new())
}

/// Resolve domain uniform parameter declarations for `Motive`: for same-block
/// domains uses the declared params, and for external domains creates fresh
/// synthetic parameter names (`__DomP0`, ...) or reuses matching ambient bounds.
pub(crate) fn resolve_dom_param_decls(
    st: &ScrutType,
    ambient: &[Amb],
    table: &DomainIndexTable,
) -> Vec<TypeParam> {
    let dom_last = st.dom.last().map(|i| i.to_string()).unwrap_or_default();
    if let Some(info) = table.domain(&dom_last) {
        return info
            .params
            .iter()
            .map(|p| TypeParam {
                name: p.name.clone(),
                bound: p
                    .bound
                    .as_ref()
                    .map(|b| translate_bound(b, BoundMode::Canonical, Some(table))),
            })
            .collect();
    }
    let mut out = Vec::new();
    for (idx, p) in st.params.iter().enumerate() {
        if is_lifetime(p) {
            continue;
        }
        if let Some(id) = single_ident(p) {
            if let Some(found) = ambient.iter().find(|a| a.name == id) {
                out.push(TypeParam {
                    name: id,
                    bound: (!found.bound.is_empty())
                        .then(|| translate_bound(&found.bound, BoundMode::Canonical, Some(table))),
                });
                continue;
            }
        }
        out.push(TypeParam {
            name: format_ident!("__DomP{idx}"),
            bound: Some(quote! { Type }),
        });
    }
    out
}
