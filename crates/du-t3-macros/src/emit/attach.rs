//! Emission for Pi signature attachments:
//! `impl[<...>] zfn SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgs...>] for [Adapter =] TargetExpr [where ...];`

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{BoundMode, translate_bound, translate_where_pred};
use crate::convention::names as abi;
use crate::emit::render::{decls_with_lifetimes, impl_head_spanned, where_ts};
use crate::ir::DomainIndexTable;
use crate::syntax::Attach;
use crate::tokens::{app, path_ts};

/// Emit the `impl Sig::Interface<...> for Target` item (plus a local adapter
/// struct when `for Adapter = Expr` is used).
pub fn emit_attach(a: &Attach, table: &DomainIndexTable) -> TokenStream {
    let span = a.span;
    let attrs = &a.attrs;
    let sig = path_ts(&a.sig_path);

    let pairs: Vec<_> = a
        .params
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                translate_bound(&p.bound, BoundMode::Verbatim, Some(table)),
            )
        })
        .collect();
    let decl = decls_with_lifetimes(&a.lifetimes, &pairs);
    let head = impl_head_spanned(&decl, span);

    let targ_vals: Vec<TokenStream> = a.sig_targs.iter().map(|(_, v)| v.clone()).collect();
    let iface_ref = app(quote! { #sig::Interface }, &targ_vals);

    let mut apply_params: Vec<TokenStream> = Vec::with_capacity(a.iarg_names.len());
    let mut prev_args: Vec<TokenStream> = targ_vals.clone();
    for (k, aname) in a.iarg_names.iter().enumerate() {
        let arg_trait = format_ident!("{}{}", abi::PI_ARG_PREFIX, k);
        let arg_ref = app(quote! { #sig::intro::#arg_trait }, &prev_args);
        apply_params.push(quote! { #aname: #arg_ref });
        prev_args.push(quote! { #aname });
    }
    let aw_id = format_ident!("{}", abi::PI_APPLY_WHERE);
    let aw_ref = app(quote! { #sig::intro::#aw_id }, &prev_args);

    let idx_assigns: Vec<TokenStream> = a
        .sig_indices
        .iter()
        .map(|(k, v)| quote! { type #k = #v; })
        .collect();

    let where_obs: Vec<_> = a
        .where_preds
        .iter()
        .map(|wp| crate::analyze::Oblig {
            pred: translate_where_pred(wp, BoundMode::Verbatim, Some(table)),
        })
        .collect();
    let impl_where = where_ts(&where_obs);

    let target_expr = &a.target_expr;

    let mut lam_segs = a.target_path.clone();
    let last = lam_segs.last_mut().expect("non-empty target path");
    *last = format_ident!("{}{}", last, abi::LAMBDA_SUFFIX);
    let target_lambda = path_ts(&lam_segs);

    let (adapter_def, impl_target) = if let Some(adapter) = &a.adapter {
        let mut unit_args: Vec<TokenStream> = a
            .sig_targs
            .iter()
            .map(|(_, v)| {
                let first_is_quote = matches!(
                    v.clone().into_iter().next(),
                    Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '\''
                );
                if first_is_quote {
                    quote! { 'static }
                } else {
                    quote! { Unit::AsType }
                }
            })
            .collect();
        for _ in &a.sig_indices {
            unit_args.push(quote! { Unit::AsType });
        }
        let sig_as_type_unit = app(quote! { #sig::AsType }, &unit_args);
        let def = quote_spanned! { span =>
            #attrs
            #[allow(non_camel_case_types)]
            pub struct #adapter;
            impl Dtt::Expr for #adapter {
                type __DttExprKind = Dtt::ExprKind::PiAdapter<#sig_as_type_unit, #target_lambda>;
            }
        };
        (def, quote! { #adapter })
    } else {
        (TokenStream::new(), target_lambda)
    };

    quote_spanned! { span =>
        #adapter_def

        #head #iface_ref for #impl_target #impl_where {
            #(#idx_assigns)*
            type Apply<#(#apply_params),*> = #target_expr
            where
                Dtt::Evaluator: #aw_ref;
        }
    }
}
