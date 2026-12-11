//! The uniform `pub mod formation` shared by `zenum`, `zstruct`, and
//! `decl zfn`: the seal, the gate, and the `Expr`/`Eval`-normalizing type
//! former with its DTT registrations.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{is_type_bound, split_scrut_type};
use crate::emit::render::{decls_with_lifetimes, impl_head, life_names, phantom_tuple};
use crate::syntax::LifetimeParam;
use crate::tokens::app;

/// Emit the uniform `pub mod formation` submodule shared by `zenum`,
/// `zstruct`, and `decl zfn`, including `Expr`, `Eval` (normalizing `: Type`
/// parameters and `AsTrait`-bounded indices while leaving non-DTT Rust params
/// intact), `Type`, and the `Dtt::Meta::Interface` / `Dtt::IsDtt`
/// registrations on `AsType`.
///
/// `struct AsType` keeps its type parameters unbounded so `AsType<T::__DttEvalOut, ...>`
/// stays acyclic under `Eval`; the surface bounds and `where_clause` ride on
/// `Eval`, `Type`, and the `Dtt` impls.
#[allow(clippy::too_many_arguments)]
pub fn emit_formation_mod(
    dom_str: &str,
    dom_span: Span,
    member_kind: &str,
    meta_kind: &str,
    lifetimes: &[LifetimeParam],
    params: &[(Ident, TokenStream)],
    indices: &[(Ident, TokenStream)],
    phantoms: &[TokenStream],
    where_clause: &TokenStream,
) -> TokenStream {
    let mut all_unbounded: Vec<(Ident, TokenStream)> = Vec::new();
    let mut all_eval_pairs: Vec<(Ident, TokenStream)> = Vec::new();
    let mut all_dtt_pairs: Vec<(Ident, TokenStream)> = Vec::new();
    let mut all_names: Vec<TokenStream> = life_names(lifetimes);
    let mut eval_out_args: Vec<TokenStream> = life_names(lifetimes);

    for (n, b) in params {
        all_unbounded.push((n.clone(), TokenStream::new()));
        all_eval_pairs.push((n.clone(), b.clone()));
        all_dtt_pairs.push((n.clone(), b.clone()));
        all_names.push(quote! { #n });
        if is_type_bound(b) {
            eval_out_args.push(quote! { <#n as Dtt::Eval>::__DttEvalOut });
        } else {
            eval_out_args.push(quote! { #n });
        }
    }

    for (n, b) in indices {
        all_unbounded.push((n.clone(), TokenStream::new()));
        all_dtt_pairs.push((n.clone(), b.clone()));
        all_names.push(quote! { #n });
        if split_scrut_type(b).is_some() {
            all_eval_pairs.push((n.clone(), quote! { Dtt::Eval }));
            eval_out_args.push(quote! { <#n as Dtt::Eval>::__DttEvalOut });
        } else {
            all_eval_pairs.push((n.clone(), b.clone()));
            eval_out_args.push(quote! { #n });
        }
    }

    let struct_decl = decls_with_lifetimes(lifetimes, &all_unbounded);
    let eval_decl = decls_with_lifetimes(lifetimes, &all_eval_pairs);
    let dtt_decl = decls_with_lifetimes(lifetimes, &all_dtt_pairs);

    let struct_head = impl_head(&struct_decl);
    let eval_head = impl_head(&eval_decl);
    let dtt_head = impl_head(&dtt_decl);

    let as_type = app(quote! { AsType }, &all_names);
    let as_type_eval_out = app(quote! { AsType }, &eval_out_args);
    let kind_ident = Ident::new(meta_kind, dom_span);
    let expr_kind_ident = Ident::new(
        match meta_kind {
            "Zenum" => "Zenum",
            "Zstruct" => "Zstruct",
            "DeclZfn" => "Pi",
            other => other,
        },
        dom_span,
    );

    let as_type_struct = if all_names.is_empty() {
        quote_spanned! { dom_span =>
            #[doc = "The type former."]
            pub struct AsType;
        }
    } else {
        let tuple = phantom_tuple(phantoms);
        quote_spanned! { dom_span =>
            #[doc = "The type former, parameterized by the domain type parameters."]
            pub struct AsType<#struct_decl>(::core::marker::PhantomData<fn() -> #tuple>);
        }
    };

    let as_type_impl = quote_spanned! { dom_span =>
        #[doc = "The former is an expression."]
        #struct_head Dtt::Expr for #as_type {
            type __DttExprKind = Dtt::ExprKind::#expr_kind_ident;
        }

        #[doc = "The former normalizes its type and indexed arguments."]
        #eval_head Dtt::Eval for #as_type #where_clause {
            type __DttEvalOut = #as_type_eval_out;
        }

        #[doc = "The former is a type."]
        #eval_head Type for #as_type #where_clause {}

        #[doc = "The former carries its DTT meta-kind."]
        #dtt_head Dtt::Meta::Interface for #as_type #where_clause {
            type Kind = Dtt::MetaKind::#kind_ident;
        }

        #[doc = "The former registers with the uniform DTT discovery trait."]
        #dtt_head Dtt::IsDtt<Dtt::MetaKind::#kind_ident> for #as_type #where_clause {}
    };

    let formation_doc = format!(
        "The formation position of {dom_str}: the seal, the gate, and the type former."
    );
    let seal_mod_doc = format!("The domain seal — AsTrait points are exactly the {member_kind}.");
    let seal_trait_doc =
        format!("The seal trait: implemented only by this domain's {member_kind}.");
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
