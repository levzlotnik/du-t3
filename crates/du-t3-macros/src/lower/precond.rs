//! Precondition extraction and `Self::` selfification: converts parameter
//! bounds and return bounds into `Self::`-qualified form (avoiding `E0223`
//! ambiguous associated types), extracts return-bound calls into `__PreK` pins,
//! and collects B4 parameter-bound call obligations.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::{
    collect_calls, dedup_obligs, qual_trait_of_bound, rewrite_direct_calls, subst_param, Oblig,
};
use crate::convention::names;
use crate::ir::{Precond, RetSpec};
use crate::tokens::{app, path_ts};

/// One entry in a selfification map: `(param_name, replacement, optional_qual_trait)`.
pub type SelfMap = Vec<(String, TokenStream, Option<TokenStream>)>;

/// Build a selfification map mapping each parameter `Name` to `Self::Name`,
/// qualifying `Name::Assoc` via the parameter's stripped trait bound.
/// Handles forward references (e.g. `Self<N = I::N>, I: TFin::AsTrait`).
pub fn named_self_map(params: &[(Ident, TokenStream)]) -> SelfMap {
    let targets: Vec<(String, TokenStream, TokenStream)> = params
        .iter()
        .map(|(n, b)| (n.to_string(), quote! { Self::#n }, b.clone()))
        .collect();
    build_self_map(&targets)
}

/// Build a selfification map mapping each parameter to an arbitrary
/// replacement (e.g. `Self::_0`, `Self::_1`, or a concrete pinned type arg).
pub fn positional_self_map(entries: &[(String, TokenStream, TokenStream)]) -> SelfMap {
    build_self_map(entries)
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
/// A parameter bound that mentions a `Callee::Call<...>` / `Sig::Apply<...>`
/// (such as `H: TypeCheck<IfSuccOr::Call<T, V::N>>`) is omitted on the
/// 0-generic `Input` trait itself (leaving `type H;`) while staying enforced
/// in full on `InputArgs`, `InInput`, `InDomain`, `Carrier`, `CanCall`,
/// `Call`, and every match arm `Arm*`; this keeps `Input` / `ImplCompute` /
/// `Domain` free of non-`Self` supertrait `where` predicates that rustc does
/// not elaborate onto subtraits.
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
///
/// Both ride on `InputArgs`, `InInput`, `InDomain`, `Carrier`, `CanCall`,
/// `Call`, and the `impl`s in plain form; `Input` / `ImplCompute` / `Domain`
/// stay free of `Self::Param` trait-head predicates (avoiding `E0275` cycles
/// and non-elaborated supertrait bounds).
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

/// Extract every direct `Callee::Call<Args...>` from `ret_bound` into ordered
/// `__PreK` preconditions, producing both the `Self::`-form `ImplCompute` /
/// `Domain` return bound and the `CanCall::Out` return bound.
pub fn extract_ret_spec(ret_bound: &TokenStream, map: &SelfMap) -> RetSpec {
    struct Entry {
        key: String,
        name: Ident,
        callee: TokenStream,
        raw_args: Vec<TokenStream>,
        self_bundle: TokenStream,
        plain_bundle: TokenStream,
        can_call_args: Vec<TokenStream>,
        assign_bundle: TokenStream,
    }

    let mut entries: Vec<Entry> = Vec::new();

    let self_raw = rewrite_direct_calls(ret_bound, &mut |callee_segs, raw_args, rw_args| {
        let callee = path_ts(callee_segs);
        let key = call_key(&callee, raw_args);
        if let Some(existing) = entries.iter().find(|e| e.key == key) {
            let name = &existing.name;
            return quote! { <Self::#name as #callee::Domain>::Out };
        }
        let idx = entries.len();
        let name = format_ident!("{}{}", names::PRE_PREFIX, idx, span = Span::call_site());
        let self_args: Vec<TokenStream> = rw_args.iter().map(|a| apply_self_map(a, map)).collect();
        let self_bundle = app(quote! { #callee::InputArgs }, &self_args);
        let assign_bundle = app(quote! { #callee::InputArgs }, raw_args);
        entries.push(Entry {
            key,
            name: name.clone(),
            callee: callee.clone(),
            raw_args: raw_args.to_vec(),
            self_bundle,
            plain_bundle: TokenStream::new(),
            can_call_args: Vec::new(),
            assign_bundle,
        });
        quote! { <Self::#name as #callee::Domain>::Out }
    });
    let self_bound = apply_self_map(&self_raw, map);

    if entries.is_empty() {
        return RetSpec {
            self_bound,
            call_bound: ret_bound.clone(),
            preconds: Vec::new(),
        };
    }

    let _ = rewrite_direct_calls(ret_bound, &mut |callee_segs, raw_args, rw_args| {
        let callee = path_ts(callee_segs);
        let key = call_key(&callee, raw_args);
        let bundle = app(quote! { #callee::InputArgs }, rw_args);
        if let Some(entry) = entries.iter_mut().find(|e| e.key == key) {
            if entry.plain_bundle.is_empty() {
                entry.plain_bundle = bundle.clone();
            }
        }
        quote! { <#bundle as #callee::Domain>::Out }
    });

    let call_bound = rewrite_direct_calls(ret_bound, &mut |callee_segs, raw_args, rw_args| {
        let callee = path_ts(callee_segs);
        let key = call_key(&callee, raw_args);
        if let Some(entry) = entries.iter_mut().find(|e| e.key == key) {
            if entry.can_call_args.is_empty() {
                entry.can_call_args = rw_args.to_vec();
            }
        }
        let cc = app(quote! { #callee::CanCall }, rw_args);
        quote! { <Self as #cc>::Out }
    });

    let preconds = entries
        .into_iter()
        .map(|e| Precond {
            name: e.name,
            callee: e.callee,
            raw_args: e.raw_args,
            can_call_args: e.can_call_args,
            self_bundle: e.self_bundle,
            plain_bundle: e.plain_bundle,
            assign_bundle: e.assign_bundle,
        })
        .collect();

    RetSpec {
        self_bound,
        call_bound,
        preconds,
    }
}

/// Stable structural deduplication key for a direct call site.
fn call_key(callee: &TokenStream, raw_args: &[TokenStream]) -> String {
    let args_str: Vec<String> = raw_args.iter().map(|a| a.to_string()).collect();
    format!("{}({})", callee, args_str.join(","))
}
