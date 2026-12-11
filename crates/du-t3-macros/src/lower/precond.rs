//! Precondition extraction and `Self::` selfification: converts parameter
//! bounds and return bounds into `Self::`-qualified form, collects B4
//! parameter-bound call obligations, and extracts return-bound
//! `Callee::Call<...>` calls for `CanCall` supertraits.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use crate::analyze::{
    Oblig, collect_calls, dedup_obligs, is_type_bound, qual_trait_of_bound, rewrite_direct_calls,
    subst_param,
};
use crate::ir::{Precond, RetSpec};
use crate::tokens::{app, path_ts};

/// One entry in a selfification map: `(param_name, replacement, optional_qual_trait)`.
pub type SelfMap = Vec<(String, TokenStream, Option<TokenStream>)>;

/// Build a selfification map mapping each parameter `Name` to `Self::Name`,
/// qualifying `Name::Assoc` via the parameter's stripped trait bound.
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
        cur = subst_param(&cur, name, repl, qual.as_ref());
    }
    cur
}

/// Selfify every parameter's bound in `params` for `pub trait Input`.
///
/// A parameter bound that mentions a `Callee::Call<...>` is omitted on the
/// 0-generic `Input` trait itself (leaving `type H;`) while staying enforced
/// in full on `App`, `Interface::Apply`, `CanCall`, `Call`, and match arms.
pub fn selfify_param_bounds(
    params: &[(Ident, TokenStream)],
    map: &SelfMap,
) -> Vec<Option<TokenStream>> {
    params
        .iter()
        .map(|(_, b)| {
            if b.is_empty() || !collect_calls(b, params).is_empty() {
                None
            } else {
                Some(apply_self_map(b, map))
            }
        })
        .collect()
}

/// Collect B4 input-parameter bound calls and user `where` obligations.
pub fn input_preds(params: &[(Ident, TokenStream)], user_obligs: &[Oblig]) -> Vec<Oblig> {
    let mut plain: Vec<Oblig> = Vec::new();
    for (_, b) in params {
        if !b.is_empty() {
            plain.extend(collect_calls(b, params));
        }
    }
    plain.extend(user_obligs.iter().cloned());
    dedup_obligs(plain)
}

/// Extract every direct `Callee::Call<Args...>` from `ret_bound` for `CanCall`
/// supertraits and `Self::`-form `ReturnCheck` / `ArmCheck` obligations.
pub fn extract_ret_spec(ret_bound: &TokenStream, map: &SelfMap) -> RetSpec {
    let returns_type = is_type_bound(ret_bound);
    let self_bound = apply_self_map(ret_bound, map);
    let mut preconds: Vec<Precond> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    let call_bound = rewrite_direct_calls(ret_bound, &mut |callee_segs, raw_args, rw_args| {
        let callee = path_ts(callee_segs);
        let key = call_key(&callee, raw_args);
        if !seen.contains(&key) {
            seen.push(key);
            preconds.push(Precond {
                callee: callee.clone(),
                raw_args: raw_args.to_vec(),
                can_call_args: rw_args.to_vec(),
            });
        }
        let cc = app(quote! { #callee::CanCall }, rw_args);
        quote! { <Self as #cc>::Out }
    });

    let plain_precond_obligs = dedup_obligs(
        preconds
            .iter()
            .map(|p| {
                let c = &p.callee;
                let cc = app(quote! { #c::CanCall }, &p.raw_args);
                Oblig {
                    pred: quote! { (): #cc },
                }
            })
            .collect(),
    );

    let self_precond_obligs = dedup_obligs(
        plain_precond_obligs
            .iter()
            .map(|o| Oblig {
                pred: apply_self_map(&o.pred, map),
            })
            .collect(),
    );

    RetSpec {
        raw_bound: ret_bound.clone(),
        self_bound,
        call_bound,
        preconds,
        self_precond_obligs,
        plain_precond_obligs,
        returns_type,
    }
}

/// Stable structural deduplication key for a direct call site.
fn call_key(callee: &TokenStream, raw_args: &[TokenStream]) -> String {
    let mut s = callee.to_string();
    s.push('<');
    for (i, a) in raw_args.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&a.to_string());
    }
    s.push('>');
    s
}
