//! `zstruct` data-carrier emission: the `Interface` trait, the `Data` carrier
//! with its seal / gate / term / inferred type, the item-forwarding `AsTrait`
//! impl, and the conversion-position eliminator.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::emit::domain::zstruct::items::{struct_item_decl, struct_item_forward};
use crate::syntax::StructItem;

/// The token inputs of the `zstruct` data-carrier items.
pub struct DataConfig<'a> {
    /// Span of the domain name.
    pub dom_span: Span,
    /// The domain's generic parameter list (`<...>` or empty).
    pub generics: &'a TokenStream,
    /// The `Data<...>` generic declaration (`Params..., I: Interface<...>`).
    pub data_decl: &'a TokenStream,
    /// `Data<Params..., I>`.
    pub data_app: &'a TokenStream,
    /// The `PhantomData` payload for the carrier.
    pub data_tuple: &'a TokenStream,
    /// `impl` / `impl<...>` head for the carrier declaration.
    pub data_head: &'a TokenStream,
    /// `AsType<Params...>`.
    pub as_type: &'a TokenStream,
    /// `AsTrait<Params...>`.
    pub as_trait: &'a TokenStream,
    /// `HasElim<Params...>`.
    pub has_elim: &'a TokenStream,
    /// `Matcher<Params...>`.
    pub matcher: &'a TokenStream,
    /// The explicit `where` clause (empty or `where ...`).
    pub user_where: &'a TokenStream,
    /// The record items.
    pub items: &'a [StructItem],
}

/// Emit the `intro` submodule of a `zstruct`.
pub fn emit_intro_mod(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        dom_span,
        generics,
        data_decl,
        data_app,
        data_tuple,
        data_head,
        as_type,
        user_where,
        items,
        ..
    } = c;
    let iface_decl_items: Vec<TokenStream> = items.iter().map(struct_item_decl).collect();
    quote_spanned! { *dom_span =>
        #[doc = "The introduction position: the record interface and the data carrier."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #[doc = "The record interface: the items, as a trait."]
            pub trait Interface #generics #user_where {
                #(#iface_decl_items)*
            }

            #[doc = "The data carrier of a field substitution."]
            pub struct Data<#data_decl>(::core::marker::PhantomData<fn() -> #data_tuple>) #user_where;

            #[doc = "The carrier is sealed."]
            #data_head seal::Sealed for #data_app #user_where {}

            #[doc = "The carrier passes the gate."]
            #data_head Gate for #data_app #user_where {}

            #[doc = "The carrier is a canonical Zstruct term."]
            #data_head Dtt::IsDttTerm<Dtt::MetaKind::Zstruct> for #data_app #user_where {}

            #[doc = "The carrier of a substitution infers the domain type."]
            #data_head InferType for #data_app #user_where {
                type Type = #as_type;
            }
        }
    }
}

/// Emit the carrier's `AsTrait` implementation, forwarding every item through
/// the interface witness. A record item whose runtime `fn` parameters cannot
/// be forwarded lowers to a spanned `compile_error!`.
pub fn emit_forward_impl(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        data_app,
        data_head,
        as_trait,
        user_where,
        items,
        ..
    } = c;
    let mut forward_items: Vec<TokenStream> = Vec::new();
    for i in items.iter() {
        match struct_item_forward(i) {
            Ok(t) => forward_items.push(t),
            Err((span, msg)) => return crate::diagnostics::compile_error(span, &msg),
        }
    }
    quote! {
        #[doc = "The carrier of a substitution is the point, and the items project through the interface witness."]
        #data_head #as_trait for #data_app #user_where {
            #(#forward_items)*
        }
    }
}

/// Emit the `conv` submodule of a `zstruct`.
pub fn emit_conv_mod(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        data_app,
        data_head,
        has_elim,
        matcher,
        user_where,
        ..
    } = c;
    let i_ident = Ident::new("I", Span::call_site());
    let elim_m_ident = Ident::new("__M", Span::call_site());
    quote! {
        #[doc = "The conversion position: the eliminator on the carrier."]
        pub mod conv {
            use super::*;

            #[doc = "The carrier eliminates to its arm at the interface witness."]
            #data_head #has_elim for #data_app #user_where {
                type Elim<#elim_m_ident: #matcher> = #elim_m_ident::Data<#i_ident>;
            }
        }
    }
}
