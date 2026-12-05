//! Emission for `zenum` inductive domains (both uniform parameter-only domains
//! and ATB-indexed GADTs `zenum Dom<Params...>: <Indices...> -> Type`).

mod ctor;
mod elim;

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::analyze::{ctor_view, rewrite_self, CtorView};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, life_names, life_phantoms, module_allow,
    ts_decls,
};
use crate::syntax::Zenum;
use crate::tokens::app;

/// Emit one `zenum` module carrying the uniform `{formation, intro, elim,
/// conv}` domain contract plus `AsTrait` and its blanket, followed by the
/// lowered items of the `impl Dom { ... }` blocks attached to it
/// (`attached`). The module carries the standard lint allowances (see
/// `emit::render::module_allow`).
pub fn emit_zenum(z: &Zenum, attached: &TokenStream) -> TokenStream {
    let dom = &z.name;
    let dom_str = dom.to_string();
    let lifetimes = &z.lifetimes;
    let params: Vec<(Ident, TokenStream)> = z
        .params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let indices: Vec<(Ident, TokenStream)> = z
        .indices
        .iter()
        .map(|p| (p.name.clone(), rewrite_self(&p.bound, &dom_str)))
        .collect();
    let mut all_formation_params: Vec<(Ident, TokenStream)> = params.clone();
    all_formation_params.extend(z.indices.iter().map(|p| (p.name.clone(), p.bound.clone())));
    let formation_decl = decls_with_lifetimes(lifetimes, &all_formation_params);
    let mut formation_names: Vec<TokenStream> = life_names(lifetimes);
    formation_names.extend(all_formation_params.iter().map(|(n, _)| quote! { #n }));
    let mut formation_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    formation_phantoms.extend(all_formation_params.iter().map(|(n, _)| quote! { #n }));

    let decl = decls_with_lifetimes(lifetimes, &params);
    let mut names: Vec<TokenStream> = life_names(lifetimes);
    names.extend(params.iter().map(|(n, _)| quote! { #n }));
    let idx_decl = ts_decls(&indices);

    let generics = angle(&decl);
    let motive = app(quote! { Motive }, &names);
    let matcher = app(quote! { Matcher }, &names);
    let has_elim = app(quote! { HasElim }, &names);

    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "constructors",
        abi::KIND_ZENUM,
        &formation_decl,
        &formation_names,
        &formation_phantoms,
        &TokenStream::new(),
    );

    let views: Vec<Result<CtorView, TokenStream>> = z
        .ctors
        .iter()
        .map(|c| {
            ctor_view(z, c).ok_or_else(|| {
                compile_error(
                    c.name.span(),
                    "du_t3::program!: unsupported zenum constructor shape",
                )
            })
        })
        .collect();

    let intro_items: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => ctor::emit_intro_ctor(z, c, view),
            Err(err) => err.clone(),
        })
        .collect();
    let ctor_names: Vec<Ident> = z.ctors.iter().map(|c| c.name.clone()).collect();
    let intro = quote! {
        #[doc = "The introduction position: the constructors."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #(#intro_items)*
        }
    };
    let intro_use = if ctor_names.is_empty() {
        TokenStream::new()
    } else {
        quote! { pub use intro::{#(#ctor_names),*}; }
    };

    let idx_assoc_items: Vec<TokenStream> = indices
        .iter()
        .map(|(n, b)| {
            let doc = format!("The `{n}` index associated type.");
            let decl = assoc_type_decl(n, b, n.span());
            quote! {
                #[doc = #doc]
                #decl
            }
        })
        .collect();

    let has_elim_at_self_idx: TokenStream = if indices.is_empty() {
        has_elim.clone()
    } else {
        let mut args = names.clone();
        for (n, _) in &indices {
            args.push(quote! { #n = Self::#n });
        }
        app(quote! { HasElim }, &args)
    };

    let matcher_motive_assoc = if indices.is_empty() {
        quote! {
            #[doc = "The matcher's motive."]
            type Motive: #motive;
        }
    } else {
        let mut m_args = names.clone();
        for (n, _) in &indices {
            m_args.push(quote! { #n = #n });
        }
        let motive_bound = app(quote! { Motive }, &m_args);
        quote! {
            #[doc = "The matcher's index-parameterized motive family."]
            type Motive<#idx_decl>: #motive_bound;
        }
    };

    let elim_out_motive = if indices.is_empty() {
        quote! { <__M::Motive as #motive>::At<Self> }
    } else {
        let self_idxs: Vec<TokenStream> = indices.iter().map(|(n, _)| quote! { Self::#n }).collect();
        quote! { <__M::Motive<#(#self_idxs),*> as #motive>::At<Self> }
    };

    let matcher_arms: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => elim::emit_matcher_arm(z, c, view),
            Err(err) => err.clone(),
        })
        .collect();
    let elim = quote! {
        #[doc = "The elimination position: the motive, the matcher record with inlined arms, and the eliminator."]
        pub mod elim {
            use super::*;

            #[doc = "The motive family over points of the domain."]
            pub trait Motive #generics {
                #(#idx_assoc_items)*

                #[doc = "The motive's value at a point."]
                type At<P: #has_elim_at_self_idx>: Type;
            }

            #[doc = "The match arms record — exhaustive iff all arms are present. Each arm carries the constructor's fields first, then its inductive hypotheses."]
            pub trait Matcher #generics {
                #matcher_motive_assoc

                #(#matcher_arms)*
            }

            #[doc = "The eliminator: every point of the domain eliminates."]
            pub trait HasElim #generics : Sized {
                #(#idx_assoc_items)*

                #[doc = "The eliminator's output, checked at the motive's value on Self."]
                type Elim<__M: #matcher>: TypeCheck<#elim_out_motive>;
            }
        }
    };

    let as_type_self_args: Vec<TokenStream> = names
        .iter()
        .cloned()
        .chain(indices.iter().map(|(n, _)| quote! { Self::#n }))
        .collect();
    let as_type_self = app(quote! { AsType }, &as_type_self_args);

    let as_trait_decl = quote::quote_spanned! { dom.span() =>
        #[doc = "The point judgement: gate, checking judgement, eliminator, and DTT term marker together."]
        pub trait AsTrait #generics : formation::Gate + #has_elim + TypeCheck<#as_type_self> + Dtt::IsDttTerm<Dtt::MetaKind::Zenum> {}
    };

    let term = Ident::new("Term", Span::call_site());
    let as_type_term_args: Vec<TokenStream> = names
        .iter()
        .cloned()
        .chain(indices.iter().map(|(n, _)| quote! { #term::#n }))
        .collect();
    let as_type_term = app(quote! { AsType }, &as_type_term_args);
    let blanket_entries: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((
            term.clone(),
            quote! { formation::Gate + #has_elim + TypeCheck<#as_type_term> + Dtt::IsDttTerm<Dtt::MetaKind::Zenum> },
        )))
        .collect();
    let blanket_decl = decls_with_lifetimes(lifetimes, &blanket_entries);
    let as_trait_applied = app(quote! { AsTrait }, &names);
    let blanket = quote! {
        #[doc = "The blanket witness of the point judgement."]
        impl<#blanket_decl> #as_trait_applied for #term {}
    };

    let conv_impls: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => ctor::emit_conv_impl(z, c, view),
            Err(err) => err.clone(),
        })
        .collect();
    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the constructors."]
        pub mod conv {
            use super::*;

            #(#conv_impls)*
        }
    };

    let zenum_doc = format!(
        "The {dom_str} domain: formation, introduction, elimination, conversion, and the point judgement that ties them together."
    );
    let module_allow = module_allow();
    quote! {
        #[doc = #zenum_doc]
        #module_allow
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #intro

            #intro_use

            #elim

            pub use elim::{HasElim, Matcher, Motive};

            #as_trait_decl

            #blanket

            #conv

            #attached
        }
    }
}
