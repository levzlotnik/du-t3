//! `zstruct` data-carrier emission: the `Interface` trait, the stateful
//! `Data` carrier (a `pub I` newtype that is zero-sized when `I` is), its
//! inherent accessors and derefs, the item-forwarding `AsTrait` impl, and the
//! conversion-position eliminator.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::emit::domain::zstruct::items::{struct_item_forward, struct_item_iface};
use crate::syntax::StructItem;

/// The token inputs of the `zstruct` data-carrier items.
pub struct DataConfig<'a> {
    /// Span of the domain name.
    pub dom_span: Span,
    /// The domain's generic parameter list (`<'a, Params...>` or empty).
    pub generics: &'a TokenStream,
    /// The domain's generic declaration list without the carrier witness
    /// (`'a, Params...` or empty).
    pub decl: &'a TokenStream,
    /// The domain's generic application arguments (`'a, Params...`).
    pub names: &'a [TokenStream],
    /// The `Data<...>` generic declaration (`<Lifetimes..., Params..., I: Interface<...>>`).
    pub data_decl: &'a TokenStream,
    /// `Data<Lifetimes..., Params..., I>`.
    pub data_app: &'a TokenStream,
    /// The optional second tuple field (` , PhantomData<fn() -> ...>`), empty
    /// when the carrier has no lifetime or domain parameters.
    pub data_phantom: &'a TokenStream,
    /// `impl` / `impl<...>` head for the carrier declaration.
    pub data_head: &'a TokenStream,
    /// `AsType<Lifetimes..., Params...>`.
    pub as_type: &'a TokenStream,
    /// `AsTrait<Lifetimes..., Params...>`.
    pub as_trait: &'a TokenStream,
    /// `HasElim<Lifetimes..., Params...>`.
    pub has_elim: &'a TokenStream,
    /// `Matcher<Lifetimes..., Params...>`.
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
        data_phantom,
        data_head,
        as_type,
        user_where,
        items,
        ..
    } = c;
    let iface_decl_items: Vec<TokenStream> = items.iter().map(struct_item_iface).collect();
    let new_value = if data_phantom.is_empty() {
        quote! { Self(inner) }
    } else {
        quote! { Self(inner, ::core::marker::PhantomData) }
    };
    quote_spanned! { *dom_span =>
        #[doc = "The introduction position: the record interface and the data carrier."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #[doc = "The record interface: the items, as a trait. A method with a default body may be inherited by an impl."]
            pub trait Interface #generics #user_where {
                #(#iface_decl_items)*
            }

            #[doc = "The stateful data carrier of a record substitution: the stored runtime value and a phantom seal over the domain parameters. It is zero-sized whenever the stored value is."]
            #[repr(transparent)]
            pub struct Data<#data_decl>(pub I #data_phantom) #user_where;

            #[doc = "The carrier is sealed."]
            #data_head seal::Sealed for #data_app #user_where {}

            #[doc = "The carrier passes the gate."]
            #data_head Gate for #data_app #user_where {}

            #[doc = "The carrier is a canonical Zstruct term."]
            #data_head Dtt::IsDttTerm<Dtt::MetaKind::Zstruct> for #data_app #user_where {}

            #[doc = "The carrier is an expression."]
            #data_head Dtt::Expr for #data_app #user_where {
                type __DttExprKind = Dtt::ExprKind::ZstructData<#as_type>;
            }

            #[doc = "The carrier is already in normal form."]
            #data_head Dtt::Eval for #data_app #user_where {
                type __DttEvalOut = Self;
            }

            #[doc = "The carrier of a substitution infers the domain type."]
            #data_head InferType for #data_app #user_where {
                type Type = #as_type;
            }

            #[doc = "The carrier's inherent accessors wrap and unwrap the stored value without any type-level overhead."]
            #data_head #data_app #user_where {
                #[doc = "Wraps `inner` into a carrier."]
                pub const fn new(inner: I) -> Self {
                    #new_value
                }

                #[doc = "Unwraps the carrier into its stored value."]
                pub fn into_inner(self) -> I {
                    self.0
                }

                #[doc = "Borrows the stored value."]
                pub fn as_inner(&self) -> &I {
                    &self.0
                }

                #[doc = "Mutably borrows the stored value."]
                pub fn as_inner_mut(&mut self) -> &mut I {
                    &mut self.0
                }
            }

            #[doc = "A carrier dereferences to its stored value."]
            #data_head ::core::ops::Deref for #data_app #user_where {
                type Target = I;

                fn deref(&self) -> &I {
                    &self.0
                }
            }

            #[doc = "A carrier mutably dereferences to its stored value."]
            #data_head ::core::ops::DerefMut for #data_app #user_where {
                fn deref_mut(&mut self) -> &mut I {
                    &mut self.0
                }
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
