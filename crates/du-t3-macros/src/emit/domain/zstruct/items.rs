//! `zstruct` record-item renderers: the trait-position `Interface` declaration
//! (with optional default bodies), the `AsTrait` signature declaration, and
//! the forwarding implementation through the interface witness.

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

use crate::analyze::{fn_forward, fn_generic_params, receiver_of, Receiver};
use crate::syntax::StructItem;
use crate::tokens::split_commas;

/// Rewrite a record `fn` signature for a bodyless trait declaration: drop the
/// `mut` of a by-value receiver (`mut self` → `self`) and of parameter bindings
/// (`mut x: T` → `x: T`), which Rust rejects in a bodyless trait method
/// (`patterns_in_fns_without_body`). Reference receivers (`&mut self`) and all
/// type tokens are unchanged.
pub fn decl_sig(sig: &TokenStream) -> TokenStream {
    let sig_toks: Vec<TokenTree> = sig.clone().into_iter().collect();
    let skip_end = if crate::analyze::fn_has_generics(sig) {
        crate::tokens::angle_end(&sig_toks, 0).unwrap_or(0)
    } else {
        0
    };
    let mut out = TokenStream::new();
    let mut rewritten = false;
    for (idx, t) in sig_toks.into_iter().enumerate() {
        if !rewritten && idx >= skip_end {
            if let TokenTree::Group(g) = &t {
                if g.delimiter() == Delimiter::Parenthesis {
                    let mut frags: Vec<TokenStream> = Vec::new();
                    for frag in split_commas(&g.stream()) {
                        let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
                        if toks.is_empty() {
                            continue;
                        }
                        let kept: Vec<TokenTree> = match receiver_of(&toks) {
                            Some(Receiver::Value) => {
                                if matches!(toks.first(), Some(TokenTree::Ident(id)) if id == "mut")
                                {
                                    toks[1..].to_vec()
                                } else {
                                    toks
                                }
                            }
                            Some(_) => toks,
                            None => {
                                let mut i = 0;
                                while matches!(toks.get(i), Some(TokenTree::Ident(id)) if id == "mut" || id == "ref")
                                {
                                    i += 1;
                                }
                                toks[i..].to_vec()
                            }
                        };
                        frags.push(kept.into_iter().collect());
                    }
                    let inner: TokenStream = quote! { #(#frags),* };
                    let mut group = Group::new(Delimiter::Parenthesis, inner);
                    group.set_span(g.span());
                    out.extend([TokenTree::Group(group)]);
                    rewritten = true;
                    continue;
                }
            }
        }
        out.extend([t]);
    }
    out
}

/// The implicit `where Self: Sized` a by-value receiver needs in a trait
/// declaration (a trait is `?Sized` by default).
fn sized_suffix(receiver: Receiver) -> TokenStream {
    if receiver == Receiver::Value {
        quote! { where Self: Sized }
    } else {
        TokenStream::new()
    }
}

/// Render one record item for the `Interface` trait: a `fn` with a default
/// body (or a `type` / `const` with a default) keeps it, so an impl may inherit
/// it.
pub fn struct_item_iface(i: &StructItem) -> TokenStream {
    match i {
        StructItem::Type {
            name,
            generics,
            bound,
            where_clause,
            default_ty,
            ..
        } => {
            let colon_bound = if bound.is_empty() {
                TokenStream::new()
            } else {
                quote! { : #bound }
            };
            let eq_default = if default_ty.is_empty() {
                TokenStream::new()
            } else {
                quote! { = #default_ty }
            };
            quote_spanned! { name.span() => type #name #generics #colon_bound #eq_default #where_clause; }
        }
        StructItem::Const {
            name,
            ty,
            default_val,
        } => match default_val {
            Some(val) => quote_spanned! { name.span() => const #name: #ty = #val; },
            None => quote_spanned! { name.span() => const #name: #ty; },
        },
        StructItem::Fn {
            name,
            sig,
            default_body,
        } => {
            let receiver = fn_forward(sig).map(|(r, _)| r).unwrap_or(Receiver::None);
            match default_body {
                Some(body) => {
                    let bound = sized_suffix(receiver);
                    let allow = if receiver == Receiver::Value {
                        quote! { #[allow(unused_mut)] }
                    } else {
                        TokenStream::new()
                    };
                    quote_spanned! { name.span() => #allow fn #name #sig #bound { #body } }
                }
                None => {
                    let decl = decl_sig(sig);
                    let bound = sized_suffix(receiver);
                    quote_spanned! { name.span() => fn #name #decl #bound; }
                }
            }
        }
    }
}

/// Render one record item's declaration on `AsTrait` (always `;`-terminated: a
/// default lives on `Interface` only).
pub fn struct_item_decl(i: &StructItem) -> TokenStream {
    match i {
        StructItem::Type {
            name,
            generics,
            bound,
            where_clause,
            ..
        } => {
            let colon_bound = if bound.is_empty() {
                TokenStream::new()
            } else {
                quote! { : #bound }
            };
            quote_spanned! { name.span() => type #name #generics #colon_bound #where_clause; }
        }
        StructItem::Const { name, ty, .. } => quote_spanned! { name.span() => const #name: #ty; },
        StructItem::Fn { name, sig, .. } => {
            let receiver = fn_forward(sig).map(|(r, _)| r).unwrap_or(Receiver::None);
            let decl = decl_sig(sig);
            let bound = sized_suffix(receiver);
            quote_spanned! { name.span() => fn #name #decl #bound; }
        }
    }
}

/// The forwarding expression of a record `fn`: through the stored value when
/// the method has a receiver, through the witness type when it does not.
fn forward_call(
    name: &proc_macro2::Ident,
    receiver: Receiver,
    params: &[TokenStream],
    turbofish: &TokenStream,
) -> TokenStream {
    match receiver {
        Receiver::None => quote! { I::#name #turbofish (#(#params),*) },
        Receiver::Ref | Receiver::RefMut | Receiver::Value => {
            quote! { self.0.#name #turbofish (#(#params),*) }
        }
    }
}

/// Render one record item's forwarding implementation through `I::` /
/// `self.0`.
pub fn struct_item_forward(i: &StructItem) -> Result<TokenStream, (Span, String)> {
    match i {
        StructItem::Type {
            name,
            generics,
            generic_args,
            where_clause,
            ..
        } => {
            let arg_angle = if generic_args.is_empty() {
                TokenStream::new()
            } else {
                quote! { <#(#generic_args),*> }
            };
            Ok(quote_spanned! {
                name.span() => type #name #generics = I::#name #arg_angle #where_clause;
            })
        }
        StructItem::Const { name, ty, .. } => {
            Ok(quote_spanned! { name.span() => const #name: #ty = I::#name; })
        }
        StructItem::Fn { name, sig, .. } => {
            let (receiver, params) = fn_forward(sig).map_err(|e| (name.span(), e))?;
            let generics = fn_generic_params(sig);
            let turbofish = if generics.is_empty() {
                TokenStream::new()
            } else {
                quote! { ::<#(#generics),*> }
            };
            let call = forward_call(name, receiver, &params, &turbofish);
            let decl = decl_sig(sig);
            Ok(quote_spanned! { name.span() => fn #name #decl { #call } })
        }
    }
}
