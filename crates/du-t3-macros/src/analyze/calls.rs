//! Call-site scanning: one bottom-up walk over a token stream finds every
//! `Path::Call<Args...>` and `Path::Apply<Args...>`, from which the callee
//! obligations and the arguments of recursive self-calls are derived.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::telescope::is_type_arg;
use crate::convention::names;
use crate::tokens::{app, path_ts, split_commas};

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

/// One syntactic call site: a `Path::Call<...>` or `Path::Apply<...>`.
struct CallSite {
    /// The full path segments, ending in `Call` or `Apply`.
    segs: Vec<Ident>,
    /// Whether the final segment is `Apply` (rather than `Call`).
    is_apply: bool,
    /// The tokens inside the angle brackets.
    inner: TokenStream,
}

/// Walk `ts` bottom-up (inner calls first), invoking `visit` for every
/// `Path::Call<...>` / `Path::Apply<...>` occurrence.
fn scan_call_sites(ts: &TokenStream, visit: &mut impl FnMut(CallSite)) {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Group(g) => {
                scan_call_sites(&g.stream(), visit);
                i += 1;
            }
            TokenTree::Ident(first) => {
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
                let is_apply = segs.len() >= 2 && segs.last().is_some_and(|s| s == names::APPLY);
                if (is_call || is_apply)
                    && end < toks.len()
                    && matches!(&toks[end], TokenTree::Punct(p) if p.as_char() == '<')
                {
                    let mut depth = 1usize;
                    let mut j = end + 1;
                    while j < toks.len() && depth > 0 {
                        match &toks[j] {
                            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
                            TokenTree::Punct(p) if p.as_char() == '>' => depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    if depth == 0 {
                        let inner: TokenStream =
                            toks[end + 1..j - 1].to_vec().into_iter().collect();
                        scan_call_sites(&inner, visit);
                        visit(CallSite {
                            segs,
                            is_apply,
                            inner,
                        });
                        i = j;
                        continue;
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
}

/// Collect every `Path::Call<Args...>` and `Path::Apply<TArgs..., F,
/// TermArgs...>` obligation bottom-up (inner calls first) under the
/// `Body: Eval<AllArgs...>` ABI.
pub fn collect_calls(ts: &TokenStream, scope: &[(Ident, TokenStream)]) -> Vec<Oblig> {
    let mut out = Vec::new();
    scan_call_sites(ts, &mut |site| {
        let args = split_commas(&site.inner);
        let callee = path_ts(&site.segs[..site.segs.len() - 1]);
        if !site.is_apply {
            let ev = app(quote! { #callee::Eval }, &args);
            out.push(Oblig {
                pred: quote! { #callee::Body: #ev },
            });
            return;
        }
        let mut targs: Vec<TokenStream> = Vec::new();
        let mut f_arg: Option<TokenStream> = None;
        let mut term_args: Vec<TokenStream> = Vec::new();
        for a in &args {
            if f_arg.is_none() {
                if is_type_arg(a, scope) {
                    targs.push(a.clone());
                } else {
                    f_arg = Some(a.clone());
                }
            } else {
                term_args.push(a.clone());
            }
        }
        if let Some(f) = f_arg {
            let ev_args: Vec<TokenStream> = targs
                .iter()
                .cloned()
                .chain(term_args.iter().cloned())
                .collect();
            let ev = app(quote! { #callee::Eval }, &ev_args);
            out.push(Oblig {
                pred: quote! { #f: #ev },
            });
        }
    });
    dedup_obligs(out)
}

/// Collect the argument lists of every recursive self-call
/// `SelfName::Call<Args...>` (or unqualified `Call<Args...>`) appearing inside
/// `ts`, bottom-up.
pub fn collect_self_call_args(ts: &TokenStream, self_name: &str) -> Vec<Vec<TokenStream>> {
    let mut out = Vec::new();
    scan_call_sites(ts, &mut |site| {
        let is_self_call = !site.is_apply
            && site.segs.len() >= 2
            && site.segs[site.segs.len() - 2] == self_name;
        if is_self_call {
            out.push(split_commas(&site.inner));
        }
    });
    out
}
