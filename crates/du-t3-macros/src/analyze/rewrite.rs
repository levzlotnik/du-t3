//! Token rewriting: domain self-references, constructor-coordinate
//! substitution, `ComputeBlock` scope and `let` substitution, and parameter
//! substitution with qualified associated projections.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::quote;

use crate::convention::names;
use crate::syntax::Let;
use crate::tokens::{rewrite_groups, GroupMode, Step};

/// Rewrite `Dom::AsTrait` / `Dom::AsType` / `Dom::Gate` self-references inside
/// a domain's own submodules into `super::` paths.
pub fn rewrite_self(ts: &TokenStream, dom: &str) -> TokenStream {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let is_dom = matches!(&toks[i], TokenTree::Ident(id) if id == dom);
        if is_dom
            && i + 3 < toks.len()
            && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i + 2], TokenTree::Punct(p) if p.as_char() == ':')
        {
            if let TokenTree::Ident(t) = &toks[i + 3] {
                if matches!(
                    t.to_string().as_str(),
                    names::AS_TRAIT | names::AS_TYPE | names::GATE
                ) {
                    out.extend(quote! { super::#t });
                    i += 4;
                    continue;
                }
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out.into_iter().collect()
}

/// Substitute constructor coordinate names with domain parameter names.
pub fn apply_sigma(ts: &TokenStream, sigma: &[(String, Ident)]) -> TokenStream {
    if sigma.is_empty() {
        return ts.clone();
    }
    let out: Vec<TokenTree> = ts
        .clone()
        .into_iter()
        .map(|t| match &t {
            TokenTree::Ident(i) => match sigma.iter().find(|(k, _)| *k == i.to_string()) {
                Some((_, v)) => TokenTree::Ident(v.clone()),
                None => t,
            },
            _ => t,
        })
        .collect();
    out.into_iter().collect()
}

/// Rewrite occurrences of `names` into `Self::Name` projections for the
/// `let`-bound associated types of a `ComputeBlock` (their bounds, the block's
/// result bound, and the result body of a block tail).
/// An identifier that is an associated-type binding *label* (immediately
/// followed by `=`, as in `Vec::AsTrait<T, N = ...>`) is a name, not a value,
/// and is never rewritten.
pub fn rewrite_scope(ts: &TokenStream, names_in_scope: &[Ident]) -> TokenStream {
    if names_in_scope.is_empty() {
        return ts.clone();
    }
    let mut step = |toks: &[TokenTree], i: usize| {
        let t = &toks[i];
        match t {
            TokenTree::Ident(id)
                if names_in_scope.iter().any(|n| n == id)
                    && !matches!(
                        toks.get(i + 1),
                        Some(TokenTree::Punct(p)) if p.as_char() == '='
                    ) =>
            {
                let n = id.clone();
                Some(Step::one(quote! { Self::#n }.into_iter().collect()))
            }
            _ => None,
        }
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
}

/// Transitively substitute `let`-bound identifiers with their right-hand sides
/// for `ComputeBlock` `where`-clause obligations (avoiding `Self::LetVar` in
/// `impl ComputeBlock`'s own `where`-clause, which triggers `E0275`).
pub fn subst_lets(ts: &TokenStream, lets: &[Let]) -> TokenStream {
    if lets.is_empty() {
        return ts.clone();
    }
    let mut current = ts.clone();
    for _ in 0..=lets.len() {
        let mut changed = false;
        let mut step = |toks: &[TokenTree], i: usize| {
            let TokenTree::Ident(id) = &toks[i] else {
                return None;
            };
            match lets.iter().find(|l| l.name == *id) {
                Some(l) => {
                    changed = true;
                    Some(Step::one(l.rhs.clone().into_iter().collect()))
                }
                None => None,
            }
        };
        current = rewrite_groups(&current, GroupMode::All, &mut step);
        if !changed {
            break;
        }
    }
    current
}

/// Substitute identifiers according to `map`, recursing into delimited groups
/// and skipping identifiers that immediately follow `::`.
pub fn subst_idents(ts: &TokenStream, map: &[(String, TokenStream)]) -> TokenStream {
    if map.is_empty() {
        return ts.clone();
    }
    let mut step = |toks: &[TokenTree], i: usize| {
        let prev_colon_colon = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        match &toks[i] {
            TokenTree::Ident(id) if !prev_colon_colon => {
                map.iter()
                    .find(|(k, _)| *k == id.to_string())
                    .map(|(_, repl)| Step::one(repl.clone().into_iter().collect()))
            }
            _ => None,
        }
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
}

/// Substitute occurrences of parameter `param` with `repl`:
/// - `param::Assoc` becomes `repl::Assoc` when `repl` is a bare identifier,
///   or `<repl as qual_trait>::Assoc` when `repl` is a compound type and
///   `qual_trait` is provided.
/// - Bare `param` becomes `repl`.
/// - An associated-type binding label (`param = ...`) is never rewritten.
pub fn subst_param(
    ts: &TokenStream,
    param: &str,
    repl: &TokenStream,
    qual_trait: Option<&TokenStream>,
) -> TokenStream {
    let repl_is_ident = crate::tokens::single_ident(repl).is_some();
    let mut step = |toks: &[TokenTree], i: usize| {
        let prev_colon_colon = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        let followed_by_eq = matches!(
            toks.get(i + 1),
            Some(TokenTree::Punct(p)) if p.as_char() == '='
        );
        match &toks[i] {
            TokenTree::Ident(id) if !prev_colon_colon && !followed_by_eq && id == param => {
                let has_assoc = i + 3 < toks.len()
                    && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i + 2], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i + 3], TokenTree::Ident(_));
                if has_assoc {
                    let assoc = &toks[i + 3];
                    let replaced = if repl_is_ident {
                        quote! { #repl::#assoc }
                    } else if let Some(qt) = qual_trait {
                        quote! { <#repl as #qt>::#assoc }
                    } else {
                        quote! { #repl::#assoc }
                    };
                    Some(Step::verbatim(4, replaced.into_iter().collect()))
                } else {
                    Some(Step::one(repl.clone().into_iter().collect()))
                }
            }
            _ => None,
        }
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
}

/// Rewrite every `AsTrait` identifier in a bound into `AsType`.
pub fn astrait_to_astype(bound: &TokenStream) -> TokenStream {
    bound
        .clone()
        .into_iter()
        .map(|t| match &t {
            TokenTree::Ident(i) if i == names::AS_TRAIT => {
                TokenTree::Ident(Ident::new(names::AS_TYPE, i.span()))
            }
            _ => t,
        })
        .collect()
}
