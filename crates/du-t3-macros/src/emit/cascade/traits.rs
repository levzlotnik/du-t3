//! Shared cascade helpers: scope forwarding imports and ABI identifier minting.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::convention::names;
use crate::ir::ScopeNesting;

/// Mint an identifier from a fixed ABI name in `convention::names`.
pub(crate) fn abi_ident(name: &str) -> Ident {
    Ident::new(name, Span::call_site())
}

/// Emit the scope-import preamble and `__scope` / `__fn` forwarding aliases
/// for a compute module or child helper module at `nesting`.
pub(crate) fn scope_imports(nesting: &ScopeNesting, fn_name: &Ident) -> TokenStream {
    let scope_id = abi_ident(names::SCOPE_ALIAS);
    let fn_id = abi_ident(names::FN_ALIAS);
    let fn_cc = quote::format_ident!("{}{}", fn_name, names::CAN_CALL_SUFFIX);
    let fn_le = quote::format_ident!("{}{}", fn_name, names::LOCAL_EVAL_SUFFIX);
    match nesting {
        ScopeNesting::TopLevel => quote! {
            use super::*;
            #[allow(unused_imports)]
            pub use super::#fn_name as #fn_name;
            #[allow(unused_imports)]
            pub use super::#fn_cc as #fn_cc;
            #[allow(unused_imports)]
            pub use super::#fn_le as #fn_le;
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
            pub use super::#fn_name as #fn_name;
            #[allow(unused_imports)]
            pub use super::#fn_cc as #fn_cc;
            #[allow(unused_imports)]
            pub use super::#fn_le as #fn_le;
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
