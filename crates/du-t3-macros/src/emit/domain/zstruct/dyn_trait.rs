//! The auto-emitted `AsDynTrait` of a `zstruct`: every dyn-compatible record
//! method (including `&self` / `&mut self` methods referencing non-GAT
//! `Self::Assoc` associated types), plus the referenced non-GAT associated
//! types and a blanket impl for every `Canonical` point, so a domain's runtime
//! methods dispatch through `&dyn Dom::AsDynTrait<...>` and
//! `Box<dyn Dom::AsDynTrait<...>>`.

use std::collections::{BTreeSet, HashSet};

use proc_macro2::{Ident, Punct, Spacing, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

use crate::analyze::{BoundMode, fn_forward, fn_has_generics, translate_bound};
use crate::emit::domain::zstruct::data::DataConfig;
use crate::emit::domain::zstruct::items::{decl_sig, struct_item_decl};
use crate::emit::render::impl_head;
use crate::ir::DomainIndexTable;
use crate::syntax::StructItem;
use crate::tokens::app;

/// Collect `Self::Assoc` mentions in `ts`. Returns `true` iff every `Self`
/// occurrence is a non-GAT associated type listed in `non_gat` (and not
/// immediately followed by `<`).
fn collect_self_assocs(
    ts: &TokenStream,
    non_gat: &HashSet<String>,
    out: &mut BTreeSet<String>,
) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Group(g) => {
                if !collect_self_assocs(&g.stream(), non_gat, out) {
                    return false;
                }
                i += 1;
            }
            TokenTree::Ident(id) if id == "Self" => {
                let is_colons = matches!(
                    (toks.get(i + 1), toks.get(i + 2)),
                    (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2)))
                        if p1.as_char() == ':' && p1.spacing() == Spacing::Joint && p2.as_char() == ':'
                );
                if !is_colons {
                    return false;
                }
                let Some(TokenTree::Ident(assoc)) = toks.get(i + 3) else {
                    return false;
                };
                if matches!(toks.get(i + 4), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
                    return false;
                }
                let name = assoc.to_string();
                if !non_gat.contains(&name) {
                    return false;
                }
                out.insert(name);
                i += 4;
            }
            _ => i += 1,
        }
    }
    true
}

/// Split a trait-bound token stream on top-level `+` tokens.
fn split_plus(ts: &TokenStream) -> Vec<TokenStream> {
    let mut parts: Vec<TokenStream> = Vec::new();
    let mut cur: Vec<TokenTree> = Vec::new();
    let mut depth = 0usize;
    for tok in ts.clone() {
        match &tok {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                depth += 1;
                cur.push(tok);
            }
            TokenTree::Punct(p) if p.as_char() == '>' => {
                depth = depth.saturating_sub(1);
                cur.push(tok);
            }
            TokenTree::Punct(p) if p.as_char() == '+' && depth == 0 => {
                if !cur.is_empty() {
                    parts.push(cur.drain(..).collect());
                }
            }
            _ => cur.push(tok),
        }
    }
    if !cur.is_empty() {
        parts.push(cur.into_iter().collect());
    }
    parts
}

/// Whether a record item is dyn-compatible: a `&self` / `&mut self` method
/// with no generic parameters whose signature only mentions `Self` through
/// non-GAT associated types (`Self::Assoc`).
fn dyn_compatible(
    i: &StructItem,
    non_gat: &HashSet<String>,
    assocs_out: &mut BTreeSet<String>,
) -> bool {
    let StructItem::Fn { sig, .. } = i else {
        return false;
    };
    let has_ref_receiver = fn_forward(sig).is_ok_and(|(receiver, _)| receiver.is_ref());
    if !has_ref_receiver || fn_has_generics(sig) {
        return false;
    }
    let mut local_assocs = BTreeSet::new();
    if collect_self_assocs(sig, non_gat, &mut local_assocs) {
        assocs_out.extend(local_assocs);
        true
    } else {
        false
    }
}

