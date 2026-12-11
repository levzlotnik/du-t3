//! Call-site scanning: structural bottom-up walks over token streams find every
//! `Path::Call<Args...>`, emitting uniform `(): Callee::CanCall<Args...>`
//! obligations and rewriting direct calls for return-bound preconditions.

use proc_macro2::{Group, Ident, TokenStream, TokenTree};
use quote::quote;

use crate::convention::names;
use crate::tokens::{angle_end, app, path_ts, split_commas};

/// A pre-rendered `where`-clause obligation predicate.
#[derive(Clone)]
pub struct Oblig {
    /// The rendered trait-bound predicate.
    pub pred: TokenStream,
}

/// Deduplicate obligations while preserving first-seen order.
pub fn dedup_obligs(obligs: Vec<Oblig>) -> Vec<Oblig> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for o in obligs {
        let key = o.pred.to_string();
        if !seen.contains(&key) {
            seen.push(key);
            out.push(o);
        }
    }
    out
}

/// One syntactic call site: a `Path::Call<...>`.
struct CallSite {
    /// The full path segments, ending in `Call`.
    segs: Vec<Ident>,
    /// The tokens inside the angle brackets.
    inner: TokenStream,
}

/// If `toks[i..]` starts with `Path::Call<...>`, return
/// `(segs, inner_stream, end_index)`.
fn match_call_site(toks: &[TokenTree], i: usize) -> Option<(Vec<Ident>, TokenStream, usize)> {
    let TokenTree::Ident(first) = &toks[i] else {
        return None;
    };
    let mut segs: Vec<Ident> = vec![first.clone()];
    let mut end = i + 1;
    while end + 2 < toks.len()
        && matches!(&toks[end], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[end + 1], TokenTree::Punct(p) if p.as_char() == ':')
    {
        if let TokenTree::Ident(next_id) = &toks[end + 2] {
            segs.push(next_id.clone());
            end += 3;
        } else {
            break;
        }
    }
    let is_call = segs.len() >= 2 && segs.last().is_some_and(|s| s == names::CALL);
    if !is_call {
        return None;
    }
    let close = angle_end(toks, end)?;
    let inner: TokenStream = toks[end + 1..close - 1].to_vec().into_iter().collect();
    Some((segs, inner, close))
}

/// Walk `ts` bottom-up (inner calls first), invoking `visit` for every
/// `Path::Call<...>` occurrence.
fn scan_call_sites(ts: &TokenStream, visit: &mut impl FnMut(CallSite)) {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        if let Some((segs, inner, close)) = match_call_site(&toks, i) {
            scan_call_sites(&inner, visit);
            visit(CallSite { segs, inner });
            i = close;
            continue;
        }
        if let TokenTree::Group(g) = &toks[i] {
            scan_call_sites(&g.stream(), visit);
        }
        i += 1;
    }
}

/// Structurally rewrite every `Path::Call<Args...>` in `ts` bottom-up (inner
/// calls first), passing `(callee_path_segs, raw_args, rewritten_args)` to
/// `on_call` and replacing the call with the token stream `on_call` returns.
pub fn rewrite_direct_calls<F>(ts: &TokenStream, on_call: &mut F) -> TokenStream
where
    F: FnMut(&[Ident], &[TokenStream], &[TokenStream]) -> TokenStream,
{
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let Some((segs, inner, close)) = match_call_site(&toks, i) {
            let raw_args = split_commas(&inner);
            let rw_args: Vec<TokenStream> = raw_args
                .iter()
                .map(|a| rewrite_direct_calls(a, on_call))
                .collect();
            let replacement = on_call(&segs[..segs.len() - 1], &raw_args, &rw_args);
            out.extend(replacement);
            i = close;
            continue;
        }
        match &toks[i] {
            TokenTree::Group(g) => {
                let inner_rw = rewrite_direct_calls(&g.stream(), on_call);
                let mut ng = Group::new(g.delimiter(), inner_rw);
                ng.set_span(g.span());
                out.push(TokenTree::Group(ng));
            }
            t => out.push(t.clone()),
        }
        i += 1;
    }
    out.into_iter().collect()
}

/// Collect every `Path::Call<Args...>` obligation bottom-up (inner calls
/// first) under the uniform `(): Callee::CanCall<Args...>` ABI (shared by
/// standalone `zfn`, associated `zfn`, and `decl zfn`).
pub fn collect_calls(ts: &TokenStream, _scope: &[(Ident, TokenStream)]) -> Vec<Oblig> {
    let mut out = Vec::new();
    scan_call_sites(ts, &mut |site| {
        let args = split_commas(&site.inner);
        let callee = path_ts(&site.segs[..site.segs.len() - 1]);
        let can_call = app(quote! { #callee::CanCall }, &args);
        out.push(Oblig {
            pred: quote! { (): #can_call },
        });
    });
    dedup_obligs(out)
}

/// Collect the argument lists of every recursive self-call
/// `SelfName::Call<Args...>` (or `__fn::Call<Args...>`) appearing inside `ts`,
/// bottom-up.
pub fn collect_self_call_args(ts: &TokenStream, self_name: &str) -> Vec<Vec<TokenStream>> {
    let mut out = Vec::new();
    scan_call_sites(ts, &mut |site| {
        let is_self_call = site.segs.len() >= 2
            && (site.segs[site.segs.len() - 2] == self_name
                || site.segs[site.segs.len() - 2] == names::FN_ALIAS);
        if is_self_call {
            out.push(split_commas(&site.inner));
        }
    });
    out
}
