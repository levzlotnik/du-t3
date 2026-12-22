//! `zenum` elimination emitters: one inlined `Matcher` arm per constructor
//! for both `elim::small::Matcher` (term-level `OfType`) and
//! `elim::large::Matcher` (universe-bumped `LargeInfer`).

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{
    CtorView, apply_sigma, canonical_field_bound, is_self_value, rewrite_self,
};
use crate::diagnostics::compile_error;
use crate::emit::render::life_names;
use crate::ir::DomainIndexTable;
use crate::syntax::{Ctor, Zenum};
use crate::tokens::app;

/// Emit one constructor's inlined arm on `elim::small::Matcher` or
/// `elim::large::Matcher`: canonical fields first, then inductive hypotheses.
fn emit_matcher_arm_kind(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    table: &DomainIndexTable,
    is_large: bool,
) -> TokenStream {
    let dom = z.name.to_string();
    let cname = &c.name;
    let mut param_names: Vec<TokenStream> = life_names(&z.lifetimes);
    param_names.extend(z.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let wrap_bound = |motive_app: TokenStream| -> TokenStream {
        if is_large {
            let mut args = param_names.clone();
            args.push(motive_app);
            app(quote! { LargeInfer }, &args)
        } else {
            quote! { InferType<Type: IsDefEq<#motive_app>> }
        }
    };

    let mut gat: Vec<TokenStream> = Vec::new();
    for (fname, raw_bound) in &view.fields {
        let rewritten = rewrite_self(raw_bound, &dom);
        let sigma_b = apply_sigma(&rewritten, &view.sigma);
        let b = canonical_field_bound(fname, &sigma_b, Some(table));
        gat.push(quote! { #fname: #b });
    }
    for (fname, raw_bound) in &view.fields {
        if is_self_value(raw_bound, &dom) {
            let ih = format_ident!("IH_{}", fname);
            let motive_app = if z.indices.is_empty() {
                let motive = app(quote! { self::Motive }, &param_names);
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
                let mut m_args = param_names.clone();
                m_args.extend(field_idxs.iter().cloned());
                let motive = app(quote! { self::Motive }, &m_args);
                quote! { <Self::Motive<#(#field_idxs),*> as #motive>::At<#fname> }
            };
            let ih_bound = wrap_bound(motive_app);
            gat.push(quote! { #ih: #ih_bound });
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
                );
            }
        }
    }
    for (fname, _) in &view.fields {
        ctor_args.push(quote! { #fname });
    }
    let ctor_app = app(quote! { #cname }, &ctor_args);
    let out_motive = if z.indices.is_empty() {
        let motive = app(quote! { self::Motive }, &param_names);
        quote! { <Self::Motive as #motive>::At<#ctor_app> }
    } else {
        let ret_idxs: Vec<TokenStream> = view
            .ret_indices
            .iter()
            .map(|(_, val)| apply_sigma(&rewrite_self(val, &dom), &view.sigma))
            .collect();
        let mut m_args = param_names.clone();
        m_args.extend(ret_idxs.iter().cloned());
        let motive = app(quote! { self::Motive }, &m_args);
        quote! { <Self::Motive<#(#ret_idxs),*> as #motive>::At<#ctor_app> }
    };
    let out_bound = wrap_bound(out_motive);
    let arm_doc = format!(
        "The {cname} arm: canonical constructor fields first, then inductive hypotheses."
    );
    quote_spanned! { c.name.span() =>
        #[doc = #arm_doc]
        type #cname #gat_decl : #out_bound;
    }
}

/// Emit one constructor's inlined arm on `elim::small::Matcher`.
pub fn emit_matcher_arm(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    table: &DomainIndexTable,
) -> TokenStream {
    emit_matcher_arm_kind(z, c, view, table, false)
}

/// Emit one constructor's inlined arm on `elim::large::Matcher`.
pub fn emit_large_matcher_arm(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    table: &DomainIndexTable,
) -> TokenStream {
    emit_matcher_arm_kind(z, c, view, table, true)
}
