//! Token emission from the surface AST to the uniform DTT Rust ABI.

mod decl_zfn;
mod zenum;
mod zfn;
mod zstruct;

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{app, Oblig};
use crate::syntax::Item;

/// Expand every parsed surface item into Rust module tokens. An empty item
/// slice expands to an empty `TokenStream`.
pub fn expand(items: &[Item]) -> TokenStream {
    items
        .iter()
        .map(|item| match item {
            Item::Zenum(z) => zenum::emit_zenum(z),
            Item::Zstruct(s) => zstruct::emit_zstruct(s),
            Item::DeclZfn(d) => decl_zfn::emit_decl_zfn(d),
            Item::Zfn(f) => zfn::emit_zfn(f),
        })
        .collect()
}

/// Render a `where`-clause from pre-rendered obligations.
pub(crate) fn where_ts(obligs: &[Oblig]) -> TokenStream {
    if obligs.is_empty() {
        return TokenStream::new();
    }
    let preds: Vec<&TokenStream> = obligs.iter().map(|o| &o.pred).collect();
    quote! { where #(#preds),* }
}

/// Render a generic parameter list as `<...>` or empty.
pub(crate) fn angle(decl: &TokenStream) -> TokenStream {
    if decl.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#decl> }
    }
}

/// Render `(name, bound)` pairs as `Name: Bound, ...`.
pub(crate) fn ts_decls(entries: &[(Ident, TokenStream)]) -> TokenStream {
    let frags: Vec<TokenStream> = entries.iter().map(|(n, b)| quote! { #n: #b }).collect();
    quote! { #(#frags),* }
}

/// Render `impl` or `impl<...>` anchored at `span`.
pub(crate) fn impl_head_spanned(decl: &TokenStream, span: Span) -> TokenStream {
    if decl.is_empty() {
        quote_spanned! { span => impl }
    } else {
        quote_spanned! { span => impl<#decl> }
    }
}

/// Render `impl` or `impl<...>`.
pub(crate) fn impl_head(decl: &TokenStream) -> TokenStream {
    impl_head_spanned(decl, Span::call_site())
}

/// Render the `PhantomData` tuple payload: `()` for 0 args, `a` for 1 arg,
/// `(a, b, ...)` otherwise.
pub(crate) fn phantom_tuple(args: &[TokenStream]) -> TokenStream {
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
pub(crate) fn module_allow() -> TokenStream {
    quote! { #[allow(non_snake_case, non_camel_case_types, type_alias_bounds)] }
}

/// Emit the uniform `pub mod formation` submodule shared by `zenum`,
/// `zstruct`, and `decl zfn`, including the `Dtt::Meta::Interface` and
/// `Dtt::IsDtt<Dtt::MetaKind::{Kind}>` registrations on `AsType`.
pub(crate) fn emit_formation_mod(
    dom_str: &str,
    dom_span: Span,
    member_kind: &str,
    meta_kind: &str,
    decl: &TokenStream,
    names: &[TokenStream],
) -> TokenStream {
    let as_type = app(quote! { AsType }, names);
    let head = impl_head(decl);
    let kind_ident = Ident::new(meta_kind, dom_span);
    let as_type_struct = if names.is_empty() {
        quote_spanned! { dom_span =>
            #[doc = "The type former."]
            pub struct AsType;
        }
    } else {
        let tuple = phantom_tuple(names);
        quote_spanned! { dom_span =>
            #[doc = "The type former, parameterized by the domain type parameters."]
            pub struct AsType<#decl>(::core::marker::PhantomData<fn() -> #tuple>);
        }
    };
    let as_type_impl = quote_spanned! { dom_span =>
        #[doc = "The former is a type."]
        #head Type for #as_type {}

        #[doc = "The former carries its DTT meta-kind."]
        #head Dtt::Meta::Interface for #as_type {
            type Kind = Dtt::MetaKind::#kind_ident;
        }

        #[doc = "The former registers with the uniform DTT discovery trait."]
        #head Dtt::IsDtt<Dtt::MetaKind::#kind_ident> for #as_type {}
    };
    let formation_doc = format!(
        "The formation position of {dom_str}: the seal, the gate, and the type former."
    );
    let seal_mod_doc = format!("The domain seal — AsTrait points are exactly the {member_kind}.");
    let seal_trait_doc =
        format!("The seal trait: implemented only by this domain's {member_kind}.");
    quote_spanned! { dom_span =>
        #[doc = #formation_doc]
        pub mod formation {
            use super::*;

            #[doc = #seal_mod_doc]
            pub(super) mod seal {
                #[doc = #seal_trait_doc]
                pub trait Sealed {}
            }

            #[doc = "The pub+sealed gate: public to name, sealed to implement."]
            pub trait Gate: seal::Sealed {}

            #as_type_struct
            #as_type_impl
        }
    }
}
