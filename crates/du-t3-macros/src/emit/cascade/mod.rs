//! `Eval`-free + `CanCall` cascade emission: standalone `zfn`, `zfn as Sig`,
//! `_match_k`, `_block_k`, and `_struct_k`.

mod carrier;
mod match_;
mod pi_impl;
mod traits;

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};

use crate::emit::meta::{meta_const, zfn_marker};
use crate::emit::render::{decls_with_lifetimes, impl_head_spanned, life_names, module_allow, where_ts};
use crate::ir::{CascadeBody, CascadeSpec, ChildMod};
use crate::lower::LoweredZfn;
use crate::tokens::app;

/// Emit one lowered `zfn` or `zfn as Sig`.
pub fn emit_lowered_zfn(lowered: &LoweredZfn) -> TokenStream {
    match lowered {
        LoweredZfn::Standalone(spec) => emit_cascade(spec),
        LoweredZfn::PiImpl(spec) => pi_impl::emit_pi_impl(spec),
    }
}

/// Emit one child helper module (`_match_k`, `_block_k`, or `_struct_k`).
pub(crate) fn emit_child_mod(child: &ChildMod) -> TokenStream {
    match child {
        ChildMod::Match(m) => match_::emit_match_capture(m),
        ChildMod::Block(b) => carrier::emit_block(b),
        ChildMod::Carrier(c) => carrier::emit_carrier(c),
    }
}

/// Emit one standalone `zfn` module from `CascadeSpec`.
pub fn emit_cascade(spec: &CascadeSpec) -> TokenStream {
    let attrs = &spec.attrs;
    let name = &spec.name;
    let span = spec.span;
    let lint = module_allow();
    let scope_imports = traits::scope_imports(&spec.nesting, name);
    let use_items: Vec<TokenStream> = spec.uses.iter().map(|u| quote! { use #u; }).collect();
    let meta = meta_const(span, &spec.meta);

    let pairs = spec.telescope.as_pairs();
    let decl = decls_with_lifetimes(&spec.telescope.lifetimes, &pairs);
    let life_args = life_names(&spec.telescope.lifetimes);
    let mut arg_names: Vec<TokenStream> = life_args.clone();
    arg_names.extend(spec.telescope.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));
    let input_args_app = app(quote! { InputArgs }, &arg_names);
    let plain_where = where_ts(&spec.input_plain_preds);
    let marker = zfn_marker(span, &decl, &input_args_app, &plain_where);

    let trait_block = traits::emit_standalone_traits(spec);

    let impl_compute_ref = app(quote! { ImplCompute }, &life_args);
    let domain_ref = app(quote! { Domain }, &life_args);
    let impl_head = impl_head_spanned(&decl, span);

    let (impl_compute, top_match_mod) = match &spec.body {
        CascadeBody::Direct {
            span: bspan,
            expr,
            obligs,
            precond_assigns,
        } => {
            let mut all_preds = spec.input_plain_preds.clone();
            all_preds.extend(obligs.iter().cloned());
            let all_preds = crate::analyze::dedup_obligs(all_preds);
            let body_where = where_ts(&all_preds);
            let pin_items: Vec<TokenStream> = precond_assigns
                .iter()
                .map(|(n, b)| quote! { type #n = #b; })
                .collect();
            let head = impl_head_spanned(&decl, *bspan);
            let ic = quote_spanned! { *bspan =>
                #[doc = "The body computation."]
                #head #impl_compute_ref for #input_args_app #body_where {
                    #(#pin_items)*
                    type _Ret = #expr;
                }
            };
            (ic, TokenStream::new())
        }
        CascadeBody::Match {
            span: mspan,
            scrut_expr,
            dom_has_elim,
            matcher_args,
            in_domain_args,
            obligs,
            precond_names,
            match_mod,
        } => {
            let mod_ident = &match_mod.mod_name;
            let matcher_app = app(quote! { #mod_ident::Matcher }, matcher_args);
            let elim = quote! { <#scrut_expr as #dom_has_elim>::Elim<#matcher_app> };
            let in_dom_app = app(quote! { #mod_ident::InDomain }, in_domain_args);
            let match_domain_ref = app(quote! { #mod_ident::Domain }, &life_args);
            let mut all_preds = spec.input_plain_preds.clone();
            all_preds.extend(traits::pin_wf_obligs(&spec.ret.preconds));
            all_preds.extend(obligs.iter().cloned());
            let ret_needs_in_domain = !spec.ret.preconds.is_empty()
                || crate::analyze::token_occurs("Self", &spec.ret.self_bound);
            let elim_pred = if ret_needs_in_domain {
                quote! { #elim: #in_dom_app }
            } else {
                quote! { #elim: #match_domain_ref }
            };
            all_preds.push(crate::analyze::Oblig { pred: elim_pred });
            let all_preds = crate::analyze::dedup_obligs(all_preds);
            let body_where = where_ts(&all_preds);
            let pin_items: Vec<TokenStream> = precond_names
                .iter()
                .map(|n| quote! { type #n = <#elim as #match_domain_ref>::#n; })
                .collect();
            let head = impl_head_spanned(&decl, *mspan);
            let ic = quote_spanned! { *mspan =>
                #[doc = "The body computation, delegating through the match capture."]
                #head #impl_compute_ref for #input_args_app #body_where {
                    #(#pin_items)*
                    type _Ret = <#elim as #match_domain_ref>::Out;
                }
            };
            let mm = match_::emit_match_capture(match_mod);
            (ic, mm)
        }
    };

    let mut dom_preds = vec![crate::analyze::Oblig {
        pred: quote! { Self: #impl_compute_ref },
    }];
    dom_preds.extend(spec.input_plain_preds.iter().cloned());
    let dom_where = where_ts(&crate::analyze::dedup_obligs(dom_preds));
    let domain_pin_forwards: Vec<TokenStream> = spec
        .ret
        .preconds
        .iter()
        .map(|p| {
            let pn = &p.name;
            quote! { type #pn = <Self as #impl_compute_ref>::#pn; }
        })
        .collect();

    let domain_impl = quote_spanned! { span =>
        #[doc = "Every computed input bundle is in the function's public domain."]
        #impl_head #domain_ref for #input_args_app #dom_where {
            #(#domain_pin_forwards)*
            type Out = <Self as #impl_compute_ref>::_Ret;
        }
    };

    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();
    let module_doc = format!(
        "The {name} clause-function: lowered into the Eval-free CanCall trait cascade."
    );

    quote_spanned! { span =>
        #attrs
        #[doc = #module_doc]
        #lint
        pub mod #name {
            #scope_imports
            #(#use_items)*

            #meta

            #trait_block

            #marker

            #impl_compute

            #domain_impl

            #top_match_mod

            #(#child_mods)*
        }
    }
}
