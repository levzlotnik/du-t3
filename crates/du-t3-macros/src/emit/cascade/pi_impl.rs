//! `zfn as Sig[<Args...>]` emission: orphan-safe `Witness`, `Sig::Interface`,
//! `AsTerm`, local `InputArgs`, `Sig::Input`, pinned `ImplCompute`,
//! `Sig::Domain`, `Carrier`, `CanCall`, and `Call`, with full support for
//! `match` / `let` / struct-literal bodies.

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{dedup_obligs, Oblig};
use crate::convention::names;
use crate::emit::cascade::traits::{abi_ident, pin_decls, scope_imports};
use crate::emit::cascade::{emit_child_mod, match_};
use crate::emit::meta::{meta_const, zfn_marker};
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, impl_head_spanned, life_decls, life_names,
    life_phantoms, module_allow, phantom_tuple, ts_decls, where_ts,
};
use crate::ir::{CascadeBody, PiImplSpec, TypeParam};
use crate::tokens::app;

/// Project `TypeParam` slice into `(Ident, TokenStream)` pairs.
fn pairs(params: &[TypeParam]) -> Vec<(Ident, TokenStream)> {
    params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
        .collect()
}

/// Emit one `zfn as Sig[<Args...>]` module from `PiImplSpec`.
pub(crate) fn emit_pi_impl(spec: &PiImplSpec) -> TokenStream {
    let attrs = &spec.attrs;
    let name = &spec.name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&spec.nesting, name);
    let use_items: Vec<TokenStream> = spec.uses.iter().map(|u| quote! { use #u; }).collect();
    let meta = meta_const(span, &spec.meta);

    let sig_path = &spec.sig_path;
    let lifetimes = &spec.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let iface_pairs = pairs(&spec.iface_impl_params);
    let iface_decl = decls_with_lifetimes(lifetimes, &iface_pairs);
    let iface_generics = angle(&iface_decl);
    let iface_head = impl_head(&iface_decl);

    let term_pairs = pairs(&spec.term_params);
    let term_decl = ts_decls(&term_pairs);
    let term_generics = angle(&term_decl);

    let all_pairs = pairs(&spec.input_args_params);
    let all_decl = decls_with_lifetimes(lifetimes, &all_pairs);
    let all_generics = angle(&all_decl);
    let all_head = impl_head(&all_decl);

    let mut all_names: Vec<TokenStream> = life_args.clone();
    all_names.extend(spec.input_args_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let input_args_app = app(quote! { InputArgs }, &all_names);
    let iface_ref = app(quote! { #sig_path::Interface }, &spec.sig_type_args);

    let witness_id = abi_ident(names::WITNESS);
    let mut lambda_args = spec.sig_type_args.clone();
    lambda_args.push(quote! { #witness_id });
    let lambda_app = app(quote! { #sig_path::Lambda }, &lambda_args);

    let sig_input_ref = app(quote! { #sig_path::Input }, &life_args);
    let sig_domain_ref = app(quote! { #sig_path::Domain }, &life_args);
    let sig_in_domain_ref = app(quote! { #sig_path::InDomain }, &spec.sig_in_domain_args);
    let impl_compute_ref = app(quote! { ImplCompute }, &life_args);
    let carrier_ref = app(quote! { Carrier }, &all_names);
    let can_call_ref = app(quote! { CanCall }, &all_names);

    let input_plain_where = where_ts(&spec.input_plain_preds);

    let mut sig_input_super_args = life_args.clone();
    for (cell, val) in &spec.pinned_sig_args {
        sig_input_super_args.push(quote! { #cell = #val });
    }
    let sig_input_pinned = app(quote! { #sig_path::Input }, &sig_input_super_args);

    let input_args_decl = if all_names.is_empty() {
        quote! { pub struct InputArgs #input_plain_where; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(spec.input_args_params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct InputArgs #all_generics (::core::marker::PhantomData<fn() -> #tuple>) #input_plain_where; }
    };

    let marker = zfn_marker(span, &all_decl, &input_args_app, &input_plain_where);

    let sig_input_assigns: Vec<TokenStream> = spec
        .sig_input_assigns
        .iter()
        .map(|(cell, val)| quote! { type #cell = #val; })
        .collect();

    let pins = pin_decls(&spec.ret.preconds);
    let ret_self = &spec.ret.self_bound;
    let ret_call = &spec.ret.call_bound;

    let pre_can_call_supers: Vec<TokenStream> = spec
        .ret
        .preconds
        .iter()
        .map(|p| {
            let c = &p.callee;
            app(quote! { #c::CanCall }, &p.can_call_args)
        })
        .collect();
    let pre_can_call_obligs: Vec<Oblig> = spec
        .ret
        .preconds
        .iter()
        .map(|p| {
            let c = &p.callee;
            let cc = app(quote! { #c::CanCall }, &p.raw_args);
            Oblig {
                pred: quote! { (): #cc },
            }
        })
        .collect();

    let mut base_preds = spec.input_plain_preds.clone();
    base_preds.extend(spec.user_plain_preds.iter().cloned());
    let base_preds = dedup_obligs(base_preds);
    let base_where = where_ts(&base_preds);

    let (impl_compute, top_match_mod) = match &spec.body {
        CascadeBody::Direct {
            span: bspan,
            expr,
            obligs,
            precond_assigns,
        } => {
            let mut body_preds = base_preds.clone();
            body_preds.extend(pre_can_call_obligs.iter().cloned());
            body_preds.extend(obligs.iter().cloned());
            let body_where = where_ts(&dedup_obligs(body_preds));
            let pin_assigns: Vec<TokenStream> = precond_assigns
                .iter()
                .map(|(n, b)| quote! { type #n = #b; })
                .collect();
            let head = impl_head_spanned(&all_decl, *bspan);
            let ic = quote_spanned! { *bspan =>
                #[doc = "The body computation."]
                #head #impl_compute_ref for #input_args_app #body_where {
                    #(#pin_assigns)*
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
            let mut body_preds = base_preds.clone();
            body_preds.extend(pre_can_call_obligs.iter().cloned());
            body_preds.extend(obligs.iter().cloned());
            body_preds.push(Oblig {
                pred: quote! { #elim: #in_dom_app },
            });
            let body_where = where_ts(&dedup_obligs(body_preds));
            let pin_forwards: Vec<TokenStream> = precond_names
                .iter()
                .map(|n| quote! { type #n = <#elim as #match_domain_ref>::#n; })
                .collect();
            let head = impl_head_spanned(&all_decl, *mspan);
            let ic = quote_spanned! { *mspan =>
                #[doc = "The body computation, delegating through the match capture."]
                #head #impl_compute_ref for #input_args_app #body_where {
                    #(#pin_forwards)*
                    type _Ret = <#elim as #match_domain_ref>::Out;
                }
            };
            let mm = match_::emit_match_capture(match_mod);
            (ic, mm)
        }
    };

    let mut dom_preds = vec![Oblig {
        pred: quote! { Self: #impl_compute_ref },
    }];
    dom_preds.extend(base_preds.iter().cloned());
    dom_preds.extend(pre_can_call_obligs.iter().cloned());
    let dom_where = where_ts(&dedup_obligs(dom_preds));

    let mut carrier_in_eq_args = all_names.clone();
    carrier_in_eq_args.push(quote! { In = #input_args_app });
    let carrier_in_eq = app(quote! { Carrier }, &carrier_in_eq_args);

    let mut sig_dom_with_out: Vec<TokenStream> = life_args.clone();
    for (cell, val) in &spec.sig_domain_eqs {
        sig_dom_with_out.push(quote! { #cell = #val });
    }
    sig_dom_with_out.push(quote! { Out = <Self as #can_call_ref>::Out });
    let sig_domain_pinned = app(quote! { #sig_path::Domain }, &sig_dom_with_out);

    let mut carrier_in_dom_args = all_names.clone();
    carrier_in_dom_args.push(quote! { In: #sig_domain_pinned });
    let carrier_in_dom = app(quote! { Carrier }, &carrier_in_dom_args);

    let mut can_call_supers: Vec<TokenStream> = vec![carrier_in_eq, carrier_in_dom];
    can_call_supers.extend(pre_can_call_supers);

    let mut cc_impl_preds = base_preds.clone();
    cc_impl_preds.extend(pre_can_call_obligs.iter().cloned());
    cc_impl_preds.push(Oblig {
        pred: quote! { #input_args_app: #sig_in_domain_ref },
    });
    let cc_impl_where = where_ts(&dedup_obligs(cc_impl_preds));

    let mut call_preds = vec![Oblig {
        pred: quote! { (): #can_call_ref },
    }];
    call_preds.extend(base_preds.iter().cloned());
    let call_where = where_ts(&dedup_obligs(call_preds));

    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();
    let module_doc = format!(
        "The {name} clause-function: implements the signature via an orphan-safe Witness and CanCall cascade."
    );

    quote_spanned! { span =>
        #attrs
        #[doc = #module_doc]
        #lint
        pub mod #name {
            #imports
            #(#use_items)*

            #meta

            #[doc = "The orphan-safe interface witness."]
            pub struct #witness_id;

            #iface_head #iface_ref for #witness_id {
                type InputArgs #term_generics = #input_args_app;
            }

            #[doc = "The clause-function as a term of the signature domain."]
            pub type AsTerm #iface_generics = #lambda_app;

            #[doc = "The local input bundle."]
            #input_args_decl

            #marker

            #all_head #sig_input_ref for #input_args_app #input_plain_where {
                #(#sig_input_assigns)*
            }

            #[doc = "The internal computation trait pinned to the signature's input."]
            pub trait ImplCompute #life_generics : #sig_input_pinned {
                #pins
                #[doc = "The computed result."]
                type _Ret: #ret_self;
            }

            #impl_compute

            #all_head #sig_domain_ref for #input_args_app #dom_where {
                type Out = <Self as #impl_compute_ref>::_Ret;
            }

            #[doc(hidden)]
            pub trait Carrier #all_generics #input_plain_where {
                #[doc = "The selected input bundle."]
                type In;
            }

            #all_head #carrier_ref for () #input_plain_where {
                type In = #input_args_app;
            }

            #[doc = "The public call judgement over the signature's domain."]
            pub trait CanCall #all_generics : #(#can_call_supers)+* #base_where {
                #[doc = "The call result."]
                type Out: #ret_call;
            }

            #all_head #can_call_ref for () #cc_impl_where {
                type Out = <#input_args_app as #sig_domain_ref>::Out;
            }

            #[doc = "The public direct-call alias."]
            pub type Call #all_generics #call_where = <() as #can_call_ref>::Out;

            #top_match_mod

            #(#child_mods)*
        }
    }
}
