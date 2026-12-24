//! Return specifications, negative-polarity (`__LocalEval`) index predicates,
//! canonical/value return bounds, and `Self::` selfification maps.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::analyze::cancall::lower_cancall_expr;
use crate::analyze::{
    BoundMode, Oblig, dedup_obligs, index_uses_def_eq, parse_of_type, parse_value_bound,
    qual_trait_of_bound, subst_param_with_indices, translate_bound,
};
use crate::convention::names as abi;
use crate::ir::{DomainIndexTable, RetIndex, RetKind, RetSpec, ValueRetInfo};
use crate::tokens::{app, path_ts, single_ident, split_top_level};

/// One entry in a selfification map: `(param_name, replacement, optional_qual_trait)`.
pub type SelfMap = Vec<(String, TokenStream, Option<TokenStream>)>;

/// Build a selfification map mapping each parameter `Name` to `Self::Name`,
/// qualifying `Name::Assoc` via the parameter's base trait (`Dom::Intro<...>`).
pub fn named_self_map(params: &[(Ident, TokenStream)]) -> SelfMap {
    let targets: Vec<(String, TokenStream, TokenStream)> = params
        .iter()
        .map(|(n, b)| (n.to_string(), quote! { Self::#n }, b.clone()))
        .collect();
    build_self_map(&targets)
}

/// Two-pass self-map builder so forward references between parameter bounds
/// resolve cleanly.
fn build_self_map(entries: &[(String, TokenStream, TokenStream)]) -> SelfMap {
    let base: SelfMap = entries
        .iter()
        .map(|(name, repl, _)| (name.clone(), repl.clone(), None))
        .collect();
    entries
        .iter()
        .map(|(name, repl, bound)| {
            let qual = qual_trait_of_bound(bound).map(|q| apply_self_map(&q, &base));
            (name.clone(), repl.clone(), qual)
        })
        .collect()
}

/// Rewrite a token stream using `map`, turning `Param::Assoc` into
/// `<Repl as QualTrait>::Assoc` and bare `Param` into `Repl`.
pub fn apply_self_map(ts: &TokenStream, map: &SelfMap) -> TokenStream {
    let mut cur = ts.clone();
    for (name, repl, qual) in map {
        cur = subst_param_with_indices(&cur, name, repl, qual.as_ref(), &[]);
    }
    cur
}

/// Selfify every parameter's bound in `params` for `pub trait Input`.
/// Parameters in `canon_names` (the scrutinee and captures appearing in
/// positional domain arguments of the return bound) stay in `Value` color;
/// index-derived captures stay in `Expr` color (`Tail::N` may be an `Expr`).
pub fn selfify_param_bounds(
    params: &[(Ident, TokenStream)],
    map: &SelfMap,
    canon_names: &[Ident],
    table: Option<&DomainIndexTable>,
) -> Vec<Option<TokenStream>> {
    params
        .iter()
        .map(|(n, b)| {
            if b.is_empty() {
                None
            } else {
                let sb = apply_self_map(b, map);
                let mode = if canon_names.iter().any(|c| c == n) {
                    BoundMode::Canonical
                } else {
                    BoundMode::RawValue
                };
                Some(translate_bound(&sb, mode, table))
            }
        })
        .collect()
}

/// Parse a `zfn` or arm return bound verbatim against the same-block
/// `DomainIndexTable` (zero `Eval` wrapping or nested-call rewriting).
pub fn parse_ret_spec(ret: &TokenStream, table: &DomainIndexTable) -> RetSpec {
    if let Some(vp) = parse_value_bound(ret) {
        let last = vp.dom_segs.last().map(|i| i.to_string()).unwrap_or_default();
        let local = table.domain(&last);
        let mut indices = Vec::new();
        if let Some(info) = local {
            if !info.indices.is_empty() {
                for p in &info.indices {
                    if let Some(arg) = vp.indices.iter().find(|a| a.name == p.name) {
                        let uses_def_eq = index_uses_def_eq(&vp, arg, Some(table));
                        indices.push(RetIndex {
                            name: p.name.clone(),
                            value: arg.value.clone(),
                            bound: p.bound.clone(),
                            uses_def_eq,
                        });
                    }
                }
            }
        }
        if indices.is_empty() {
            for a in &vp.indices {
                let bound = a.explicit_bound.clone().or_else(|| {
                    local.and_then(|info| {
                        info.indices
                            .iter()
                            .find(|p| p.name == a.name)
                            .and_then(|p| p.bound.clone())
                    })
                });
                let uses_def_eq = index_uses_def_eq(&vp, a, Some(table));
                indices.push(RetIndex {
                    name: a.name.clone(),
                    value: a.value.clone(),
                    bound,
                    uses_def_eq,
                });
            }
        }
        let is_indexed = !indices.is_empty() || local.is_some_and(|d| !d.indices.is_empty());
        let mut as_type_args = vp.positional.clone();
        for idx in &indices {
            as_type_args.push(idx.value.clone());
        }
        return RetSpec {
            kind: RetKind::Value(ValueRetInfo {
                dom_segs: vp.dom_segs,
                dom_path: vp.dom_path,
                positional: vp.positional,
                indices,
                as_type_args,
                is_indexed,
            }),
            is_has_eval: false,
        };
    }
    for c in split_top_level(ret, '+') {
        if let Some(tc) = parse_of_type(&c) {
            return RetSpec {
                kind: RetKind::OfType(tc),
                is_has_eval: false,
            };
        }
    }
    if single_ident(ret).is_some_and(|id| id == abi::TYPE) {
        return RetSpec {
            kind: RetKind::Type,
            is_has_eval: false,
        };
    }
    RetSpec {
        kind: RetKind::Other,
        is_has_eval: single_ident(ret).is_some_and(|id| id == abi::HAS_EVAL),
    }
}

/// Collect `{Fn}__CanCall` obligations (under `Dtt::Evaluator`) from any
/// `Dom::Value<..., Idx = Expr>` conjuncts inside a parameter or field bound.
pub fn index_preds_for_bound(
    bound: &TokenStream,
    ambient: &[(Ident, TokenStream)],
    in_canon_scope: bool,
    current_dom: Option<&Ident>,
    table: &DomainIndexTable,
) -> Vec<Oblig> {
    let eval_subj = quote! { Dtt::Evaluator };
    let mut ccs = Vec::new();
    for c in split_top_level(bound, '+') {
        let Some(vp) = parse_value_bound(&c) else {
            continue;
        };
        for idx in &vp.indices {
            if !index_uses_def_eq(&vp, idx, Some(table)) {
                continue;
            }
            let _ = lower_cancall_expr(
                &idx.value,
                &eval_subj,
                in_canon_scope,
                ambient,
                current_dom,
                table,
                &mut ccs,
            );
        }
    }
    dedup_obligs(
        ccs.into_iter()
            .map(|cc| Oblig {
                pred: quote! { Dtt::Evaluator: #cc },
            })
            .collect(),
    )
}

/// Build `Dtt::Evaluator: {Fn}__CanCall<...>` `where` predicates for the return
/// index expressions of a `ValueRetInfo` (bottom-up for nested calls).
pub fn index_where_preds(
    info: &ValueRetInfo,
    ambient: &[(Ident, TokenStream)],
    in_canon_scope: bool,
    current_dom: Option<&Ident>,
    table: &DomainIndexTable,
) -> Vec<Oblig> {
    let eval_subj = quote! { Dtt::Evaluator };
    let mut ccs = Vec::new();
    for idx in &info.indices {
        if !idx.uses_def_eq {
            continue;
        }
        let _ = lower_cancall_expr(
            &idx.value,
            &eval_subj,
            in_canon_scope,
            ambient,
            current_dom,
            table,
            &mut ccs,
        );
    }
    dedup_obligs(
        ccs.into_iter()
            .map(|cc| Oblig {
                pred: quote! { Dtt::Evaluator: #cc },
            })
            .collect(),
    )
}

/// Build the canonical target bound for `type __Dtt_*_Out: ...;` on a `__CanCall`
/// trait, rewriting return-index `zfn` calls to `__LocalEval<Self, ...>` and
/// pushing their `__CanCall` supertraits into `out_cancalls`.
#[allow(clippy::too_many_arguments)]
pub fn ret_canon_bound_for_cancall(
    ret: &RetSpec,
    out_self_proj: &TokenStream,
    ambient: &[(Ident, TokenStream)],
    current_dom: Option<&Ident>,
    table: &DomainIndexTable,
    out_cancalls: &mut Vec<TokenStream>,
) -> TokenStream {
    let self_subj = quote! { Self };
    match &ret.kind {
        RetKind::Value(info) => {
            let mut segs = info.dom_segs.clone();
            segs.push(Ident::new(abi::VALUE, Span::call_site()));
            let mut args = info.positional.clone();
            for idx in &info.indices {
                let n = &idx.name;
                if idx.uses_def_eq {
                    let lowered = lower_cancall_expr(
                        &idx.value,
                        &self_subj,
                        true,
                        ambient,
                        current_dom,
                        table,
                        out_cancalls,
                    );
                    args.push(quote! { #n: IsDefEq<#lowered> });
                } else {
                    let v = &idx.value;
                    args.push(quote! { #n = #v });
                }
            }
            app(path_ts(&segs), &args)
        }
        RetKind::OfType(t) => {
            let _ = lower_cancall_expr(
                t,
                &self_subj,
                true,
                ambient,
                current_dom,
                table,
                out_cancalls,
            );
            quote! { OfType<#t> + HasEval<__NF = #out_self_proj> }
        }
        RetKind::Type => TokenStream::new(),
        RetKind::Other => quote! { HasEval },
    }
}

/// Build the raw `Dom::Expr<...>` bound for `_ReturnCheck::_Ret` (using the
/// flipped `__NF: Dom::Value<..., Idx: IsDefEq<...>>` form).
pub fn raw_bound_for_ret(info: &ValueRetInfo) -> TokenStream {
    let mut segs = info.dom_segs.clone();
    segs.push(Ident::new(abi::DOMAIN_EXPR, Span::call_site()));
    let has_def_eq = info.indices.iter().any(|idx| idx.uses_def_eq);
    if has_def_eq {
        let mut val_args = info.positional.clone();
        let mut canon_args = info.positional.clone();
        for idx in &info.indices {
            let n = &idx.name;
            let v = &idx.value;
            if idx.uses_def_eq {
                canon_args.push(quote! { #n: IsDefEq<#v> });
            } else {
                val_args.push(quote! { #n = #v });
            }
        }
        let mut csegs = info.dom_segs.clone();
        csegs.push(Ident::new(abi::VALUE, Span::call_site()));
        let canon = app(path_ts(&csegs), &canon_args);
        val_args.push(quote! { __NF: #canon });
        app(path_ts(&segs), &val_args)
    } else {
        let mut args = info.positional.clone();
        for idx in &info.indices {
            let n = &idx.name;
            let v = &idx.value;
            args.push(quote! { #n = #v });
        }
        app(path_ts(&segs), &args)
    }
}
