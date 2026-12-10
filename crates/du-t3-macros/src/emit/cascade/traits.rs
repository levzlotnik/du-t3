//! Shared cascade trait-block emission: `Input`, `InputArgs`, `InInput`,
//! `ImplCompute`, `Domain`, `InDomain`, `Carrier`, `CanCall`, `Call`, scope
//! forwarding imports, and precondition pin rendering.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::analyze::{dedup_obligs, Oblig};
use crate::convention::names;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, impl_head, life_decls, life_names,
    life_phantoms, phantom_tuple, where_ts,
};
use crate::ir::{CascadeSpec, Precond, ScopeNesting};
use crate::tokens::app;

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
            #[allow(unused_imports)]
            use super::#fn_id::*;
            #[allow(unused_imports)]
            use super::#scope_id;
            #[allow(unused_imports)]
            use super::#fn_id;
        },
    }
}

/// Emit `type __PreK: Callee::Domain + AssertEq<SelfBundle>;` declarations for
/// `ImplCompute` and `Domain`.
pub(crate) fn pin_decls(preconds: &[Precond]) -> TokenStream {
    let items: Vec<TokenStream> = preconds
        .iter()
        .map(|p| {
            let name = &p.name;
            let callee = &p.callee;
            let bundle = &p.self_bundle;
            quote! {
                #[doc = "Pinned return-bound precondition input bundle."]
                type #name: #callee::Domain + AssertEq<#bundle>;
            }
        })
        .collect();
    quote! { #(#items)* }
}

/// Emit `__PreK = PlainBundle` equalities for `InDomain` and `CanCall`'s
/// `Carrier` pin.
pub(crate) fn pin_eqs(preconds: &[Precond]) -> Vec<TokenStream> {
    preconds
        .iter()
        .map(|p| {
            let name = &p.name;
            let bundle = &p.plain_bundle;
            quote! { #name = #bundle }
        })
        .collect()
}

/// Emit `__PreK = Callee::InputArgs<CanCallArgs...>` equalities for `CanCall`'s
/// `Carrier<..., In: Domain<...>>` supertrait (referencing earlier
/// preconditions via `<Self as Inner::CanCall<...>>::Out`).
pub(crate) fn can_call_pin_eqs(preconds: &[Precond]) -> Vec<TokenStream> {
    preconds
        .iter()
        .map(|p| {
            let name = &p.name;
            let callee = &p.callee;
            let bundle = app(quote! { #callee::InputArgs }, &p.can_call_args);
            quote! { #name = #bundle }
        })
        .collect()
}

/// Emit `PlainBundle: Callee::Domain` well-formedness obligations for
/// `InDomain`.
pub(crate) fn pin_wf_obligs(preconds: &[Precond]) -> Vec<Oblig> {
    preconds
        .iter()
        .map(|p| {
            let callee = &p.callee;
            let bundle = &p.plain_bundle;
            Oblig {
                pred: quote! { #bundle: #callee::Domain },
            }
        })
        .collect()
}

/// Emit `Input`, `InputArgs`, `InInput`, `ImplCompute`, `Domain`, `InDomain`,
/// `Carrier`, `CanCall`, and `Call` for a standalone `zfn`.
pub(crate) fn emit_standalone_traits(spec: &CascadeSpec) -> TokenStream {
    let lifetimes = &spec.telescope.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let pairs = spec.telescope.as_pairs();
    let decl = decls_with_lifetimes(lifetimes, &pairs);
    let generics = angle(&decl);
    let head = impl_head(&decl);

    let mut arg_names: Vec<TokenStream> = life_args.clone();
    arg_names.extend(spec.telescope.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let mut name_eqs: Vec<TokenStream> = life_args.clone();
    name_eqs.extend(spec.telescope.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n = #n }
    }));

    let mut dom_eqs = name_eqs.clone();
    dom_eqs.extend(pin_eqs(&spec.ret.preconds));

    let input_id = abi_ident(names::INPUT);
    let input_args_id = abi_ident(names::INPUT_ARGS);
    let in_input_id = abi_ident(names::IN_INPUT);
    let impl_compute_id = abi_ident(names::IMPL_COMPUTE);
    let domain_id = abi_ident(names::DOMAIN);
    let in_domain_id = abi_ident(names::IN_DOMAIN);
    let carrier_id = abi_ident(names::CARRIER);
    let can_call_id = abi_ident(names::CAN_CALL);
    let call_id = abi_ident(names::CALL);

    let input_ref = app(quote! { #input_id }, &life_args);
    let input_eq_ref = app(quote! { #input_id }, &name_eqs);
    let input_args_app = app(quote! { #input_args_id }, &arg_names);
    let in_input_ref = app(quote! { #in_input_id }, &arg_names);
    let domain_ref = app(quote! { #domain_id }, &life_args);
    let domain_eq_ref = app(quote! { #domain_id }, &dom_eqs);
    let in_domain_ref = app(quote! { #in_domain_id }, &arg_names);
    let carrier_ref = app(quote! { #carrier_id }, &arg_names);
    let can_call_ref = app(quote! { #can_call_id }, &arg_names);

    let input_types: Vec<TokenStream> = spec
        .telescope
        .params
        .iter()
        .zip(spec.self_input_bounds.iter())
        .map(|(p, b)| {
            let bound = b.clone().unwrap_or_default();
            assoc_type_decl(&p.name, &bound, p.name.span())
        })
        .collect();

    let input_assigns: Vec<TokenStream> = spec
        .telescope
        .params
        .iter()
        .map(|p| {
            let n = &p.name;
            quote! { type #n = #n; }
        })
        .collect();

    let plain_where = where_ts(&spec.input_plain_preds);

    let mut in_domain_obligs = spec.input_plain_preds.clone();
    in_domain_obligs.extend(pin_wf_obligs(&spec.ret.preconds));
    let in_domain_obligs = dedup_obligs(in_domain_obligs);
    let in_domain_where = where_ts(&in_domain_obligs);

    let input_args_decl = if arg_names.is_empty() {
        quote! { pub struct InputArgs #plain_where; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(spec.telescope.params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct InputArgs #generics (::core::marker::PhantomData<fn() -> #tuple>) #plain_where; }
    };

    let d_ident = Ident::new("__D", Span::call_site());
    let mut in_input_impl_pairs = pairs.clone();
    in_input_impl_pairs.push((d_ident.clone(), input_eq_ref.clone()));
    let in_input_impl_head = impl_head(&decls_with_lifetimes(lifetimes, &in_input_impl_pairs));

    let mut in_domain_impl_pairs = pairs;
    in_domain_impl_pairs.push((d_ident.clone(), domain_eq_ref.clone()));
    let in_domain_impl_head = impl_head(&decls_with_lifetimes(lifetimes, &in_domain_impl_pairs));

    let pins = pin_decls(&spec.ret.preconds);
    let ret_self = &spec.ret.self_bound;
    let ret_call = &spec.ret.call_bound;

    let mut carrier_in_eq_args = arg_names.clone();
    carrier_in_eq_args.push(quote! { In = #input_args_app });
    let carrier_in_eq = app(quote! { Carrier }, &carrier_in_eq_args);

    let mut dom_with_out = name_eqs.clone();
    dom_with_out.extend(can_call_pin_eqs(&spec.ret.preconds));
    dom_with_out.push(quote! { Out = <Self as #can_call_ref>::Out });
    let domain_with_out = app(quote! { Domain }, &dom_with_out);

    let mut carrier_in_dom_args = arg_names.clone();
    carrier_in_dom_args.push(quote! { In: #domain_with_out });
    let carrier_in_dom = app(quote! { Carrier }, &carrier_in_dom_args);

    let mut can_call_supers: Vec<TokenStream> = vec![carrier_in_eq, carrier_in_dom];
    for p in &spec.ret.preconds {
        let callee = &p.callee;
        let cc = app(quote! { #callee::CanCall }, &p.can_call_args);
        can_call_supers.push(cc);
    }

    let mut impl_cc_obligs = in_domain_obligs;
    for p in &spec.ret.preconds {
        let callee = &p.callee;
        let cc = app(quote! { #callee::CanCall }, &p.raw_args);
        impl_cc_obligs.push(Oblig {
            pred: quote! { (): #cc },
        });
    }
    if spec.ret.preconds.is_empty() {
        impl_cc_obligs.push(Oblig {
            pred: quote! { #input_args_app: #domain_eq_ref },
        });
    } else {
        impl_cc_obligs.push(Oblig {
            pred: quote! { #input_args_app: #in_domain_ref },
        });
    }
    let impl_cc_where = where_ts(&dedup_obligs(impl_cc_obligs));

    let mut call_obligs = vec![Oblig {
        pred: quote! { (): #can_call_ref },
    }];
    call_obligs.extend(spec.input_plain_preds.iter().cloned());
    let call_where = where_ts(&dedup_obligs(call_obligs));

    quote! {
        #[doc = "The input telescope."]
        pub trait #input_id #life_generics {
            #(#input_types)*
        }

        #[doc = "The input bundle."]
        #input_args_decl

        #head #input_ref for #input_args_app #plain_where {
            #(#input_assigns)*
        }

        #[doc = "The positional input judgement."]
        pub trait #in_input_id #generics : #input_eq_ref #plain_where {}

        #in_input_impl_head #in_input_ref for #d_ident #plain_where {}

        #[doc = "The internal computation trait."]
        pub trait #impl_compute_id #life_generics : #input_ref {
            #pins
            #[doc = "The computed result."]
            type _Ret: #ret_self;
        }

        #[doc = "The public domain trait."]
        pub trait #domain_id #life_generics : #input_ref {
            #pins
            #[doc = "The result at this input."]
            type Out: #ret_self;
        }

        #[doc = "The positional domain judgement."]
        pub trait #in_domain_id #generics : #domain_eq_ref #in_domain_where {}

        #in_domain_impl_head #in_domain_ref for #d_ident #in_domain_where {}

        #[doc(hidden)]
        pub trait #carrier_id #generics #plain_where {
            #[doc = "The selected input bundle."]
            type In;
        }

        #head #carrier_ref for () #plain_where {
            type In = #input_args_app;
        }

        #[doc = "The public call judgement (body-internal calls never appear here)."]
        pub trait #can_call_id #generics : #(#can_call_supers)+* #plain_where {
            #[doc = "The call result."]
            type Out: #ret_call;
        }

        #head #can_call_ref for () #impl_cc_where {
            type Out = <#input_args_app as #domain_ref>::Out;
        }

        #[doc = "The public call alias."]
        pub type #call_id #generics #call_where = <() as #can_call_ref>::Out;
    }
}
