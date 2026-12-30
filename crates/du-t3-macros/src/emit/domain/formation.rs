//! The uniform `pub mod formation` shared by `zenum` and `zstruct`: the seal,
//! the blanket-implemented gate, and the `Expr`/`NormalForm`-normalizing type
//! former with its `Type` registration.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{BoundMode, bound_implies_has_eval, is_type_bound, translate_bound};
use crate::emit::render::{decls_with_lifetimes, impl_head, life_names};
use crate::ir::DomainIndexTable;
use crate::syntax::LifetimeParam;
use crate::tokens::app;

/// Emit the uniform `pub mod formation` submodule shared by `zenum` and
/// `zstruct`, including `Expr`, `NormalForm` (normalizing `: Type` and
/// `NormalForm`-implying parameters/indices while leaving plain Rust params and
/// lifetimes intact), and `Type` on `AsType`.
#[allow(clippy::too_many_arguments)]
pub fn emit_formation_mod(
    dom_str: &str,
    dom_span: Span,
    member_kind: &str,
    expr_kind: &str,
    lifetimes: &[LifetimeParam],
    params: &[(Ident, TokenStream)],
    indices: &[(Ident, TokenStream)],
    phantoms: &[TokenStream],
    where_clause: &TokenStream,
    table: &DomainIndexTable,
) -> TokenStream {
    let mut all_unbounded: Vec<(Ident, TokenStream)> = Vec::new();
    let mut all_eval_pairs: Vec<(Ident, TokenStream)> = Vec::new();
    let mut all_names: Vec<TokenStream> = life_names(lifetimes);
    let mut eval_out_args: Vec<TokenStream> = life_names(lifetimes);

    for (n, b) in params {
        let ub = if crate::emit::domain::zstruct::has_maybe_sized(b) {
            quote! { ?Sized }
        } else {
            TokenStream::new()
        };
        all_unbounded.push((n.clone(), ub));
        all_names.push(quote! { #n });
        if is_type_bound(b) {
            all_eval_pairs.push((n.clone(), quote! { Type }));
            eval_out_args.push(quote! { Eval<#n> });
        } else if bound_implies_has_eval(b) {
            all_eval_pairs.push((n.clone(), quote! { HasEval }));
            eval_out_args.push(quote! { Eval<#n> });
        } else {
            all_eval_pairs.push((n.clone(), translate_bound(b, BoundMode::Canonical, Some(table))));
            eval_out_args.push(quote! { #n });
        }
    }

    for (n, b) in indices {
        all_unbounded.push((n.clone(), TokenStream::new()));
        all_names.push(quote! { #n });
        if bound_implies_has_eval(b) {
            all_eval_pairs.push((n.clone(), quote! { HasEval }));
            eval_out_args.push(quote! { Eval<#n> });
        } else {
            all_eval_pairs.push((n.clone(), translate_bound(b, BoundMode::RawValue, Some(table))));
            eval_out_args.push(quote! { #n });
        }
    }

    let struct_decl = decls_with_lifetimes(lifetimes, &all_unbounded);
    let eval_decl = decls_with_lifetimes(lifetimes, &all_eval_pairs);

    let struct_head = impl_head(&struct_decl);
    let eval_head = impl_head(&eval_decl);

    let as_type = app(quote! { AsType }, &all_names);
    let as_type_eval_out = app(quote! { AsType }, &eval_out_args);
    let expr_kind_ident = Ident::new(expr_kind, dom_span);

    let as_type_struct = if all_names.is_empty() {
        quote_spanned! { dom_span =>
            #[doc = "The type former."]
            pub struct AsType;
        }
    } else {
        quote_spanned! { dom_span =>
            #[doc = "The type former, parameterized by the domain parameters and indices."]
            pub struct AsType<#struct_decl>(::core::marker::PhantomData<(#(::core::marker::PhantomData<fn() -> #phantoms>),*)>);
        }
    };

    let as_type_impl = quote_spanned! { dom_span =>
        #[doc = "The former is an expression."]
        #struct_head Dtt::Expr for #as_type {
            type __DttExprKind = Dtt::ExprKind::#expr_kind_ident;
        }

        #[doc = "The former normalizes its type and evaluable arguments."]
        #eval_head Dtt::HasEval for #as_type #where_clause {
            type __NF = #as_type_eval_out;
        }

        #[doc = "The former is a type."]
        #eval_head Type for #as_type #where_clause {}
    };

    let formation_doc = format!(
        "The formation position of {dom_str}: the seal, the gate, and the type former."
    );
    let seal_mod_doc = format!("The domain seal — canonical values are exactly the {member_kind}.");
    let seal_trait_doc =
        format!("The seal trait: implemented only by this domain's {member_kind}.");
    let seal_diag_msg = format!(
        "`{{Self}}` cannot implement the `Sealed` trait of the `{dom_str}` domain: DTT domains are closed to external implementors"
    );
    let seal_diag_label = format!("`Sealed` is closed to types outside the `{dom_str}` domain");
    let seal_diag_note = format!(
        "only this domain's {member_kind} are `Sealed`, preserving the DTT closed-world invariant"
    );
    quote_spanned! { dom_span =>
        #[doc = #formation_doc]
        pub mod formation {
            use super::*;

            #[doc = #seal_mod_doc]
            pub(super) mod seal {
                #[doc = #seal_trait_doc]
                #[diagnostic::on_unimplemented(
                    message = #seal_diag_msg,
                    label = #seal_diag_label,
                    note = #seal_diag_note
                )]
                pub trait Sealed {}
            }

            #[doc = "The pub+sealed gate: public to name, sealed to implement."]
            pub trait Gate: seal::Sealed {}

            #[doc = "Every sealed constructor passes the gate."]
            impl<__T: seal::Sealed> Gate for __T {}

            #as_type_struct
            #as_type_impl
        }
    }
}
