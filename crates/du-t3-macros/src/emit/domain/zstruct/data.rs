//! `zstruct` data-carrier emission: `Interface`, `Intro`, the stateful
//! unbounded `Data` carrier (a `pub I` newtype that is zero-sized when `I` is),
//! its inherent accessors and derefs, the item-forwarding `Canonical` impl, and
//! the conversion-position `Elim` impl.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::emit::domain::zstruct::items::{struct_item_forward, struct_item_iface};
use crate::ir::DomainIndexTable;
use crate::syntax::StructItem;

/// The token inputs of the `zstruct` data-carrier items.
pub struct DataConfig<'a> {
    /// Span of the domain name.
    pub dom_span: Span,
    /// The domain's generic parameter list (`<'a, Params...>` or empty).
    pub generics: &'a TokenStream,
    /// The domain's generic declaration list without `I` (`'a, Params...` or empty).
    pub decl: &'a TokenStream,
    /// The domain's generic application arguments (`'a, Params...`).
    pub names: &'a [TokenStream],
    /// Unbounded `Data` generic declaration (`'a, Params..., I`).
    pub data_unbounded_decl: &'a TokenStream,
    /// `Data<Lifetimes..., Params..., I>`.
    pub data_app: &'a TokenStream,
    /// Optional second tuple field (`, PhantomData<fn() -> ...>`).
    pub data_phantom: &'a TokenStream,
    /// `impl<...>` head with completely unbounded generics.
    pub data_unbounded_head: &'a TokenStream,
    /// `impl<...>` head with domain param bounds and unbounded `I`.
    pub data_unbounded_i_head: &'a TokenStream,
    /// `impl<...>` head with domain param bounds and weak `I: Interface<...>`.
    pub data_weak_iface_head: &'a TokenStream,
    /// `impl<...>` head with domain param bounds and value-strengthened `I: Interface<..., Field: Value>`.
    pub data_iface_head: &'a TokenStream,
    /// `AsType<Lifetimes..., Params...>`.
    pub as_type: &'a TokenStream,
    /// `Intro<Lifetimes..., Params...>`.
    pub intro_trait: &'a TokenStream,
    /// `Canonical<Lifetimes..., Params...>`.
    pub canonical_trait: &'a TokenStream,
    /// The explicit `where` clause (empty or `where ...`).
    pub user_where: &'a TokenStream,
    /// The record items.
    pub items: &'a [StructItem],
    /// Same-block domain table.
    pub table: &'a DomainIndexTable,
}

