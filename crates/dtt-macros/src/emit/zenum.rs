//! Emission for `zenum` inductive domains.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{app, apply_sigma, ctor_view, is_self_astrait, rewrite_self};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::{angle, emit_formation_mod, impl_head, phantom_tuple, ts_decls};
use crate::syntax::{Ctor, Zenum};

/// Emit one `zenum` module carrying the uniform `{formation, intro, elim,
/// conv}` domain contract plus `AsTrait` and its blanket.
pub fn emit_zenum(z: &Zenum) -> TokenStream {
    let dom = &z.name;
    let dom_str = dom.to_string();
    let params: Vec<(Ident, TokenStream)> = z
        .params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let decl = ts_decls(&params);
    let names: Vec<TokenStream> = z.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }).collect();
    let generics = angle(&decl);
    let as_type = app(quote! { AsType }, &names);
    let motive = app(quote! { Motive }, &names);
    let matcher = app(quote! { Matcher }, &names);
    let has_elim = app(quote! { HasElim }, &names);

    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "constructors",
        abi::KIND_ZENUM,
        &decl,
        &names,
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

    let matcher_arms: Vec<TokenStream> = z.ctors.iter().map(|c| emit_matcher_arm(z, c)).collect();
    let elim = quote! {
        #[doc = "The elimination position: the motive, the matcher record with inlined arms, and the eliminator."]
        pub mod elim {
            use super::*;

            #[doc = "The motive family over points of the domain."]
            pub trait Motive #generics {
                #[doc = "The motive's value at a point."]
                type At<P: #has_elim>: Type;
            }

            #[doc = "The match arms record — exhaustive iff all arms are present. Each arm carries the constructor's fields first, then its inductive hypotheses."]
            pub trait Matcher #generics {
                #[doc = "The matcher's motive."]
                type Motive: #motive;

                #(#matcher_arms)*
            }

            #[doc = "The eliminator: every point of the domain eliminates."]
            pub trait HasElim #generics : Sized {
                #[doc = "The eliminator's output, checked at the motive's value on Self."]
                type Elim<M: #matcher>: TypeCheck<<M::Motive as #motive>::At<Self>>;
            }
        }
    };

    let as_trait_decl = quote_spanned! { dom.span() =>
        #[doc = "The point judgement: gate, checking judgement, eliminator, and DTT term marker together."]
        pub trait AsTrait #generics : formation::Gate + TypeCheck<#as_type> + #has_elim + Dtt::IsDttTerm<Dtt::MetaKind::Zenum> {}
    };
    let term = Ident::new("Term", Span::call_site());
    let blanket_decl = ts_decls(
        &params
            .iter()
            .cloned()
            .chain(std::iter::once((
                term.clone(),
                quote! { formation::Gate + TypeCheck<#as_type> + #has_elim + Dtt::IsDttTerm<Dtt::MetaKind::Zenum> },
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

    let zenum_doc = format!(
        "The {dom_str} domain: formation, introduction, elimination, conversion, and the point judgement that ties them together."
    );
    quote! {
        #[doc = #zenum_doc]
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
        }
    }
}

/// Emit one constructor's introduction items (`struct`, `Sealed`, `Gate`,
/// `InferType`).
fn emit_intro_ctor(z: &Zenum, c: &Ctor) -> TokenStream {
    let view = match ctor_view(z, c) {
        Some(v) => v,
        None => return compile_error(c.name.span(), "dtt!: unsupported zenum constructor shape"),
    };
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
    let infer_target = app(quote! { AsType }, &view.ret_coords);
    let dom = z.name.to_string();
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
        None => return compile_error(c.name.span(), "dtt!: unsupported zenum constructor shape"),
    };
    let dom = z.name.to_string();
    let cname = &c.name;
    let names: Vec<TokenStream> = z.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }).collect();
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
            gat.push(quote! { #ih: TypeCheck<<Self::Motive as #motive>::At<#fname>> });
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
                    "dtt!: constructor coordinate missing from result mapping",
                )
            }
        }
    }
    for (fname, _) in &view.fields {
        ctor_args.push(quote! { #fname });
    }
    let ctor_app = app(quote! { #cname }, &ctor_args);
    let out_bound = quote! { TypeCheck<<Self::Motive as #motive>::At<#ctor_app>> };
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
        None => return compile_error(c.name.span(), "dtt!: unsupported zenum constructor shape"),
    };
    let dom = z.name.to_string();
    let cname = &c.name;
    let decl = ts_decls(&view.generics);
    let names: Vec<TokenStream> = view.generics.iter().map(|(n, _)| quote! { #n }).collect();
    let applied = app(quote! { #cname }, &names);
    let head = impl_head(&decl);
    let haselim = app(quote! { HasElim }, &view.ret_coords);
    let matcher = app(quote! { Matcher }, &view.ret_coords);
    let m = Ident::new("M", Span::call_site());

    let mut elim_args: Vec<TokenStream> = Vec::new();
    for (fname, _) in &view.fields {
        elim_args.push(quote! { #fname });
    }
    for (fname, raw_bound) in &view.fields {
        if is_self_astrait(raw_bound, &dom) {
            elim_args.push(quote! { <#fname as #haselim>::Elim<#m> });
        }
    }
    let elim_rhs = app(quote! { M::#cname }, &elim_args);
    let doc = format!("The eliminator on the {cname} constructor.");
    quote! {
        #[doc = #doc]
        #head #haselim for #applied {
            type Elim<#m: #matcher> = #elim_rhs;
        }
    }
}
