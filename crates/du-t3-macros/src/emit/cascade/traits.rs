//! Shared cascade helpers: scope forwarding imports and ABI identifier
//! minting.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::convention::names;
use crate::ir::ScopeNesting;

/// Mint an identifier from a fixed ABI name in `convention::names`.
pub(crate) fn abi_ident(name: &str) -> Ident {
    Ident::new(name, Span::call_site())
}

/// Emit the scope-import preamble and `__scope` / `__fn` forwarding aliases
/// for a module at `nesting`.
pub(crate) fn scope_imports(nesting: &ScopeNesting, module: &Ident) -> TokenStream {
    let scope_id = abi_ident(names::SCOPE_ALIAS);
    let fn_id = abi_ident(names::FN_ALIAS);
    match nesting {
        ScopeNesting::TopLevel => quote! {
            use super::*;
            #[allow(unused_imports)]
            use super as #scope_id;
            #[allow(unused_imports)]
            use self as #fn_id;
        },
        ScopeNesting::InDomain { dom } => quote! {
            use super::super::*;
            #[allow(unused_imports)]
            use super::super::#dom;
            #[allow(unused_imports)]
            use super::#module as #module;
            #[allow(unused_imports)]
            use super::super as #scope_id;
            #[allow(unused_imports)]
            use self as #fn_id;
        },
        ScopeNesting::Child => quote! {
            use super::#fn_id::*;
            #[allow(unused_imports)]
            use super::#scope_id;
            #[allow(unused_imports)]
            use super::#fn_id;
        },
    }
}
