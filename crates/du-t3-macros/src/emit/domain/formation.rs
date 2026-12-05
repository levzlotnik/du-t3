//! The uniform `pub mod formation` shared by `zenum`, `zstruct`, and
//! `decl zfn`: the seal, the gate, and the type former with its DTT
//! registrations.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::emit::render::{impl_head, phantom_tuple};
use crate::tokens::app;

/// Emit the uniform `pub mod formation` submodule shared by `zenum`,
/// `zstruct`, and `decl zfn`, including the `Dtt::Meta::Interface` and
/// `Dtt::IsDtt<Dtt::MetaKind::{Kind}>` registrations on `AsType`;
/// `where_clause` (empty or `where ...`) rides on the type former and its
/// impls. `phantoms` mirrors `names` with lifetime parameters spelled `&'a ()`
/// for the `PhantomData` payload.
pub fn emit_formation_mod(
    dom_str: &str,
    dom_span: Span,
    member_kind: &str,
    meta_kind: &str,
    decl: &TokenStream,
    names: &[TokenStream],
    phantoms: &[TokenStream],
    where_clause: &TokenStream,
) -> TokenStream {
    let as_type = app(quote! { AsType }, names);
    let head = impl_head(decl);
    let kind_ident = Ident::new(meta_kind, dom_span);
    let as_type_struct = if names.is_empty() {
        quote_spanned! { dom_span =>
            #[doc = "The type former."]
            pub struct AsType #where_clause;
        }
    } else {
        let tuple = phantom_tuple(phantoms);
        quote_spanned! { dom_span =>
            #[doc = "The type former, parameterized by the domain type parameters."]
            pub struct AsType<#decl>(::core::marker::PhantomData<fn() -> #tuple>) #where_clause;
        }
    };
    let as_type_impl = quote_spanned! { dom_span =>
        #[doc = "The former is a type."]
        #head Type for #as_type #where_clause {}

        #[doc = "The former carries its DTT meta-kind."]
        #head Dtt::Meta::Interface for #as_type #where_clause {
            type Kind = Dtt::MetaKind::#kind_ident;
        }

        #[doc = "The former registers with the uniform DTT discovery trait."]
        #head Dtt::IsDtt<Dtt::MetaKind::#kind_ident> for #as_type #where_clause {}
    };
    let formation_doc = format!(
        "The formation position of {dom_str}: the seal, the gate, and the type former."
    );
    let seal_mod_doc = format!("The domain seal — AsTrait points are exactly the {member_kind}.");
    let seal_trait_doc = format!("The seal trait: implemented only by this domain's {member_kind}.");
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
