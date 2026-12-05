//! `zstruct` record-item renderers: the trait-position declaration and the
//! forwarding implementation through the interface witness.

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

use crate::analyze::fn_param_names;
use crate::syntax::StructItem;

/// Render one record item's trait-position declaration.
pub fn struct_item_decl(i: &StructItem) -> TokenStream {
    match i {
        StructItem::Type { name, bound } => quote_spanned! { name.span() => type #name: #bound; },
        StructItem::Const { name, ty } => quote_spanned! { name.span() => const #name: #ty; },
        StructItem::Fn { name, sig } => quote_spanned! { name.span() => fn #name #sig; },
    }
}

/// Render one record item's forwarding implementation through `I::`.
pub fn struct_item_forward(i: &StructItem) -> Result<TokenStream, (Span, String)> {
    match i {
        StructItem::Type { name, .. } => Ok(quote_spanned! { name.span() => type #name = I::#name; }),
        StructItem::Const { name, ty } => {
            Ok(quote_spanned! { name.span() => const #name: #ty = I::#name; })
        }
        StructItem::Fn { name, sig } => {
            let params = fn_param_names(sig).map_err(|e| (name.span(), e))?;
            Ok(quote_spanned! { name.span() => fn #name #sig { I::#name(#(#params),*) } })
        }
    }
}
