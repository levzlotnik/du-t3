//! Emission for `decl zfn` first-class function signatures: uniform
//! `{formation, intro, elim, conv}` domain contract plus the cross-crate
//! orphan-safe `Eval<AllArgs...>` / `Apply` application ABI.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{collect_calls, dedup_obligs, partition_telescope, Oblig};
use crate::convention::names as abi;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::oblig::user_where_obligs;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, life_names, life_phantoms, module_allow, phantom_tuple,
    where_ts,
};
use crate::syntax::DeclZfn;
use crate::tokens::app;

/// Emit one `decl zfn` module.
pub fn emit_decl_zfn(d: &DeclZfn) -> TokenStream {
    let dom = &d.name;
    let dom_str = dom.to_string();
    let lifetimes = &d.lifetimes;
    let telescope = crate::syntax::Param::telescope(&d.args);
    let (targ_idents, others) = partition_telescope(&telescope);
    let targs: Vec<TokenStream> = targ_idents.iter().map(|n| quote! { #n }).collect();
    let targ_entries: Vec<(Ident, TokenStream)> = targ_idents
        .iter()
        .map(|n| (n.clone(), quote! { Type }))
        .collect();
    let targ_decl = decls_with_lifetimes(lifetimes, &targ_entries);
    let targ_generics = angle(&targ_decl);
    let mut all_targs: Vec<TokenStream> = life_names(lifetimes);
    all_targs.extend(targs.iter().cloned());
    let decl = decls_with_lifetimes(lifetimes, &telescope);
    let mut names: Vec<TokenStream> = life_names(lifetimes);
    names.extend(telescope.iter().map(|(n, _)| quote! { #n }));
    let as_type = app(quote! { AsType }, &all_targs);
    let motive = app(quote! { Motive }, &all_targs);
    let matcher = app(quote! { Matcher }, &all_targs);
    let has_elim = app(quote! { HasElim }, &all_targs);
    let as_trait = app(quote! { AsTrait }, &all_targs);
    let iface_ref = app(quote! { Interface }, &all_targs);
    let mut targ_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    targ_phantoms.extend(targs.iter().cloned());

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

    let i_ident = Ident::new("I", Span::call_site());
    let lam_generics: Vec<(Ident, TokenStream)> = targ_entries
        .iter()
        .cloned()
        .chain(std::iter::once((i_ident.clone(), iface_ref.clone())))
        .collect();
    let lam_decl = decls_with_lifetimes(lifetimes, &lam_generics);
    let mut lam_names: Vec<TokenStream> = life_names(lifetimes);
    lam_names.extend(targs.iter().cloned());
    lam_names.push(quote! { #i_ident });
    let lam_app = app(quote! { Lambda }, &lam_names);
    let mut lam_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    lam_phantoms.extend(targs.iter().cloned());
    lam_phantoms.push(quote! { #i_ident });
    let lam_tuple = phantom_tuple(&lam_phantoms);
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
                type Elim<__M: #matcher>: TypeCheck<<__M::Motive as #motive>::At<Self>>;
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
                type Elim<__M: #matcher> = __M::Lambda<#i_ident>;
            }
        }
    };

    let mut sig_obligs: Vec<Oblig> = Vec::new();
    for (_, b) in &telescope {
        sig_obligs.extend(collect_calls(b, &telescope));
    }
    sig_obligs.extend(collect_calls(&d.ret, &telescope));
    let user = match user_where_obligs(&telescope, &d.where_preds) {
        Ok(user) => user,
        Err(e) => return e.into_compile_error(),
    };
    sig_obligs.extend(user);
    let sig_obligs = dedup_obligs(sig_obligs);
    let sig_where = where_ts(&sig_obligs);

    let eval_generics = angle(&decl);
    let eval_applied = app(quote! { Eval }, &names);
    let ret = &d.ret;
    let eval_trait = quote! {
        #[doc = "The function-space judgement: evaluation over all arguments; explicit `where` predicates ride here and check at every call site."]
        pub trait Eval #eval_generics #sig_where {
            #[doc = "The output judgement."]
            type Out: #ret;
        }
    };

    let blanket_generics: Vec<(Ident, TokenStream)> = targ_entries
        .iter()
        .cloned()
        .chain(std::iter::once((i_ident.clone(), iface_ref.clone())))
        .chain(others.iter().cloned())
        .collect();
    let blanket_decl = decls_with_lifetimes(lifetimes, &blanket_generics);
    let blanket_head = impl_head(&blanket_decl);
    let mut blanket_obligs = vec![Oblig {
        pred: quote! { #i_ident: #eval_applied },
    }];
    blanket_obligs.extend(sig_obligs.iter().cloned());
    let blanket_where = where_ts(&blanket_obligs);
    let blanket = quote! {
        #[doc = "The lambda forwards evaluation to the body's interface witness."]
        #blanket_head #eval_applied for #lam_app #blanket_where {
            type Out = <#i_ident as #eval_applied>::Out;
        }
    };

    let f_ident = Ident::new("F", Span::call_site());
    let apply_generics: Vec<(Ident, TokenStream)> = targ_entries
        .iter()
        .cloned()
        .chain(std::iter::once((f_ident.clone(), as_trait.clone())))
        .chain(others.iter().cloned())
        .collect();
    let apply_decl = decls_with_lifetimes(lifetimes, &apply_generics);
    let apply = quote! {
        #[doc = "The higher-order application alias."]
        pub type Apply<#apply_decl> #sig_where = <#f_ident as #eval_applied>::Out;
    };

    let module_allow = module_allow();
    let decl_doc = format!(
        "The {dom_str} signature: the domain contract plus the cross-crate orphan-safe application ABI."
    );
    quote! {
        #[doc = #decl_doc]
        #module_allow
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

            #eval_trait

            #blanket

            #apply
        }
    }
}
