//! `zstruct` elimination module: the motive family, the single data arm at the
//! interface witness, and the eliminator.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

/// The token inputs of a `zstruct` elimination module.
pub struct ElimConfig<'a> {
    /// The domain's generic parameter list (`<...>` or empty).
    pub generics: &'a TokenStream,
    /// `Motive<Params...>`.
    pub motive: &'a TokenStream,
    /// `Matcher<Params...>`.
    pub matcher: &'a TokenStream,
    /// `HasElim<Params...>`.
    pub has_elim: &'a TokenStream,
    /// `Interface<Params...>`.
    pub iface_ref: &'a TokenStream,
    /// `Data<Params..., I>`.
    pub data_app: &'a TokenStream,
    /// The explicit `where` clause (empty or `where ...`).
    pub user_where: &'a TokenStream,
}

/// Emit the `elim` submodule of a `zstruct`.
pub fn emit_elim_mod(c: &ElimConfig<'_>) -> TokenStream {
    let ElimConfig {
        generics,
        motive,
        matcher,
        has_elim,
        iface_ref,
        data_app,
        user_where,
    } = c;
    let i_ident = Ident::new("I", Span::call_site());
    let elim_m_ident = Ident::new("__M", Span::call_site());
    quote! {
        #[doc = "The elimination position: the motive, the matcher record with the inlined data arm, and the eliminator."]
        pub mod elim {
            use super::*;

            #[doc = "The motive family over points of the domain."]
            pub trait Motive #generics : Dtt::Motive #user_where {
                #[doc = "The motive's value at a point."]
                type At<P: #has_elim>: Type;
            }

            #[doc = "The match arms record: the single data arm, at the interface witness."]
            pub trait Matcher #generics : Dtt::Matcher #user_where {
                #[doc = "The matcher's motive."]
                type Motive: #motive;

                #[doc = "The data arm."]
                type Data<#i_ident: #iface_ref>: TypeCheck<<Self::Motive as #motive>::At<#data_app>>;
            }

            #[doc = "The eliminator: every point of the domain eliminates."]
            pub trait HasElim #generics : Dtt::HasElim + Sized #user_where {
                #[doc = "The eliminator's output, checked at the motive's value on Self."]
                type Elim<#elim_m_ident: #matcher>: TypeCheck<<#elim_m_ident::Motive as #motive>::At<Self>>;
            }
        }
    }
}
