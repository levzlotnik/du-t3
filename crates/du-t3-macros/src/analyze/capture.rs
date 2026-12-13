//! Capture analysis for `_match_k`, `_block_k`, and `_struct_k` modules: which
//! ambient variables a lowered body mentions, taken to a transitive fixed
//! point through the bounds of already-captured variables.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use crate::syntax::{Arg, Body, LifetimeParam, LitItem, Match, StructLit};
use crate::tokens::{find_groups, GroupMode, Probe};

/// Whether an identifier with `name` occurs anywhere in `ts`.
pub fn token_occurs(name: &str, ts: &TokenStream) -> bool {
    let mut probe = |toks: &[proc_macro2::TokenTree], i: usize| match &toks[i] {
        proc_macro2::TokenTree::Ident(id) if id == name => Probe::Found(()),
        _ => Probe::Next,
    };
    find_groups(ts, GroupMode::All, &mut probe).is_some()
}

/// Whether the lifetime `name` (without its tick) is mentioned as `'name`
/// anywhere in `ts`.
fn lifetime_occurs(name: &str, ts: &TokenStream) -> bool {
    let mut probe = |toks: &[proc_macro2::TokenTree], i: usize| match &toks[i] {
        proc_macro2::TokenTree::Punct(p) if p.as_char() == '\'' => {
            match toks.get(i + 1) {
                Some(proc_macro2::TokenTree::Ident(id)) if id == name => Probe::Found(()),
                _ => Probe::Next,
            }
        }
        _ => Probe::Next,
    };
    find_groups(ts, GroupMode::All, &mut probe).is_some()
}

/// The ambient lifetimes a lowered block or carrier mentions, either directly
/// in `scan` or inside the bounds of an already-captured type variable.
pub fn capture_lifetimes(
    scan: &TokenStream,
    caps: &[(Ident, TokenStream)],
    lifetimes: &[LifetimeParam],
) -> Vec<LifetimeParam> {
    let mut full = scan.clone();
    for (_, bound) in caps {
        full.extend(bound.clone());
    }
    lifetimes
        .iter()
        .filter(|l| lifetime_occurs(&l.name.to_string(), &full))
        .cloned()
        .collect()
}

/// Compute the transitive closure of ambient variables mentioned in `scan`
/// (including variables mentioned inside the bounds of already-captured
/// variables), preserving ambient declaration order.
pub fn capture_closure(
    scan: &TokenStream,
    ambient: &[(Ident, TokenStream)],
) -> Vec<(Ident, TokenStream)> {
    let mut set: Vec<String> = Vec::new();
    for (n, _) in ambient {
        let n_str = n.to_string();
        if token_occurs(&n_str, scan) {
            set.push(n_str);
        }
    }
    loop {
        let mut changed = false;
        for (n, b) in ambient {
            if set.iter().any(|s| s == &n.to_string()) {
                for (m, _) in ambient {
                    let m_str = m.to_string();
                    if !set.iter().any(|x| x == &m_str) && token_occurs(&m_str, b) {
                        set.push(m_str);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    ambient
        .iter()
        .filter(|(n, _)| set.iter().any(|s| s == &n.to_string()))
        .cloned()
        .collect()
}

/// Flatten all tokens referenced inside a `match` (its scrutinee, type, arm
/// patterns, and arm bodies) for capture analysis; `ty` is the resolved
/// scrutinee type.
pub fn scan_match(m: &Match, ty: &TokenStream) -> TokenStream {
    let mut ts = TokenStream::new();
    ts.extend(m.scrut.clone());
    ts.extend(ty.clone());
    scan_match_tail(m, &mut ts);
    ts
}

/// Flatten all tokens inside the arms and type of a `match`, excluding its
/// scrutinee expression (used when lowering an arbitrary scrutinee expression
/// into a fresh `__Scrut` slot so the child match does not needlessly capture
/// variables that only appear in the outer scrutinee expression); `ty` is the
/// resolved scrutinee type.
pub fn scan_match_arms_and_ty(m: &Match, ty: &TokenStream) -> TokenStream {
    let mut ts = TokenStream::new();
    ts.extend(ty.clone());
    scan_match_tail(m, &mut ts);
    ts
}

/// Append the arm patterns and bodies of `m` to `ts`.
fn scan_match_tail(m: &Match, ts: &mut TokenStream) {
    for arm in &m.arms {
        for a in &arm.args {
            match a {
                Arg::Bare { tokens } => ts.extend(tokens.clone()),
                Arg::Typed { name, bound } => {
                    ts.extend(quote! { #name: #bound });
                }
            }
        }
        ts.extend(scan_body(&arm.body));
    }
}

/// Flatten all tokens referenced inside a `Body`.
pub fn scan_body(body: &Body) -> TokenStream {
    match body {
        Body::Expr(e) => e.clone(),
        Body::Match(inner) => scan_match(inner, &inner.ty.clone().unwrap_or_default()),
        Body::Lets(lets, tail) => {
            let mut ts = TokenStream::new();
            for l in lets {
                let n = &l.name;
                let b = &l.bound;
                let r = &l.rhs;
                ts.extend(quote! { #n: #b = #r; });
            }
            ts.extend(scan_body(tail));
            ts
        }
        Body::StructLit(sl) => scan_struct_lit(sl),
        Body::Impossible(_) => TokenStream::new(),
    }
}

/// Flatten all tokens referenced inside a `StructLit` (its type arguments and
/// items).
pub fn scan_struct_lit(sl: &StructLit) -> TokenStream {
    let mut ts = TokenStream::new();
    for ta in &sl.targs {
        ts.extend(ta.clone());
    }
    for item in &sl.items {
        match item {
            LitItem::Type {
                name,
                generics,
                rhs,
                where_clause,
            } => ts.extend(quote! { type #name #generics = #rhs #where_clause; }),
            LitItem::Const { name, ty, rhs } => ts.extend(quote! { const #name: #ty = #rhs; }),
            LitItem::Fn { name, sig, body } => ts.extend(quote! { fn #name #sig { #body } }),
        }
    }
    ts
}
