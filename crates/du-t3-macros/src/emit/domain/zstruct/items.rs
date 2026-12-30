//! `zstruct` record-item renderers: `Interface` declarations (with optional
//! defaults), bodyless `Canonical`/`Value` declarations, `Data` forwarding
//! through `I` / `self.0`, and blanket `Value` forwarding through
//! `<Eval<__Term> as Canonical<...>>`.

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

use crate::analyze::{BoundMode, Receiver, fn_forward, fn_generic_params, receiver_of, translate_bound};
use crate::ir::DomainIndexTable;
use crate::syntax::StructItem;
use crate::tokens::split_commas;

/// Rewrite a record `fn` signature for a bodyless trait declaration: drop the
/// `mut` of a by-value receiver (`mut self` -> `self`) and of parameter bindings
/// (`mut x: T` -> `x: T`).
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

/// The implicit `where Self: Sized` a by-value receiver needs in a trait declaration.
fn sized_suffix(receiver: Receiver) -> TokenStream {
    if receiver == Receiver::Value {
        quote! { where Self: Sized }
    } else {
        TokenStream::new()
    }
}

/// Whether a record item can be forwarded through `Value` (all `type`, `const`,
/// and receiverless static `fn` items).
pub fn is_value_item(i: &StructItem) -> bool {
    match i {
        StructItem::Fn { sig, .. } => fn_forward(sig).is_ok_and(|(r, _)| r == Receiver::None),
        _ => true,
    }
}

/// Render one record item for the `Interface` trait (keeping defaults).
pub fn struct_item_iface(i: &StructItem, table: &DomainIndexTable) -> TokenStream {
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
                let mode = if generics.is_empty() {
                    BoundMode::Weak
                } else {
                    BoundMode::RawValue
                };
                let b = translate_bound(bound, mode, Some(table));
                quote! { : #b }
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

/// Render one record item's bodyless declaration on `Canonical`, `Value`, or `AsDynTrait`.
pub fn struct_item_decl(i: &StructItem, table: &DomainIndexTable) -> TokenStream {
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
                let b = translate_bound(bound, BoundMode::RawValue, Some(table));
                quote! { : #b }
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

/// Detect a return type that is exactly `&['a] Self` or `&['a] mut Self`.
enum SelfRet {
    None,
    Ref,
    RefMut,
}

/// Inspect the return type after `->` in a record `fn` signature.
fn self_return_kind(sig: &TokenStream) -> SelfRet {
    let toks: Vec<TokenTree> = sig.clone().into_iter().collect();
    let mut i = 0usize;
    let mut ret_start = None;
    while i + 1 < toks.len() {
        if matches!(&toks[i], TokenTree::Punct(p) if p.as_char() == '-' && p.spacing() == proc_macro2::Spacing::Joint)
            && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == '>')
        {
            ret_start = Some(i + 2);
            break;
        }
        i += 1;
    }
    let Some(start) = ret_start else {
        return SelfRet::None;
    };
    let mut rest = &toks[start..];
    if let Some(where_idx) = rest
        .iter()
        .position(|t| matches!(t, TokenTree::Ident(id) if id == "where"))
    {
        rest = &rest[..where_idx];
    }
    let Some(TokenTree::Punct(amp)) = rest.first() else {
        return SelfRet::None;
    };
    if amp.as_char() != '&' {
        return SelfRet::None;
    }
    let mut j = 1usize;
    if matches!(rest.get(j), Some(TokenTree::Punct(p)) if p.as_char() == '\'')
        && matches!(rest.get(j + 1), Some(TokenTree::Ident(_)))
    {
        j += 2;
    }
    let is_mut = if matches!(rest.get(j), Some(TokenTree::Ident(id)) if id == "mut") {
        j += 1;
        true
    } else {
        false
    };
    if matches!(rest.get(j), Some(TokenTree::Ident(id)) if id == "Self") && j + 1 == rest.len() {
        if is_mut {
            SelfRet::RefMut
        } else {
            SelfRet::Ref
        }
    } else {
        SelfRet::None
    }
}

/// The forwarding expression of a record `fn` on `Data<..., I>`: through
/// `self.0` when the method has a receiver, through `I::` when static.
fn forward_call(
    name: &proc_macro2::Ident,
    receiver: Receiver,
    params: &[TokenStream],
    turbofish: &TokenStream,
    self_ret: SelfRet,
) -> TokenStream {
    let raw = match receiver {
        Receiver::None => quote! { I::#name #turbofish (#(#params),*) },
        Receiver::Ref | Receiver::RefMut | Receiver::Value => {
            quote! { self.0.#name #turbofish (#(#params),*) }
        }
    };
    match self_ret {
        SelfRet::None => raw,
        SelfRet::Ref => quote! {
            let __inner: &I = #raw;
            unsafe { &*(__inner as *const I as *const Self) }
        },
        SelfRet::RefMut => quote! {
            let __inner: &mut I = #raw;
            unsafe { &mut *(__inner as *mut I as *mut Self) }
        },
    }
}

/// Render one record item's forwarding implementation on `impl Canonical for Data`.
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
            let call = forward_call(name, receiver, &params, &turbofish, self_return_kind(sig));
            let decl = decl_sig(sig);
            Ok(quote_spanned! { name.span() => fn #name #decl { #call } })
        }
    }
}

/// Render one record item's blanket forwarding implementation on
/// `impl Value for __Term`, forwarding through `<Eval<__Term> as Canonical<...>>`.
pub fn struct_item_value_forward(
    i: &StructItem,
    canon_path: &TokenStream,
) -> Result<TokenStream, (Span, String)> {
    if !is_value_item(i) {
        return Ok(TokenStream::new());
    }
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
                name.span() => type #name #generics = <Eval<__Term> as #canon_path>::#name #arg_angle #where_clause;
            })
        }
        StructItem::Const { name, ty, .. } => Ok(quote_spanned! {
            name.span() => const #name: #ty = <Eval<__Term> as #canon_path>::#name;
        }),
        StructItem::Fn { name, sig, .. } => {
            let (_, params) = fn_forward(sig).map_err(|e| (name.span(), e))?;
            let generics = fn_generic_params(sig);
            let turbofish = if generics.is_empty() {
                TokenStream::new()
            } else {
                quote! { ::<#(#generics),*> }
            };
            let decl = decl_sig(sig);
            Ok(quote_spanned! {
                name.span() => fn #name #decl {
                    <Eval<__Term> as #canon_path>::#name #turbofish (#(#params),*)
                }
            })
        }
    }
}