/// Filter a non-GAT associated type's bounds for `AsDynTrait`, dropping any
/// bound fragment that references bare `Self` or a GAT and recording any
/// additional non-GAT `Self::Assoc` dependencies.
fn filter_assoc_bounds(
    bound: &TokenStream,
    non_gat: &HashSet<String>,
    table: &DomainIndexTable,
    deps: &mut BTreeSet<String>,
) -> TokenStream {
    let mut kept: Vec<TokenStream> = Vec::new();
    for part in split_plus(bound) {
        let mut local = BTreeSet::new();
        if collect_self_assocs(&part, non_gat, &mut local) {
            deps.extend(local);
            kept.push(translate_bound(&part, BoundMode::RawValue, Some(table)));
        }
    }
    if kept.is_empty() {
        return TokenStream::new();
    }
    let plus = Punct::new('+', Spacing::Alone);
    let mut out = TokenStream::new();
    for (idx, part) in kept.into_iter().enumerate() {
        if idx > 0 {
            out.extend([TokenTree::Punct(plus.clone())]);
        }
        out.extend(part);
    }
    out
}

/// Emit the `AsDynTrait` trait and its blanket implementation for one
/// `zstruct`.
pub fn emit_dyn_trait(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        dom_span,
        generics,
        decl,
        names,
        canonical_trait,
        user_where,
        items,
        table,
        ..
    } = c;
    let non_gat: HashSet<String> = items
        .iter()
        .filter_map(|i| match i {
            StructItem::Type { name, generics, .. } if generics.is_empty() => {
                Some(name.to_string())
            }
            _ => None,
        })
        .collect();

    let mut needed_assocs = BTreeSet::new();
    let methods: Vec<&StructItem> = items
        .iter()
        .filter(|i| dyn_compatible(i, &non_gat, &mut needed_assocs))
        .collect();

    let mut assoc_decls: Vec<TokenStream> = Vec::new();
    let mut assoc_impls: Vec<TokenStream> = Vec::new();
    let mut emitted_assocs: BTreeSet<String> = BTreeSet::new();
    let mut queue: Vec<String> = needed_assocs.into_iter().collect();
    while let Some(assoc_name) = queue.pop() {
        if !emitted_assocs.insert(assoc_name.clone()) {
            continue;
        }
        let Some(StructItem::Type {
            name,
            bound,
            where_clause,
            ..
        }) = items
            .iter()
            .find(|i| matches!(i, StructItem::Type { name: n, generics, .. } if generics.is_empty() && *n == assoc_name.as_str()))
        else {
            continue;
        };
        let mut deps = BTreeSet::new();
        let filtered_bound = if bound.is_empty() {
            TokenStream::new()
        } else {
            let b = filter_assoc_bounds(bound, &non_gat, table, &mut deps);
            if b.is_empty() {
                TokenStream::new()
            } else {
                quote! { : #b }
            }
        };
        let filtered_where = if where_clause.is_empty() {
            TokenStream::new()
        } else {
            let mut wdeps = BTreeSet::new();
            if collect_self_assocs(where_clause, &non_gat, &mut wdeps) {
                deps.extend(wdeps);
                where_clause.clone()
            } else {
                TokenStream::new()
            }
        };
        for dep in deps {
            if !emitted_assocs.contains(&dep) {
                queue.push(dep);
            }
        }
        assoc_decls.push(quote_spanned! { name.span() => type #name #filtered_bound #filtered_where; });
        assoc_impls.push(quote_spanned! { name.span() => type #name = <Self as #canonical_trait>::#name; });
    }

    let declarations: Vec<TokenStream> = methods
        .iter()
        .map(|i| struct_item_decl(i, table))
        .collect();

    let t = Ident::new("__T", *dom_span);
    let blanket_decl = if decl.is_empty() {
        quote! { #t: #canonical_trait }
    } else {
        quote! { #decl, #t: #canonical_trait }
    };
    let head = impl_head(&blanket_decl);
    let as_dyn = app(quote! { AsDynTrait }, names);

    let mut impls: Vec<TokenStream> = assoc_impls;
    for i in &methods {
        let StructItem::Fn { name, sig, .. } = i else {
            continue;
        };
        let Ok((_, params)) = fn_forward(sig) else {
            continue;
        };
        let call_args = if params.is_empty() {
            quote! { self }
        } else {
            quote! { self, #(#params),* }
        };
        let decl = decl_sig(sig);
        impls.push(quote! {
            fn #name #decl {
                <Self as #canonical_trait>::#name(#call_args)
            }
        });
    }

    quote! {
        #[doc = "The object-safe runtime view of the record: every dyn-compatible method, dispatchable through `&dyn` or `Box<dyn>`."]
        pub trait AsDynTrait #generics #user_where {
            #(#assoc_decls)*
            #(#declarations)*
        }

        #[doc = "Every canonical record point has the object-safe runtime view."]
        #head #as_dyn for #t #user_where {
            #(#impls)*
        }
    }
}
