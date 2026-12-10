//! Emission for `decl zfn` first-class function signatures: uniform
//! `{formation, intro::{Interface, Lambda}, elim, conv}` domain contract plus
//! the `Eval`-free positional `Input` / `InInput` / `Domain` / `InDomain` /
//! `Apply` ABI.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::convention::names as abi;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, impl_head, life_decls, life_names,
    life_phantoms, module_allow, phantom_tuple, ts_decls, where_ts,
};
use crate::ir::{PiSigSpec, TypeParam};
use crate::tokens::app;

/// Project `TypeParam` slice into `(Ident, TokenStream)` pairs.
fn pairs(params: &[TypeParam]) -> Vec<(Ident, TokenStream)> {
    params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
        .collect()
}

/// Positional associated type name `_i`.
fn pos(i: usize) -> Ident {
    format_ident!("_{i}", span = Span::call_site())
}

/// Emit one `decl zfn` signature module from its lowered `PiSigSpec`.
pub fn emit_pi(spec: &PiSigSpec) -> TokenStream {
    let dom = &spec.name;
    let dom_str = dom.to_string();
    let lifetimes = &spec.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let type_pairs = pairs(&spec.type_params);
    let term_pairs = pairs(&spec.term_params);
    let all_pairs = pairs(&spec.all_params);

    let targ_decl = decls_with_lifetimes(lifetimes, &type_pairs);
    let targ_generics = angle(&targ_decl);
    let mut all_targs: Vec<TokenStream> = life_args.clone();
    all_targs.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let term_decl = ts_decls(&term_pairs);
    let term_generics = angle(&term_decl);
    let term_names: Vec<TokenStream> = spec
        .term_params
        .iter()
        .map(|p| {
            let n = &p.name;
            quote! { #n }
        })
        .collect();

    let all_decl = decls_with_lifetimes(lifetimes, &all_pairs);
    let all_generics = angle(&all_decl);
    let mut all_names: Vec<TokenStream> = life_args.clone();
    all_names.extend(spec.all_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let as_type = app(quote! { AsType }, &all_targs);
    let motive = app(quote! { Motive }, &all_targs);
    let matcher = app(quote! { Matcher }, &all_targs);
    let has_elim = app(quote! { HasElim }, &all_targs);
    let as_trait = app(quote! { AsTrait }, &all_targs);
    let iface_ref = app(quote! { Interface }, &all_targs);
    let mut targ_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    targ_phantoms.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "lambdas",
        abi::KIND_DECL_ZFN,
        &targ_decl,
        &all_targs,
        &targ_phantoms,
        &TokenStream::new(),
    );

    let input_ref = app(quote! { Input }, &life_args);
    let domain_ref = app(quote! { Domain }, &life_args);
    let in_input_ref = app(quote! { InInput }, &all_names);
    let in_domain_ref = app(quote! { InDomain }, &all_names);

    let cell_decls: Vec<TokenStream> = spec
        .self_input_bounds
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let id = pos(i);
            let bound = b.clone().unwrap_or_default();
            assoc_type_decl(&id, &bound, spec.span)
        })
        .collect();

    let mut cell_eq_args: Vec<TokenStream> = life_args.clone();
    for (i, p) in spec.all_params.iter().enumerate() {
        let id = pos(i);
        let name = &p.name;
        cell_eq_args.push(quote! { #id = #name });
    }
    let input_eq_ref = app(quote! { Input }, &cell_eq_args);
    let domain_eq_ref = app(quote! { Domain }, &cell_eq_args);

    let self_where = where_ts(&spec.self_preds);
    let plain_where = where_ts(&spec.plain_preds);

    let d_ident = Ident::new("__D", Span::call_site());
    let mut in_input_impl_pairs = all_pairs.clone();
    in_input_impl_pairs.push((d_ident.clone(), input_eq_ref.clone()));
    let in_input_impl_head = impl_head(&decls_with_lifetimes(lifetimes, &in_input_impl_pairs));

    let mut in_domain_impl_pairs = all_pairs.clone();
    in_domain_impl_pairs.push((d_ident.clone(), domain_eq_ref.clone()));
    let in_domain_impl_head = impl_head(&decls_with_lifetimes(lifetimes, &in_domain_impl_pairs));

    let self_ret = &spec.self_ret;

    let i_ident = Ident::new("I", Span::call_site());
    let mut lam_pairs = type_pairs.clone();
    lam_pairs.push((i_ident.clone(), iface_ref.clone()));
    let lam_decl = decls_with_lifetimes(lifetimes, &lam_pairs);
    let mut lam_names: Vec<TokenStream> = life_args.clone();
    lam_names.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));
    lam_names.push(quote! { #i_ident });
    let lam_app = app(quote! { Lambda }, &lam_names);
    let mut lam_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    lam_phantoms.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));
    lam_phantoms.push(quote! { #i_ident });
    let lam_tuple = phantom_tuple(&lam_phantoms);
    let lam_head = impl_head(&lam_decl);

    let gat_input_args_rhs = app(quote! { #i_ident::InputArgs }, &term_names);

    let intro = quote! {
        #[doc = "The introduction position: the interface and the lambda carrier."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #[doc = "The interface every clause-function of this signature implements."]
            pub trait Interface #targ_generics {
                #[doc = "The clause-function's input bundle for the signature's term arguments."]
                type InputArgs #term_generics : #in_input_ref #plain_where;
            }

            #[doc = "The lambda carrier of a clause-function body."]
            pub struct Lambda<#lam_decl>(::core::marker::PhantomData<fn() -> #lam_tuple>);

            #[doc = "The lambda is sealed."]
            #lam_head seal::Sealed for #lam_app {}

            #[doc = "The lambda passes the gate."]
            #lam_head Gate for #lam_app {}

            #[doc = "The lambda is a canonical DeclZfn term."]
            #lam_head Dtt::IsDttTerm<Dtt::MetaKind::DeclZfn> for #lam_app {}

            #[doc = "The lambda infers the signature type."]
            #lam_head InferType for #lam_app {
                type Type = #as_type;
            }
        }
    };

    let elim = quote! {
        #[doc = "The elimination position: the motive, the matcher record with the inlined lambda arm, and the eliminator."]
        pub mod elim {
            use super::*;

            #[doc = "The motive family over points of the signature."]
            pub trait Motive #targ_generics {
                #[doc = "The motive's value at a point."]
                type At<P: #has_elim>: Type;
            }

            #[doc = "The match arms record: the single lambda arm, at the interface witness."]
            pub trait Matcher #targ_generics {
                #[doc = "The matcher's motive."]
                type Motive: #motive;

                #[doc = "The lambda arm."]
                type Lambda<#i_ident: #iface_ref>: TypeCheck<<Self::Motive as #motive>::At<#lam_app>>;
            }

            #[doc = "The eliminator: every point of the signature eliminates."]
            pub trait HasElim #targ_generics : Sized {
                #[doc = "The eliminator's output, checked at the motive's value on Self."]
                type Elim<__M: #matcher>: TypeCheck<<__M::Motive as #motive>::At<Self>>;
            }
        }
    };

    let as_trait_decl = quote_spanned! { dom.span() =>
        #[doc = "The point judgement: gate, checking judgement, eliminator, DTT term marker, and input-bundle GAT together."]
        pub trait AsTrait #targ_generics :
            formation::Gate
            + TypeCheck<#as_type>
            + #has_elim
            + Dtt::IsDttTerm<Dtt::MetaKind::DeclZfn>
        {
            #[doc = "The lambda's input bundle for the signature's term arguments."]
            type InputArgs #term_generics : #in_input_ref #plain_where;
        }
    };

    let lambda_point = quote! {
        #[doc = "The lambda of a witness is a point of the signature."]
        #lam_head #as_trait for #lam_app {
            type InputArgs #term_generics #plain_where = #gat_input_args_rhs;
        }
    };

    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the lambda."]
        pub mod conv {
            use super::*;

            #[doc = "The lambda eliminates to its arm at the interface witness."]
            #lam_head #has_elim for #lam_app {
                type Elim<__M: #matcher> = __M::Lambda<#i_ident>;
            }
        }
    };

    let f_ident = Ident::new("F", Span::call_site());
    let mut apply_pairs = type_pairs;
    apply_pairs.push((f_ident.clone(), as_trait));
    apply_pairs.extend(term_pairs);
    let apply_decl = decls_with_lifetimes(lifetimes, &apply_pairs);
    let f_input = app(quote! { #f_ident::InputArgs }, &term_names);
    let mut apply_preds = vec![quote! { #f_input: #domain_eq_ref }];
    for ob in &spec.plain_preds {
        apply_preds.push(ob.pred.clone());
    }
    let apply = quote! {
        #[doc = "The higher-order application alias."]
        pub type Apply<#apply_decl>
        where
            #(#apply_preds),*
        = <#f_input as #domain_ref>::Out;
    };

    let module_allow = module_allow();
    let decl_doc = format!(
        "The {dom_str} signature: the uniform domain contract plus the Eval-free positional Input/Domain/Apply ABI."
    );
    quote_spanned! { spec.span =>
        #[doc = #decl_doc]
        #module_allow
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #[doc = "The positional input telescope of this signature."]
            pub trait Input #life_generics #self_where {
                #(#cell_decls)*
            }

            #[doc = "The positional input judgement."]
            pub trait InInput #all_generics : #input_eq_ref #plain_where {}

            #in_input_impl_head #in_input_ref for #d_ident #plain_where {}

            #[doc = "The public domain of this signature."]
            pub trait Domain #life_generics : #input_ref #self_where {
                #[doc = "The output judgement."]
                type Out: #self_ret;
            }

            #[doc = "The positional domain judgement."]
            pub trait InDomain #all_generics : #domain_eq_ref #plain_where {}

            #in_domain_impl_head #in_domain_ref for #d_ident #plain_where {}

            #intro

            pub use intro::{Interface, Lambda};

            #elim

            pub use elim::{HasElim, Matcher, Motive};

            #as_trait_decl

            #lambda_point

            #conv

            #apply
        }
    }
}
