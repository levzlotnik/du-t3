//! Token rewriting: domain self-references, constructor-coordinate
//! substitution, `ComputeBlock` scope substitution, `let` associated-item
//! rewriting in struct literals, and parameter substitution with qualified
//! associated projections.

use proc_macro2::{Delimiter, Ident, TokenStream, TokenTree};
use quote::quote;

use crate::convention::names;
use crate::tokens::{GroupMode, Step, rewrite_groups};

/// Rewrite `Dom::Value` / `Dom::Term` / `Dom::Canonical` / `Dom::Intro` /
/// `Dom::Elim` / `Dom::AsType` / `Dom::Gate` self-references inside a domain's
/// own submodules into `super::` paths.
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
                    names::VALUE
                        | names::TERM
                        | names::DOMAIN_EXPR
                        | names::INTRO
                        | names::ELIM
                        | names::AS_TYPE
                        | names::GATE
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

/// Index of the `{ ... }` body group of a runtime `fn name ... { ... }` item
/// starting at `toks[i]`, if any.
fn fn_item_end(toks: &[TokenTree], i: usize) -> Option<usize> {
    if !matches!(&toks[i], TokenTree::Ident(id) if id == "fn")
        || !matches!(toks.get(i + 1), Some(TokenTree::Ident(_)))
    {
        return None;
    }
    toks[i + 2..]
        .iter()
        .position(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace))
        .map(|offset| i + 2 + offset)
}

/// Whether `toks[i]` starts a multi-segment path `A::B::...` (at least 2 `::`s).
fn is_multi_segment_path(toks: &[TokenTree], i: usize) -> bool {
    let is_cc = |k: usize| {
        matches!(toks.get(k), Some(TokenTree::Punct(p)) if p.as_char() == ':')
            && matches!(toks.get(k + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':')
    };
    is_cc(i + 1) && matches!(toks.get(i + 3), Some(TokenTree::Ident(_))) && is_cc(i + 4)
}

/// Rewrite bare `LetName::ASSOC` projections on `let`-captured variables inside
/// struct-literal `type` / `const` / `fn` items into
/// `<Eval<LetName> as Canon>::ASSOC`, safely skipping `::` multi-segment paths
/// and nested `fn` item declarations.
pub fn rewrite_let_assoc(ts: &TokenStream, let_assoc_map: &[(String, TokenStream)]) -> TokenStream {
    if let_assoc_map.is_empty() {
        return ts.clone();
    }
    let mut step = |toks: &[TokenTree], i: usize| {
        if let Some(last) = fn_item_end(toks, i) {
            return Some(Step::verbatim(last - i + 1, toks[i..=last].to_vec()));
        }
        let prev_cc = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        if prev_cc || is_multi_segment_path(toks, i) {
            return None;
        }
        let TokenTree::Ident(id) = &toks[i] else {
            return None;
        };
        let is_assoc = i + 3 < toks.len()
            && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i + 2], TokenTree::Punct(p) if p.as_char() == ':');
        if !is_assoc {
            return None;
        }
        let TokenTree::Ident(assoc) = &toks[i + 3] else {
            return None;
        };
        let (_, canon) = let_assoc_map.iter().find(|(n, _)| *n == id.to_string())?;
        let repl = quote! { <Eval<#id> as #canon>::#assoc };
        Some(Step::verbatim(4, repl.into_iter().collect()))
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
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
            TokenTree::Ident(id) if !prev_colon_colon => map
                .iter()
                .find(|(k, _)| *k == id.to_string())
                .map(|(_, repl)| Step::one(repl.clone().into_iter().collect())),
            _ => None,
        }
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
}

/// Substitute occurrences of parameter `param` with `repl`:
/// - `param::Assoc` becomes `ctor_indices[Assoc]` if known, else `repl::Assoc`
///   when `repl` is a bare identifier, else `<repl as qual_trait>::Assoc`.
/// - Bare `param` becomes `repl`.
/// - An associated-type binding label (`param = ...` or `param: ... = ...`) is
///   never rewritten.
pub fn subst_param_with_indices(
    ts: &TokenStream,
    param: &str,
    repl: &TokenStream,
    qual_trait: Option<&TokenStream>,
    ctor_indices: &[(String, TokenStream)],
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
        let followed_by_single_colon = matches!(
            toks.get(i + 1),
            Some(TokenTree::Punct(p)) if p.as_char() == ':'
        ) && !matches!(
            toks.get(i + 2),
            Some(TokenTree::Punct(p)) if p.as_char() == ':'
        );
        match &toks[i] {
            TokenTree::Ident(id)
                if !prev_colon_colon
                    && !followed_by_eq
                    && !followed_by_single_colon
                    && id == param =>
            {
                let has_assoc = i + 3 < toks.len()
                    && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i + 2], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i + 3], TokenTree::Ident(_));
                if has_assoc {
                    let assoc = &toks[i + 3];
                    if let Some((_, val)) =
                        ctor_indices.iter().find(|(n, _)| *n == assoc.to_string())
                    {
                        return Some(Step::verbatim(4, val.clone().into_iter().collect()));
                    }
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

/// Rewrite every `Value` / `Term` / `Canonical` judgement segment in a bound
/// into `AsType`.
pub fn value_to_astype(bound: &TokenStream) -> TokenStream {
    bound
        .clone()
        .into_iter()
        .map(|t| match &t {
            TokenTree::Ident(i)
                if i == names::VALUE || i == names::TERM || i == names::DOMAIN_EXPR =>
            {
                TokenTree::Ident(Ident::new(names::AS_TYPE, i.span()))
            }
            _ => t,
        })
        .collect()
}
