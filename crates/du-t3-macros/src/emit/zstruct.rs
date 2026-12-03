//! Emission for `zstruct` record domains: uniform `{formation, intro, elim,
//! conv}` contract, `Interface`, `Data` carrier, item-forwarding `AsTrait`,
//! and top-level type-field projections.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{app, collect_calls, dedup_obligs, fn_param_names, Oblig};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::{
    angle, emit_formation_mod, impl_head, module_allow, phantom_tuple, ts_decls, where_obligs,
    where_ts,
};
use crate::syntax::{StructItem, Zstruct};

/// The explicit `where` obligations of a `zstruct`: the normalized predicates
/// plus the callee obligations of every `Callee::Call<...>` / `Sig::Apply<...>`
/// they mention, so a predicate naming a `zfn` call stays well-formed on each
/// parameterized item it rides (the same pattern as `decl zfn` and `zfn`).
fn user_where_obligs(
    telescope: &[(Ident, TokenStream)],
    where_preds: &[TokenStream],
    normalized: Vec<Oblig>,
) -> Vec<Oblig> {
    let mut out = normalized;
    for p in where_preds {
        out.extend(collect_calls(p, telescope));
    }
    dedup_obligs(out)
}

/// Render one record item's trait-position declaration.
fn struct_item_decl(i: &StructItem) -> TokenStream {
    match i {
        StructItem::Type { name, bound } => quote_spanned! { name.span() => type #name: #bound; },
        StructItem::Const { name, ty } => quote_spanned! { name.span() => const #name: #ty; },
        StructItem::Fn { name, sig } => quote_spanned! { name.span() => fn #name #sig; },
    }
}

/// Render one record item's forwarding implementation through `I::`.
fn struct_item_forward(i: &StructItem) -> Result<TokenStream, (Span, String)> {
    match i {
        StructItem::Type { name, .. } => Ok(quote! { type #name = I::#name; }),
        StructItem::Const { name, ty } => Ok(quote! { const #name: #ty = I::#name; }),
        StructItem::Fn { name, sig } => {
            let params = fn_param_names(sig).map_err(|e| (name.span(), e))?;
            Ok(quote! { fn #name #sig { I::#name(#(#params),*) } })
        }
    }
}

/// Emit one `zstruct` module, followed by the lowered items of the
/// `impl Dom { ... }` blocks attached to it (`attached`). An explicit `where`
/// clause is a well-formedness
/// precondition on the domain's parameters, so it rides on every parameterized
/// item of the domain (formation, `Interface`, `Data`, `elim`, `AsTrait`, the
/// impls, and the projections) and is checked at every use site.
pub fn emit_zstruct(s: &Zstruct, attached: &TokenStream) -> TokenStream {
    let dom = &s.name;
    let dom_str = dom.to_string();
    let params: Vec<(Ident, TokenStream)> = s
        .params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let decl = ts_decls(&params);
    let names: Vec<TokenStream> = params.iter().map(|(n, _)| quote! { #n }).collect();
    let generics = angle(&decl);
    let as_type = app(quote! { AsType }, &names);
    let motive = app(quote! { Motive }, &names);
    let matcher = app(quote! { Matcher }, &names);
    let has_elim = app(quote! { HasElim }, &names);
    let as_trait = app(quote! { AsTrait }, &names);
    let iface_ref = app(quote! { Interface }, &names);
    let user_obligs = match where_obligs(&s.where_preds) {
        Ok(obligs) => obligs,
        Err(e) => return e.into_compile_error(),
    };
    let user_obligs = user_where_obligs(&params, &s.where_preds, user_obligs);
    let user_where = where_ts(&user_obligs);

    let i_ident = Ident::new("I", Span::call_site());
    let elim_m_ident = Ident::new("__M", Span::call_site());
    let data_generics: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((i_ident.clone(), iface_ref.clone())))
        .collect();
    let data_decl = ts_decls(&data_generics);
    let data_names: Vec<TokenStream> = names
        .iter()
        .cloned()
        .chain(std::iter::once(quote! { #i_ident }))
        .collect();
    let data_app = app(quote! { Data }, &data_names);
    let data_tuple = phantom_tuple(&data_names);
    let data_head = impl_head(&data_decl);

    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "data carriers",
        abi::KIND_ZSTRUCT,
        &decl,
        &names,
        &user_where,
    );

    let iface_decl_items: Vec<TokenStream> = s.items.iter().map(struct_item_decl).collect();
    let intro = quote_spanned! { dom.span() =>
        #[doc = "The introduction position: the record interface and the data carrier."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #[doc = "The record interface: the items, as a trait."]
            pub trait Interface #generics #user_where {
                #(#iface_decl_items)*
            }

            #[doc = "The data carrier of a field substitution."]
            pub struct Data<#data_decl>(::core::marker::PhantomData<fn() -> #data_tuple>) #user_where;

            #[doc = "The carrier is sealed."]
            #data_head seal::Sealed for #data_app #user_where {}

            #[doc = "The carrier passes the gate."]
            #data_head Gate for #data_app #user_where {}

            #[doc = "The carrier is a canonical Zstruct term."]
            #data_head Dtt::IsDttTerm<Dtt::MetaKind::Zstruct> for #data_app #user_where {}

            #[doc = "The carrier of a substitution infers the domain type."]
            #data_head InferType for #data_app #user_where {
                type Type = #as_type;
            }
        }
    };

    let elim = quote! {
        #[doc = "The elimination position: the motive, the matcher record with the inlined data arm, and the eliminator."]
        pub mod elim {
            use super::*;

            #[doc = "The motive family over points of the domain."]
            pub trait Motive #generics #user_where {
                #[doc = "The motive's value at a point."]
                type At<P: #has_elim>: Type;
            }

            #[doc = "The match arms record: the single data arm, at the interface witness."]
            pub trait Matcher #generics #user_where {
                #[doc = "The matcher's motive."]
                type Motive: #motive;

                #[doc = "The data arm."]
                type Data<#i_ident: #iface_ref>: TypeCheck<<Self::Motive as #motive>::At<#data_app>>;
            }

            #[doc = "The eliminator: every point of the domain eliminates."]
            pub trait HasElim #generics : Sized #user_where {
                #[doc = "The eliminator's output, checked at the motive's value on Self."]
                type Elim<#elim_m_ident: #matcher>: TypeCheck<<#elim_m_ident::Motive as #motive>::At<Self>>;
            }
        }
    };

    let as_trait_items: Vec<TokenStream> = s.items.iter().map(struct_item_decl).collect();
    let as_trait_decl = quote_spanned! { dom.span() =>
        #[doc = "The point judgement: gate, checking judgement, eliminator, DTT term marker, and the items together."]
        pub trait AsTrait #generics : formation::Gate + TypeCheck<#as_type> + #has_elim + Dtt::IsDttTerm<Dtt::MetaKind::Zstruct> #user_where {
            #(#as_trait_items)*
        }
    };

    let mut forward_items: Vec<TokenStream> = Vec::new();
    for i in &s.items {
        match struct_item_forward(i) {
            Ok(t) => forward_items.push(t),
            Err((span, msg)) => return compile_error(span, &msg),
        }
    }
    let forward = quote! {
        #[doc = "The carrier of a substitution is the point, and the items project through the interface witness."]
        #data_head #as_trait for #data_app #user_where {
            #(#forward_items)*
        }
    };

    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the carrier."]
        pub mod conv {
            use super::*;

            #[doc = "The carrier eliminates to its arm at the interface witness."]
            #data_head #has_elim for #data_app #user_where {
                type Elim<#elim_m_ident: #matcher> = #elim_m_ident::Data<#i_ident>;
            }
        }
    };

    let d_ident = Ident::new("D", Span::call_site());
    let proj_generics: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((d_ident.clone(), as_trait.clone())))
        .collect();
    let proj_decl = ts_decls(&proj_generics);
    let mut projections: Vec<TokenStream> = Vec::new();
    for i in &s.items {
        if let StructItem::Type { name, .. } = i {
            let proj_doc = format!("The {name} projection.");
            projections.push(quote! {
                #[doc = #proj_doc]
                pub type #name<#proj_decl> #user_where = <#d_ident as #as_trait>::#name;
            });
        }
    }

    let module_allow = module_allow();
    let zstruct_doc = format!(
        "The {dom_str} domain: formation, introduction, elimination, conversion, the point judgement with items, and top-level projections."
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

            #conv

            #(#projections)*

            #attached
        }
    }
}
