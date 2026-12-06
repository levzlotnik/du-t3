//! The `Unit`-motive exhaustiveness witness (`_match_k_check`) of one match:
//! a local `{Dom}::Motive` and `{Dom}::Matcher` impl whose completeness rustc
//! checks, so a missing arm fails with `E0046`.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{
    arm_field_bound, capture_closure, has_interface, is_recursive_arm_field, split_pat_args,
    split_scrut_type, strip_scrut_atb_bounds, Oblig,
};
use crate::diagnostics::compile_error;
use crate::emit::render::{
    decls_with_lifetimes, impl_head, life_names, life_phantoms, phantom_tuple, ts_decls, where_ts,
};
use crate::syntax::{Arm, LifetimeParam, Match};
use crate::tokens::{app, path_ts};

/// Emit the `Unit`-motive exhaustiveness witness (`_match_k_check`) for one
/// match, implementing the real `{Dom}::Motive` and `{Dom}::Matcher` (supporting
/// both non-indexed domains and ATB-indexed GADTs); `scrut_ty` is the resolved
/// scrutinee type.
///
/// For an ATB-indexed domain, an index binding written as `Idx: Bound = Expr`
/// bounds the witness's motive parameter with that `Bound`, while an index
/// binding written without one (`Idx = Expr`) leaves the parameter unbounded.
/// Nothing is inferred from the written value: `{Dom}::Motive` itself checks
/// whatever bound it declares on its `type Idx` against the witness's
/// `type Idx = Idx`, so an index declared unbounded is matched by writing its
/// binding unbounded too.
///
/// Each arm field is restated with the bound the domain's `Matcher` GAT
/// declares for it (see `analyze::arm_field_bound`).
pub fn emit_witness(
    m: &Match,
    idx: usize,
    scrut_slot: Option<usize>,
    lifetimes: &[LifetimeParam],
    telescope: &[(Ident, TokenStream)],
    scrut_ty: &TokenStream,
    sig_obligs: &[Oblig],
) -> TokenStream {
    let st = match split_scrut_type(scrut_ty) {
        Some(v) => v,
        None => {
            return compile_error(
                m.span,
                "du_t3::program!: scrutinee type must be `Domain::AsTrait<...>`",
            )
        }
    };
    let dom = path_ts(&st.dom);
    let param_args = &st.params;

    let mut param_scan = TokenStream::new();
    for p in param_args {
        param_scan.extend(p.clone());
    }
    let p_gens = capture_closure(&param_scan, telescope);
    let p_gen_decl = decls_with_lifetimes(lifetimes, &p_gens);
    let mut p_gen_ref: Vec<TokenStream> = life_names(lifetimes);
    p_gen_ref.extend(p_gens.iter().map(|(n, _)| quote! { #n }));
    let p_gen_head = impl_head(&p_gen_decl);

    let indexed = !st.atbs.is_empty();
    let idx_decls: Vec<(Ident, TokenStream)> = st
        .atbs
        .iter()
        .map(|a| (a.name.clone(), a.bound.clone().unwrap_or_default()))
        .collect();

    let motive_gens: Vec<(Ident, TokenStream)> = p_gens
        .iter()
        .cloned()
        .chain(idx_decls.iter().cloned())
        .collect();
    let motive_gen_decl = decls_with_lifetimes(lifetimes, &motive_gens);
    let mut motive_gen_ref: Vec<TokenStream> = life_names(lifetimes);
    motive_gen_ref.extend(motive_gens.iter().map(|(n, _)| quote! { #n }));
    let motive_gen_head = impl_head(&motive_gen_decl);

    let motive_struct = app(quote! { Motive }, &motive_gen_ref);
    let matcher_struct = app(quote! { Matcher }, &p_gen_ref);
    let mut motive_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    motive_phantoms.extend(motive_gens.iter().map(|(n, _)| quote! { #n }));
    let mut matcher_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    matcher_phantoms.extend(p_gens.iter().map(|(n, _)| quote! { #n }));
    let motive_decl = if motive_gen_ref.is_empty() {
        quote! { struct #motive_struct; }
    } else {
        let tuple = phantom_tuple(&motive_phantoms);
        quote! { struct #motive_struct(::core::marker::PhantomData<fn() -> #tuple>); }
    };
    let matcher_decl = if p_gen_ref.is_empty() {
        quote! { struct #matcher_struct; }
    } else {
        let tuple = phantom_tuple(&matcher_phantoms);
        quote! { struct #matcher_struct(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let motive_path = app(quote! { #dom::Motive }, param_args);
    let matcher_path = app(quote! { #dom::Matcher }, param_args);

    let has_elim_at_self_idx = if !indexed {
        app(quote! { #dom::HasElim }, param_args)
    } else {
        let mut args = param_args.clone();
        for (inm, _) in &idx_decls {
            args.push(quote! { #inm = Self::#inm });
        }
        app(quote! { #dom::HasElim }, &args)
    };

    let motive_idx_items: Vec<TokenStream> = idx_decls
        .iter()
        .map(|(inm, _)| quote! { type #inm = #inm; })
        .collect();

    let matcher_motive_item = if !indexed {
        quote! { type Motive = #motive_struct; }
    } else {
        let idx_decl_ts = ts_decls(&idx_decls);
        quote! { type Motive<#idx_decl_ts> = #motive_struct; }
    };

    let at_binder = {
        let mut name = String::from("__At");
        while motive_gens.iter().any(|(n, _)| n.to_string() == name) {
            name.push('_');
        }
        Ident::new(&name, m.span)
    };

    let local_motive = quote! {
        #[doc = "The Unit motive."]
        #motive_decl

        #[doc = "The motive's value is Unit::AsType at every point."]
        #motive_gen_head #motive_path for #motive_struct {
            #(#motive_idx_items)*
            type At<#at_binder: #has_elim_at_self_idx> = Unit::AsType;
        }
    };

    let mut distinct: Vec<&Arm> = Vec::new();
    for arm in &m.arms {
        if !distinct.iter().any(|a| a.ctor == arm.ctor) {
            distinct.push(arm);
        }
    }

    let mut matcher_impls: Vec<TokenStream> = Vec::new();
    for arm in &distinct {
        let ctor_name = arm
            .ctor
            .last()
            .expect("the constructor path has at least one segment");
        let (_, typed) = split_pat_args(&arm.args);
        let mut gat: Vec<TokenStream> = Vec::new();
        for (n, b) in &typed {
            let restated = arm_field_bound(b, &st);
            gat.push(quote! { #n: #restated });
        }
        for (n, b) in &typed {
            if !has_interface(b) && is_recursive_arm_field(b, &st) {
                let ih = format_ident!("IH_{}", n);
                gat.push(quote! { #ih: TypeCheck<Unit::AsType> });
            }
        }
        let gat_decl = if gat.is_empty() {
            TokenStream::new()
        } else {
            quote! { <#(#gat),*> }
        };
        matcher_impls.push(quote! {
            type #ctor_name #gat_decl = Unit::Tt;
        });
    }

    let scrut_atb_check = if !st.atbs.is_empty() {
        if let Some(slot) = scrut_slot {
            let scrut_id = &telescope[slot].0;
            let stripped_ty = strip_scrut_atb_bounds(&st);
            let tel_decl = decls_with_lifetimes(lifetimes, telescope);
            let sig_where = where_ts(sig_obligs);
            let mut assert_gens: Vec<(Ident, TokenStream)> = p_gens.clone();
            let mut atb_scan = TokenStream::new();
            for a in &st.atbs {
                atb_scan.extend(a.value.clone());
            }
            let extra_caps = capture_closure(&atb_scan, telescope);
            for c in extra_caps {
                if !assert_gens.iter().any(|(n, _)| *n == c.0) {
                    assert_gens.push(c);
                }
            }
            let scrut_s = Ident::new("__S", m.span);
            let mut assert_decls = assert_gens.clone();
            assert_decls.push((scrut_s.clone(), stripped_ty));
            let assert_decl_ts = decls_with_lifetimes(lifetimes, &assert_decls);
            let mut assert_call_args: Vec<TokenStream> = life_names(lifetimes);
            assert_call_args.extend(assert_gens.iter().map(|(n, _)| quote! { #n }));
            assert_call_args.push(quote! { #scrut_id });
            quote! {
                #[doc = "Checks that the scrutinee satisfies the ATB index bindings written in the match."]
                fn _assert_scrut<#assert_decl_ts>() {}
                #[doc = "Invokes `_assert_scrut` in the enclosing telescope."]
                fn _scrut_atb_check<#tel_decl>() #sig_where {
                    _assert_scrut::<#(#assert_call_args),*>();
                }
            }
        } else {
            TokenStream::new()
        }
    } else {
        TokenStream::new()
    };

    let wname = format_ident!("_match_{}_check", idx);
    let doc = format!(
        "The match-{idx} exhaustiveness witness: the arms form a complete matcher at the Unit motive, so a missing arm fails here with E0046."
    );
    quote_spanned! { m.span =>
        #[allow(dead_code)]
        #[doc = #doc]
        mod #wname {
            use super::*;

            #local_motive

            #[doc = "The complete matcher."]
            #matcher_decl

            #[doc = "All arms are present, at the Unit motive."]
            #p_gen_head #matcher_path for #matcher_struct {
                #matcher_motive_item

                #(#matcher_impls)*
            }

            #scrut_atb_check
        }
    }
}
