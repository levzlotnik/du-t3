//! Emission for `zenum` inductive domains (both uniform parameter-only domains
//! and ATB-indexed GADTs `zenum Dom<Params...>: <Indices...> -> Type`).

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{app, apply_sigma, ctor_view, is_self_astrait, rewrite_self};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::{angle, assoc_type_decl, emit_formation_mod, impl_head, module_allow, phantom_tuple, ts_decls};
use crate::syntax::{Ctor, Zenum};

/// Emit one `zenum` module carrying the uniform `{formation, intro, elim,
/// conv}` domain contract plus `AsTrait` and its blanket, followed by the
/// lowered items of the `impl Dom { ... }` blocks attached to it
/// (`attached`). The module carries the standard lint allowances (see
/// `emit::module_allow`).
pub fn emit_zenum(z: &Zenum, attached: &TokenStream) -> TokenStream {
    let dom = &z.name;
    let dom_str = dom.to_string();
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
    let all_formation_params: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(
            z.indices
                .iter()
                .map(|p| (p.name.clone(), p.bound.clone())),
        )
        .collect();
    let formation_decl = ts_decls(&all_formation_params);
    let formation_names: Vec<TokenStream> = all_formation_params
        .iter()
        .map(|(n, _)| quote! { #n })
        .collect();

    let decl = ts_decls(&params);
    let names: Vec<TokenStream> = params.iter().map(|(n, _)| quote! { #n }).collect();
    let idx_decl = ts_decls(&indices);
    let idx_names: Vec<TokenStream> = indices.iter().map(|(n, _)| quote! { #n }).collect();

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
        &TokenStream::new(),
    );

    let intro_items: Vec<TokenStream> = z.ctors.iter().map(|c| emit_intro_ctor(z, c)).collect();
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

    let matcher_arms: Vec<TokenStream> = z.ctors.iter().map(|c| emit_matcher_arm(z, c)).collect();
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

    let as_trait_decl = quote_spanned! { dom.span() =>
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
    let blanket_decl = ts_decls(
        &params
            .iter()
            .cloned()
            .chain(std::iter::once((
                term.clone(),
                quote! { formation::Gate + #has_elim + TypeCheck<#as_type_term> + Dtt::IsDttTerm<Dtt::MetaKind::Zenum> },
            )))
            .collect::<Vec<_>>(),
    );
    let as_trait_applied = app(quote! { AsTrait }, &names);
    let blanket = quote! {
        #[doc = "The blanket witness of the point judgement."]
        impl<#blanket_decl> #as_trait_applied for #term {}
    };

    let conv_impls: Vec<TokenStream> = z.ctors.iter().map(|c| emit_conv_impl(z, c)).collect();
    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the constructors."]
        pub mod conv {
            use super::*;

            #(#conv_impls)*
        }
    };

    let _ = idx_names;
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

/// Emit one constructor's introduction items (`struct`, `Sealed`, `Gate`,
/// `IsDttTerm`, `InferType`).
fn emit_intro_ctor(z: &Zenum, c: &Ctor) -> TokenStream {
    let view = match ctor_view(z, c) {
        Some(v) => v,
        None => {
            return compile_error(
                c.name.span(),
                "du_t3::program!: unsupported zenum constructor shape",
            )
        }
    };
    let dom = z.name.to_string();
    let cname = &c.name;
    let decl = ts_decls(&view.generics);
    let names: Vec<TokenStream> = view.generics.iter().map(|(n, _)| quote! { #n }).collect();
    let applied = app(quote! { #cname }, &names);
    let head = impl_head(&decl);
    let field = if names.is_empty() {
        TokenStream::new()
    } else {
        let tuple = phantom_tuple(&names);
        quote! { (::core::marker::PhantomData<fn() -> #tuple>) }
    };
    let infer_args: Vec<TokenStream> = view
        .ret_coords
        .iter()
        .cloned()
        .chain(
            view.ret_indices
                .iter()
                .map(|(_, val)| rewrite_self(val, &dom)),
        )
        .collect();
    let infer_target = app(quote! { AsType }, &infer_args);
    let ctor_doc = format!("The {cname} constructor.");
    let sealed_doc = format!("The {cname} constructor is sealed.");
    let gate_doc = format!("The {cname} constructor passes the gate.");
    let term_doc = format!("The {cname} constructor is a canonical Zenum term.");
    let infer_doc = format!("The {cname} constructor infers the {dom} type.");
    quote_spanned! { cname.span() =>
        #[doc = #ctor_doc]
        pub struct #applied #field;

        #[doc = #sealed_doc]
        #head seal::Sealed for #applied {}

        #[doc = #gate_doc]
        #head Gate for #applied {}

        #[doc = #term_doc]
        #head Dtt::IsDttTerm<Dtt::MetaKind::Zenum> for #applied {}

        #[doc = #infer_doc]
        #head InferType for #applied {
            type Type = #infer_target;
        }
    }
}

/// Emit one constructor's inlined arm on `Matcher`: fields first, then
/// inductive hypotheses.
fn emit_matcher_arm(z: &Zenum, c: &Ctor) -> TokenStream {
    let view = match ctor_view(z, c) {
        Some(v) => v,
        None => {
            return compile_error(
                c.name.span(),
                "du_t3::program!: unsupported zenum constructor shape",
            )
        }
    };
    let dom = z.name.to_string();
    let cname = &c.name;
    let names: Vec<TokenStream> = z
        .params
        .iter()
        .map(|p| {
            let n = &p.name;
            quote! { #n }
        })
        .collect();
    let motive = app(quote! { Motive }, &names);

    let mut gat: Vec<TokenStream> = Vec::new();
    for (fname, raw_bound) in &view.fields {
        let rewritten = rewrite_self(raw_bound, &dom);
        let b = apply_sigma(&rewritten, &view.sigma);
        gat.push(quote! { #fname: #b });
    }
    for (fname, raw_bound) in &view.fields {
        if is_self_astrait(raw_bound, &dom) {
            let ih = format_ident!("IH_{}", fname);
            let motive_app = if z.indices.is_empty() {
                quote! { <Self::Motive as #motive>::At<#fname> }
            } else {
                let field_idxs: Vec<TokenStream> = z
                    .indices
                    .iter()
                    .map(|idx| {
                        let iname = &idx.name;
                        quote! { #fname::#iname }
                    })
                    .collect();
                quote! { <Self::Motive<#(#field_idxs),*> as #motive>::At<#fname> }
            };
            gat.push(quote! { #ih: TypeCheck<#motive_app> });
        }
    }
    let gat_decl = if gat.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#(#gat),*> }
    };

    let mut ctor_args: Vec<TokenStream> = Vec::new();
    for coord in &view.coords {
        let mapped = view
            .sigma
            .iter()
            .find(|(k, _)| *k == coord.to_string())
            .map(|(_, v)| quote! { #v });
        match mapped {
            Some(t) => ctor_args.push(t),
            None => {
                return compile_error(
                    coord.span(),
                    "du_t3::program!: constructor coordinate missing from result mapping",
                )
            }
        }
    }
    for (fname, _) in &view.fields {
        ctor_args.push(quote! { #fname });
    }
    let ctor_app = app(quote! { #cname }, &ctor_args);
    let out_motive = if z.indices.is_empty() {
        quote! { <Self::Motive as #motive>::At<#ctor_app> }
    } else {
        let ret_idxs: Vec<TokenStream> = view
            .ret_indices
            .iter()
            .map(|(_, val)| apply_sigma(&rewrite_self(val, &dom), &view.sigma))
            .collect();
        quote! { <Self::Motive<#(#ret_idxs),*> as #motive>::At<#ctor_app> }
    };
    let out_bound = quote! { TypeCheck<#out_motive> };
    let arm_doc = format!("The {cname} arm: constructor fields first, then inductive hypotheses.");
    quote! {
        #[doc = #arm_doc]
        type #cname #gat_decl : #out_bound;
    }
}

/// Emit one constructor's conversion-position `HasElim` impl.
fn emit_conv_impl(z: &Zenum, c: &Ctor) -> TokenStream {
    let view = match ctor_view(z, c) {
        Some(v) => v,
        None => {
            return compile_error(
                c.name.span(),
                "du_t3::program!: unsupported zenum constructor shape",
            )
        }
    };
    let dom = z.name.to_string();
    let cname = &c.name;
    let decl = ts_decls(&view.generics);
    let names: Vec<TokenStream> = view.generics.iter().map(|(n, _)| quote! { #n }).collect();
    let applied = app(quote! { #cname }, &names);
    let head = impl_head(&decl);
    let haselim = app(quote! { HasElim }, &view.ret_coords);
    let matcher = app(quote! { Matcher }, &view.ret_coords);
    let m = Ident::new("__M", Span::call_site());

    let idx_impls: Vec<TokenStream> = view
        .ret_indices
        .iter()
        .map(|(iname, val)| {
            let val_rw = rewrite_self(val, &dom);
            quote! { type #iname = #val_rw; }
        })
        .collect();

    let mut elim_args: Vec<TokenStream> = Vec::new();
    for (fname, _) in &view.fields {
        elim_args.push(quote! { #fname });
    }
    for (fname, raw_bound) in &view.fields {
        if is_self_astrait(raw_bound, &dom) {
            elim_args.push(quote! { <#fname as #haselim>::Elim<#m> });
        }
    }
    let elim_rhs = app(quote! { #m::#cname }, &elim_args);
    let doc = format!("The eliminator on the {cname} constructor.");
    quote! {
        #[doc = #doc]
        #head #haselim for #applied {
            #(#idx_impls)*
            type Elim<#m: #matcher> = #elim_rhs;
        }
    }
}
