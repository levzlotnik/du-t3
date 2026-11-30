//! Emission for `decl zfn` first-class function signatures: uniform
//! `{formation, intro, elim, conv}` domain contract plus the cross-crate
//! orphan-safe application ABI (`Domain`, `Ind`, `Eval`, `Lambda` blanket,
//! `Apply`).

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{app, is_type_bound, rewrite_scope};
use crate::convention::names as abi;
use crate::emit::{angle, emit_formation_mod, impl_head, phantom_tuple, ts_decls};
use crate::syntax::DeclZfn;

/// Emit one `decl zfn` module.
pub fn emit_decl_zfn(d: &DeclZfn) -> TokenStream {
    let dom = &d.name;
    let dom_str = dom.to_string();
    let telescope: Vec<(Ident, TokenStream)> = d
        .args
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let targ_idents: Vec<Ident> = telescope
        .iter()
        .filter(|(_, b)| is_type_bound(b))
        .map(|(n, _)| n.clone())
        .collect();
    let others: Vec<(Ident, TokenStream)> = telescope
        .iter()
        .filter(|(_, b)| !is_type_bound(b))
        .cloned()
        .collect();
    let targs: Vec<TokenStream> = targ_idents.iter().map(|n| quote! { #n }).collect();
    let targ_decl = ts_decls(
        &targ_idents
            .iter()
            .map(|n| (n.clone(), quote! { Type }))
            .collect::<Vec<_>>(),
    );
    let targ_generics = angle(&targ_decl);
    let decl = ts_decls(&telescope);
    let names: Vec<TokenStream> = telescope.iter().map(|(n, _)| quote! { #n }).collect();
    let as_type = app(quote! { AsType }, &targs);
    let motive = app(quote! { Motive }, &targs);
    let matcher = app(quote! { Matcher }, &targs);
    let has_elim = app(quote! { HasElim }, &targs);
    let as_trait = app(quote! { AsTrait }, &targs);
    let iface_ref = app(quote! { Interface }, &targs);

    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "lambdas",
        abi::KIND_DECL_ZFN,
        &targ_decl,
        &targs,
    );

    let i_ident = Ident::new("I", Span::call_site());
    let lam_generics: Vec<(Ident, TokenStream)> = targ_idents
        .iter()
        .map(|n| (n.clone(), quote! { Type }))
        .chain(std::iter::once((i_ident.clone(), iface_ref.clone())))
        .collect();
    let lam_decl = ts_decls(&lam_generics);
    let lam_names: Vec<TokenStream> = targs
        .iter()
        .cloned()
        .chain(std::iter::once(quote! { #i_ident }))
        .collect();
    let lam_app = app(quote! { Lambda }, &lam_names);
    let lam_tuple = phantom_tuple(&lam_names);
    let lam_head = impl_head(&lam_decl);

    let intro = quote! {
        #[doc = "The introduction position: the interface and the lambda carrier."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #[doc = "The interface every clause-function of this signature implements."]
            pub trait Interface #targ_generics {}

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
                type Elim<M: #matcher>: TypeCheck<<M::Motive as #motive>::At<Self>>;
            }
        }
    };

    let as_trait_decl = quote_spanned! { dom.span() =>
        #[doc = "The point judgement: gate, checking judgement, eliminator, and DTT term marker together."]
        pub trait AsTrait #targ_generics : formation::Gate + TypeCheck<#as_type> + #has_elim + Dtt::IsDttTerm<Dtt::MetaKind::DeclZfn> {}
    };
    let lambda_point = quote! {
        #[doc = "The lambda of a body is the point."]
        #lam_head #as_trait for #lam_app {}
    };

    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the lambda."]
        pub mod conv {
            use super::*;

            #[doc = "The lambda eliminates to its arm at the interface witness."]
            #lam_head #has_elim for #lam_app {
                type Elim<M: #matcher> = M::Lambda<#i_ident>;
            }
        }
    };

    let other_names: Vec<Ident> = others.iter().map(|(n, _)| n.clone()).collect();
    let domain_items: Vec<TokenStream> = others
        .iter()
        .enumerate()
        .map(|(i, (n, b))| {
            let earlier = &other_names[..i];
            let b = rewrite_scope(b, earlier);
            quote! { type #n: #b; }
        })
        .collect();
    let domain_ref = app(quote! { Domain }, &targs);
    let domain_trait = quote! {
        #[doc = "The input telescope: the term args as associated types."]
        pub trait Domain #targ_generics {
            #(#domain_items)*
        }
    };

    let ind_app = app(quote! { Ind }, &names);
    let all_head = impl_head(&decl);
    let domain_impl_items: Vec<TokenStream> = others
        .iter()
        .map(|(n, _)| quote! { type #n = #n; })
        .collect();
    let ind_struct = if telescope.is_empty() {
        quote! {
            #[doc = "The canonical input record."]
            pub struct Ind;
        }
    } else {
        let ind_tuple = phantom_tuple(&names);
        quote! {
            #[doc = "The canonical input record."]
            pub struct Ind<#decl>(::core::marker::PhantomData<fn() -> #ind_tuple>);
        }
    };
    let ind_impl = quote! {
        #[doc = "The record is a substitution for the telescope."]
        #all_head #domain_ref for #ind_app {
            #(#domain_impl_items)*
        }
    };

    let input_ident = Ident::new("Input", Span::call_site());
    let ret = &d.ret;
    let eval_def = if targ_idents.is_empty() {
        quote! { pub trait Eval<#input_ident: #domain_ref> }
    } else {
        quote! { pub trait Eval<#targ_decl, #input_ident: #domain_ref> }
    };
    let eval_trait = quote! {
        #[doc = "The function-space judgement: application by input record."]
        #eval_def {
            #[doc = "The output judgement."]
            type Out: #ret;
        }
    };

    let blanket_generics: Vec<(Ident, TokenStream)> = targ_idents
        .iter()
        .map(|n| (n.clone(), quote! { Type }))
        .chain(std::iter::once((i_ident.clone(), iface_ref.clone())))
        .chain(std::iter::once((input_ident.clone(), domain_ref.clone())))
        .collect();
    let blanket_decl = ts_decls(&blanket_generics);
    let blanket_head = impl_head(&blanket_decl);
    let ev_input_args: Vec<TokenStream> = targs
        .iter()
        .cloned()
        .chain(std::iter::once(quote! { #input_ident }))
        .collect();
    let ev_input = app(quote! { Eval }, &ev_input_args);
    let blanket = quote! {
        #[doc = "The lambda forwards application to the body's interface witness."]
        #blanket_head #ev_input for #lam_app
        where
            #i_ident: #ev_input,
        {
            type Out = <#i_ident as #ev_input>::Out;
        }
    };

    let f_ident = Ident::new("F", Span::call_site());
    let apply_generics: Vec<(Ident, TokenStream)> = targ_idents
        .iter()
        .map(|n| (n.clone(), quote! { Type }))
        .chain(std::iter::once((f_ident.clone(), as_trait.clone())))
        .chain(others.iter().cloned())
        .collect();
    let apply_decl = ts_decls(&apply_generics);
    let ev_f_args: Vec<TokenStream> = targs
        .iter()
        .cloned()
        .chain(std::iter::once(ind_app.clone()))
        .collect();
    let ev_f = app(quote! { #f_ident as Eval }, &ev_f_args);
    let apply = quote! {
        #[doc = "The higher-order application alias."]
        pub type Apply<#apply_decl> = <#ev_f>::Out;
    };

    let decl_doc = format!(
        "The {dom_str} signature: the domain contract plus the cross-crate orphan-safe application ABI."
    );
    quote! {
        #[doc = #decl_doc]
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #intro

            pub use intro::{Interface, Lambda};

            #elim

            pub use elim::{HasElim, Matcher, Motive};

            #as_trait_decl

            #lambda_point

            #conv

            #domain_trait

            #ind_struct

            #ind_impl

            #eval_trait

            #blanket

            #apply
        }
    }
}
