//! Emission for `zstruct` record domains: uniform `{formation, intro, elim,
//! conv}` contract, `Interface`, the stateful `Data` carrier, item-forwarding
//! `AsTrait`, the object-safe `AsDynTrait`, and top-level type-field
//! projections.

mod data;
mod dyn_trait;
mod elim;
mod items;

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::Oblig;
use crate::convention::names as abi;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::oblig::user_where_obligs;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, life_names, life_phantoms, module_allow, phantom_tuple,
    where_ts,
};
use crate::syntax::{StructItem, Zstruct};
use crate::tokens::app;

/// Emit one `zstruct` module, followed by the lowered items of the
/// `impl Dom { ... }` blocks attached to it (`attached`). An explicit `where`
/// clause is a well-formedness precondition on the domain's parameters, so it
/// rides on every parameterized item of the domain (formation, `Interface`,
/// `Data`, `elim`, `AsTrait`, the impls, and the projections) and is checked
/// at every use site.
pub fn emit_zstruct(s: &Zstruct, attached: &TokenStream) -> TokenStream {
    let dom = &s.name;
    let dom_str = dom.to_string();
    let lifetimes = &s.lifetimes;
    let params = crate::syntax::Param::telescope(&s.params);
    let decl = decls_with_lifetimes(lifetimes, &params);
    let mut names: Vec<TokenStream> = life_names(lifetimes);
    names.extend(params.iter().map(|(n, _)| quote! { #n }));
    let generics = angle(&decl);
    let as_type = app(quote! { AsType }, &names);
    let motive = app(quote! { Motive }, &names);
    let matcher = app(quote! { Matcher }, &names);
    let has_elim = app(quote! { HasElim }, &names);
    let as_trait = app(quote! { AsTrait }, &names);
    let iface_ref = app(quote! { Interface }, &names);
    let user_obligs: Vec<Oblig> = match user_where_obligs(&params, &s.where_preds) {
        Ok(obligs) => obligs,
        Err(e) => return e.into_compile_error(),
    };
    let user_where = where_ts(&user_obligs);

    let i_ident = Ident::new("I", Span::call_site());
    let mut data_generics: Vec<(Ident, TokenStream)> = params.clone();
    data_generics.push((i_ident.clone(), iface_ref.clone()));
    let data_decl = decls_with_lifetimes(lifetimes, &data_generics);
    let mut data_names: Vec<TokenStream> = names.clone();
    data_names.push(quote! { #i_ident });
    let data_app = app(quote! { Data }, &data_names);
    let data_phantom = if lifetimes.is_empty() && params.is_empty() {
        TokenStream::new()
    } else {
        let mut phantom_names: Vec<TokenStream> = life_phantoms(lifetimes);
        phantom_names.extend(params.iter().map(|(n, _)| quote! { #n }));
        phantom_names.push(quote! { #i_ident });
        let tuple = phantom_tuple(&phantom_names);
        quote! { , ::core::marker::PhantomData<fn() -> #tuple> }
    };
    let data_head = impl_head(&data_decl);

    let mut formation_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    formation_phantoms.extend(params.iter().map(|(n, _)| quote! { #n }));
    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "data carriers",
        abi::EXPR_KIND_ZSTRUCT,
        lifetimes,
        &params,
        &[],
        &formation_phantoms,
        &user_where,
    );

    let config = data::DataConfig {
        dom_span: dom.span(),
        generics: &generics,
        decl: &decl,
        names: &names,
        data_decl: &data_decl,
        data_app: &data_app,
        data_phantom: &data_phantom,
        data_head: &data_head,
        as_type: &as_type,
        as_trait: &as_trait,
        has_elim: &has_elim,
        matcher: &matcher,
        user_where: &user_where,
        items: &s.items,
    };
    let intro = data::emit_intro_mod(&config);
    let elim = elim::emit_elim_mod(&elim::ElimConfig {
        generics: &generics,
        motive: &motive,
        matcher: &matcher,
        has_elim: &has_elim,
        iface_ref: &iface_ref,
        data_app: &data_app,
        user_where: &user_where,
    });

    let as_trait_items: Vec<TokenStream> = s.items.iter().map(items::struct_item_decl).collect();
    let as_trait_decl = quote_spanned! { dom.span() =>
        #[doc = "The point judgement: gate, checking judgement, eliminator, normal-form evaluation, and the items together."]
        pub trait AsTrait #generics : Dtt::AsTrait + formation::Gate + TypeCheck<#as_type> + #has_elim + Dtt::Eval #user_where {
            #(#as_trait_items)*
        }
    };

    let forward = data::emit_forward_impl(&config);
    let as_dyn = dyn_trait::emit_dyn_trait(&config);
    let conv = data::emit_conv_mod(&config);

    let d_ident = Ident::new("D", Span::call_site());
    let mut proj_generics: Vec<(Ident, TokenStream)> = params.clone();
    proj_generics.push((d_ident.clone(), as_trait.clone()));
    let proj_decl = decls_with_lifetimes(lifetimes, &proj_generics);
    let mut projections: Vec<TokenStream> = Vec::new();
    for i in &s.items {
        if let StructItem::Type {
            name,
            generics: gat_generics,
            generic_args: gat_args,
            where_clause: gat_where,
            ..
        } = i
        {
            let proj_doc = format!("The {name} projection.");
            if gat_args.is_empty() && gat_where.is_empty() {
                projections.push(quote! {
                    #[doc = #proj_doc]
                    pub type #name<#proj_decl> #user_where = <#d_ident as #as_trait>::#name;
                });
            } else {
                let (gat_lives, gat_others) = crate::analyze::split_generic_params(gat_generics);
                let dom_lives: Vec<TokenStream> = lifetimes
                    .iter()
                    .map(|l| {
                        let lt = &l.name;
                        match &l.bound {
                            None => quote! { #lt },
                            Some(b) => quote! { #lt: #b },
                        }
                    })
                    .collect();
                let dom_tys: Vec<TokenStream> = proj_generics
                    .iter()
                    .map(|(n, b)| quote! { #n: #b })
                    .collect();
                let d_ts = quote! { #d_ident };
                let self_map = [("Self".to_string(), d_ts)];
                let gat_others: Vec<TokenStream> = gat_others
                    .into_iter()
                    .map(|p| crate::analyze::subst_idents(&p, &self_map))
                    .collect();
                let mut all_params: Vec<TokenStream> = Vec::new();
                all_params.extend(dom_lives);
                all_params.extend(gat_lives);
                all_params.extend(dom_tys);
                all_params.extend(gat_others);
                let gat_arg_angle = if gat_args.is_empty() {
                    TokenStream::new()
                } else {
                    quote! { <#(#gat_args),*> }
                };
                let gat_where_rw = crate::analyze::subst_idents(gat_where, &self_map);
                let merged_where = if gat_where_rw.is_empty() {
                    user_where.clone()
                } else if user_where.is_empty() {
                    gat_where_rw
                } else {
                    let gat_preds: TokenStream = gat_where_rw.into_iter().skip(1).collect();
                    quote! { #user_where, #gat_preds }
                };
                projections.push(quote! {
                    #[doc = #proj_doc]
                    pub type #name<#(#all_params),*> #merged_where = <#d_ident as #as_trait>::#name #gat_arg_angle;
                });
            }
        }
    }

    let module_allow = module_allow();
    let zstruct_doc = format!(
        "The {dom_str} domain: formation, introduction, elimination, conversion, the point judgement with items, the object-safe runtime view, and top-level projections."
    );
    quote! {
        #[doc = #zstruct_doc]
        #module_allow
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #intro

            pub use intro::{Data, Interface};

            #elim

            pub use elim::{HasElim, Matcher, Motive};

            #as_trait_decl

            #forward

            #as_dyn

            #conv

            #(#projections)*

            #attached
        }
    }
}
