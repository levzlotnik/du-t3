//! `zenum` elimination emitters: one inlined `Matcher` arm per constructor,
//! carrying the constructor's fields first and its inductive hypotheses after.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::analyze::{apply_sigma, is_self_astrait, rewrite_self, CtorView};
use crate::diagnostics::compile_error;
use crate::emit::render::life_names;
use crate::syntax::{Ctor, Zenum};
use crate::tokens::app;

/// Emit one constructor's inlined arm on `Matcher`: fields first, then
/// inductive hypotheses.
pub fn emit_matcher_arm(z: &Zenum, c: &Ctor, view: &CtorView) -> TokenStream {
    let dom = z.name.to_string();
    let cname = &c.name;
    let mut names: Vec<TokenStream> = life_names(&z.lifetimes);
    names.extend(z.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));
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

    let mut ctor_args: Vec<TokenStream> = life_names(&z.lifetimes);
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
