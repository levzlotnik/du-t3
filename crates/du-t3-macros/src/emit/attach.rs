//! Emission for ad-hoc signature attachments:
//! `impl<...> [Name =] Zfn<...> as Sig<'a..., TypeCell = Expr>(TermCell, ...) [where ...];`

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};

use crate::convention::names as abi;
use crate::emit::render::{
    decls_with_lifetimes, impl_head_spanned, life_names, life_phantoms, phantom_tuple, ts_decls,
    where_ts,
};
use crate::ir::{AttachSpec, TypeParam};
use crate::tokens::app;

/// Project `TypeParam` slice into `(Ident, TokenStream)` pairs.
fn pairs(params: &[TypeParam]) -> Vec<(Ident, TokenStream)> {
    params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
        .collect()
}

/// Emit one ad-hoc signature attachment from `AttachSpec`.
pub fn emit_attach(spec: &AttachSpec) -> TokenStream {
    let attrs = &spec.attrs;
    let span = spec.span;
    let adapter = &spec.adapter_name;
    let lifetimes = &spec.lifetimes;
    let life_args = life_names(lifetimes);

    let iface_pairs = pairs(&spec.iface_params);
    let term_pairs = pairs(&spec.term_params);
    let all_pairs = pairs(&spec.all_params);

    let iface_decl = decls_with_lifetimes(lifetimes, &iface_pairs);
    let iface_head = impl_head_spanned(&iface_decl, span);
    let term_decl = ts_decls(&term_pairs);
    let term_generics = if term_decl.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#term_decl> }
    };

    let all_decl = decls_with_lifetimes(lifetimes, &all_pairs);
    let all_head = impl_head_spanned(&all_decl, span);

    let mut all_names: Vec<TokenStream> = life_args;
    all_names.extend(spec.all_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let mut all_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    all_phantoms.extend(spec.all_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let adapter_app = app(quote! { #adapter }, &all_names);
    let apply_where = where_ts(&spec.apply_preds);
    let eval_where = where_ts(&spec.eval_preds);

    let adapter_struct = if all_names.is_empty() {
        quote_spanned! { span =>
            #[doc(hidden)]
            #[allow(non_camel_case_types)]
            pub struct #adapter #apply_where;
        }
    } else {
        let tuple = phantom_tuple(&all_phantoms);
        quote_spanned! { span =>
            #[doc(hidden)]
            #[allow(non_camel_case_types)]
            pub struct #adapter<#all_decl>(::core::marker::PhantomData<fn() -> #tuple>) #apply_where;
        }
    };

    let sig_path = &spec.sig_path;
    let zfn_path = &spec.zfn_path;
    let sig_input_ref = app(quote! { #sig_path::Input }, &spec.sig_lifetimes);
    let return_check_id = Ident::new(abi::RETURN_CHECK, span);
    let sig_return_check_ref = app(quote! { #sig_path::#return_check_id }, &spec.sig_lifetimes);
    let apply_as_type_id = Ident::new(abi::APPLY_AS_TYPE, span);
    let sig_apply_as_type = app(quote! { #sig_path::#apply_as_type_id }, &spec.sig_iface_args);
    let sig_iface_ref = app(quote! { #sig_path::Interface }, &spec.sig_iface_args);

    let zfn_call_expr = app(quote! { #zfn_path::Call }, &spec.zfn_args);
    let input_assigns: Vec<TokenStream> = spec
        .sig_input_assigns
        .iter()
        .map(|(cell, expr)| quote! { type #cell = #expr; })
        .collect();

    let (handle_def, target_ty) = match &spec.handle {
        Some(h) => (
            quote_spanned! { span =>
                #attrs
                #[doc = "Local handle struct for this signature attachment."]
                pub struct #h;

                #[doc = "The attachment handle is a `Zfn` expression."]
                impl Dtt::Expr for #h {
                    type Kind = Dtt::ExprKind::Zfn;
                }
            },
            quote! { #h },
        ),
        None => {
            let as_term_id = Ident::new(abi::AS_TERM, span);
            (TokenStream::new(), quote! { #zfn_path::#as_term_id })
        }
    };

    quote_spanned! { span =>
        #handle_def

        #adapter_struct

        #all_head Dtt::Expr for #adapter_app #apply_where {
            type Kind = Dtt::ExprKind::PiApp;
        }

        #all_head InferType for #adapter_app #apply_where {
            type Type = #sig_apply_as_type;
        }

        #all_head #sig_input_ref for #adapter_app #apply_where {
            #(#input_assigns)*
        }

        #all_head Dtt::Eval for #adapter_app #eval_where {
            type Out = #zfn_call_expr;
        }

        #all_head #sig_return_check_ref for #adapter_app #eval_where {}

        #iface_head #sig_iface_ref for #target_ty {
            type Apply #term_generics = #adapter_app #apply_where;
        }
    }
}
