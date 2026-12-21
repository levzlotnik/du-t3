//! The auto-emitted `AsDynTrait` of a `zstruct`: every dyn-compatible record
//! method, plus a blanket impl for every `Canonical` point, so a domain's
//! runtime methods dispatch through `&dyn Dom::AsDynTrait<...>` and
//! `Box<dyn Dom::AsDynTrait<...>>`.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use crate::analyze::{fn_forward, fn_has_generics, fn_mentions_self};
use crate::emit::domain::zstruct::data::DataConfig;
use crate::emit::domain::zstruct::items::{decl_sig, struct_item_decl};
use crate::emit::render::impl_head;
use crate::syntax::StructItem;
use crate::tokens::app;

/// Whether a record item is dyn-compatible: a `&self` / `&mut self` method
/// with no generic parameters whose signature never mentions `Self`.
fn dyn_compatible(i: &StructItem) -> bool {
    let StructItem::Fn { sig, .. } = i else {
        return false;
    };
    let has_ref_receiver = fn_forward(sig).is_ok_and(|(receiver, _)| receiver.is_ref());
    has_ref_receiver && !fn_has_generics(sig) && !fn_mentions_self(sig)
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
    let methods: Vec<&StructItem> = items.iter().filter(|i| dyn_compatible(i)).collect();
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

    let mut impls: Vec<TokenStream> = Vec::new();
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
            #(#declarations)*
        }

        #[doc = "Every canonical record point has the object-safe runtime view."]
        #head #as_dyn for #t #user_where {
            #(#impls)*
        }
    }
}