/// Emit the `intro` submodule of a `zstruct`.
pub fn emit_intro_mod(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        dom_span,
        generics,
        names,
        data_unbounded_decl,
        data_app,
        data_phantom,
        data_unbounded_head,
        data_unbounded_i_head,
        data_iface_head,
        as_type,
        intro_trait,
        user_where,
        items,
        table,
        ..
    } = c;
    let mut cc_args: Vec<TokenStream> = names.to_vec();
    cc_args.push(quote! { I });
    let data_cc_app = crate::tokens::app(quote! { Data__CanCall }, &cc_args);
    let iface_decl_items: Vec<TokenStream> =
        items.iter().map(|i| struct_item_iface(i, table)).collect();
    let new_value = if data_phantom.is_empty() {
        quote_spanned! { *dom_span => Self(inner) }
    } else {
        quote_spanned! { *dom_span => Self(inner, ::core::marker::PhantomData) }
    };
    let data_cc_generics = {
        let inner: TokenStream = (*data_iface_head).clone().into_iter().skip(1).collect();
        inner
    };
    quote_spanned! { *dom_span =>
        #[doc = "The introduction position: the record interface, `Intro`, and the data carrier."]
        pub mod intro {
            use super::formation::seal;
            use super::*;

            #[doc = "The record interface: the items, as a trait. A method with a default body may be inherited by an impl."]
            pub trait Interface #generics : Dtt::Interface #user_where {
                #(#iface_decl_items)*
            }

            #[doc = "The introduction judgement for records."]
            pub trait Intro #generics : Dtt::Intro + InferType<Type = #as_type> #user_where {}

            #[doc = "The stateful data carrier of a record substitution: the stored runtime value and a phantom seal over the domain parameters. It is zero-sized whenever the stored value is."]
            #[repr(transparent)]
            pub struct Data<#data_unbounded_decl>(pub I #data_phantom);

            #[doc = "Uniform no-op call judgement for `Data` (data carriers evaluate unconditionally)."]
            pub trait Data__CanCall #data_cc_generics : Dtt::CanCompute #user_where {}

            #data_iface_head #data_cc_app for Dtt::Evaluator #user_where {}

            #[doc = "The carrier is an expression."]
            #data_unbounded_head Dtt::Expr for #data_app {
                type __DttExprKind = Dtt::ExprKind::ZstructData<#as_type>;
            }

            #[doc = "The carrier infers the domain type."]
            #data_unbounded_i_head InferType for #data_app #user_where {
                type Type = #as_type;
            }

            #[doc = "The carrier satisfies the introduction judgement."]
            #data_unbounded_i_head #intro_trait for #data_app #user_where {}

            #[doc = "The carrier is already in normal form when its witness implements `Interface`."]
            #data_iface_head HasEval for #data_app #user_where {
                type __NF = #data_app;
            }

            #[doc = "The carrier is sealed when its witness implements `Interface`."]
            #data_iface_head seal::Sealed for #data_app #user_where {}

            #[doc = "The carrier's inherent accessors wrap and unwrap the stored value without any type-level overhead."]
            #data_iface_head #data_app #user_where {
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
            #data_iface_head ::core::ops::Deref for #data_app #user_where {
                type Target = I;

                fn deref(&self) -> &I {
                    &self.0
                }
            }

            #[doc = "A carrier mutably dereferences to its stored value."]
            #data_iface_head ::core::ops::DerefMut for #data_app #user_where {
                fn deref_mut(&mut self) -> &mut I {
                    &mut self.0
                }
            }
        }
    }
}

/// Emit the carrier's `Canonical` implementation, forwarding every item through
/// the interface witness.
pub fn emit_forward_impl(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        data_app,
        data_iface_head,
        canonical_trait,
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
        #[doc = "The canonical data carrier forwards all record items through its interface witness."]
        #data_iface_head #canonical_trait for #data_app #user_where {
            #(#forward_items)*
        }
    }
}

/// Emit the `conv` submodule of a `zstruct`.
pub fn emit_conv_mod(c: &DataConfig<'_>) -> TokenStream {
    let DataConfig {
        data_app,
        data_weak_iface_head: data_iface_head,
        user_where,
        ..
    } = c;
    let i_ident = Ident::new("I", Span::call_site());
    let elim_m_ident = Ident::new("__M", Span::call_site());
    let large_elim = crate::tokens::app(quote! { elim::large::Elim }, c.names);
    let large_matcher = crate::tokens::app(quote! { elim::large::Matcher }, c.names);
    let small_elim = crate::tokens::app(quote! { elim::small::Elim }, c.names);
    let small_matcher = crate::tokens::app(quote! { elim::small::Matcher }, c.names);
    quote! {
        #[doc = "The conversion position: the small and large eliminators on the carrier."]
        pub mod conv {
            use super::*;

            #[doc = "The carrier large-eliminates to its arm at the interface witness."]
            #data_iface_head #large_elim for #data_app #user_where {
                type Rec<#elim_m_ident: #large_matcher> = #elim_m_ident::Data<#i_ident>;
            }

            #[doc = "The carrier small-eliminates to its arm at the interface witness."]
            #data_iface_head #small_elim for #data_app #user_where {
                type Rec<#elim_m_ident: #small_matcher> = #elim_m_ident::Data<#i_ident>;
            }
        }
    }
}
