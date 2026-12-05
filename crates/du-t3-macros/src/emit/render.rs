//! Shared token renderers: generic lists, associated-type declarations,
//! `where` clauses, `impl` heads, phantom payloads, and module lint
//! allowances.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::Oblig;
use crate::syntax::LifetimeParam;

/// Render a `where`-clause from pre-rendered obligations.
pub fn where_ts(obligs: &[Oblig]) -> TokenStream {
    if obligs.is_empty() {
        return TokenStream::new();
    }
    let preds: Vec<&TokenStream> = obligs.iter().map(|o| &o.pred).collect();
    quote! { where #(#preds),* }
}

/// Render a generic parameter list as `<...>` or empty.
pub fn angle(decl: &TokenStream) -> TokenStream {
    if decl.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#decl> }
    }
}

/// Render one associated type declaration anchored at `span`: `type Name: Bound;`
/// when the bound is non-empty, else the bare `type Name;`. An unbounded
/// parameter (empty `bound`) must never be spelled with a dangling `: ;`.
pub fn assoc_type_decl(name: &Ident, bound: &TokenStream, span: Span) -> TokenStream {
    if bound.is_empty() {
        quote_spanned! { span => type #name; }
    } else {
        quote_spanned! { span => type #name: #bound; }
    }
}

/// Render lifetime declarations `'a, 'b: 'a, ...` (empty for no lifetimes).
pub fn life_decls(lifetimes: &[LifetimeParam]) -> TokenStream {
    let parts: Vec<TokenStream> = lifetimes.iter().map(LifetimeParam::decl_ts).collect();
    quote! { #(#parts),* }
}

/// Render lifetime application names `'a, 'b, ...`.
pub fn life_names(lifetimes: &[LifetimeParam]) -> Vec<TokenStream> {
    lifetimes.iter().map(LifetimeParam::name_ts).collect()
}

/// Render lifetime `PhantomData` payloads `&'a (), ...` (a lifetime is not a
/// type and may never appear bare inside a tuple).
pub fn life_phantoms(lifetimes: &[LifetimeParam]) -> Vec<TokenStream> {
    lifetimes.iter().map(LifetimeParam::phantom_ts).collect()
}

/// Render a generic declaration list with the lifetime parameters first:
/// `'a, 'b: 'a, T: Type, ...`.
pub fn decls_with_lifetimes(
    lifetimes: &[LifetimeParam],
    entries: &[(Ident, TokenStream)],
) -> TokenStream {
    let life = life_decls(lifetimes);
    let rest = ts_decls(entries);
    if life.is_empty() {
        rest
    } else if rest.is_empty() {
        life
    } else {
        quote! { #life, #rest }
    }
}

/// Render `(name, bound)` pairs as `Name: Bound, ...`; an empty bound renders
/// as the bare parameter name `Name`.
pub fn ts_decls(entries: &[(Ident, TokenStream)]) -> TokenStream {
    let frags: Vec<TokenStream> = entries
        .iter()
        .map(|(n, b)| {
            if b.is_empty() {
                quote! { #n }
            } else {
                quote! { #n: #b }
            }
        })
        .collect();
    quote! { #(#frags),* }
}

/// Render `impl` or `impl<...>` anchored at `span`.
pub fn impl_head_spanned(decl: &TokenStream, span: Span) -> TokenStream {
    if decl.is_empty() {
        quote_spanned! { span => impl }
    } else {
        quote_spanned! { span => impl<#decl> }
    }
}

/// Render `impl` or `impl<...>`.
pub fn impl_head(decl: &TokenStream) -> TokenStream {
    impl_head_spanned(decl, Span::call_site())
}

/// Render the `PhantomData` tuple payload: `()` for 0 args, `a` for 1 arg,
/// `(a, b, ...)` otherwise.
pub fn phantom_tuple(args: &[TokenStream]) -> TokenStream {
    match args.len() {
        0 => quote! { () },
        1 => args[0].clone(),
        _ => quote! { (#(#args),*) },
    }
}

/// The lint allowances stamped on every emitted module, so `du_t3::program!`
/// definitions compile warning-free without crate-level `#![allow(...)]`:
/// DTT domain module names (`Nat`, `List`) are not snake case, emitted
/// associated items and generic parameters are not necessarily CamelCase, and
/// the public `Call` / projection aliases carry bounds. Lint levels are
/// inherited lexically, so every nested submodule (`formation`, `intro`,
/// `elim`, `conv`, `_match_k`, `_block_k`, `_struct_k`) is covered too.
pub fn module_allow() -> TokenStream {
    quote! { #[allow(non_snake_case, non_camel_case_types, type_alias_bounds)] }
}
