//! `zenum` course-of-values `below` / `BRecOn` emitter (`pub mod below`).
//!
//! Exact 1-to-1 translation of Lean 4's `below`, `brecOn.go`, and `brecOn`,
//! built 100% on `elim::large::Elim` + `elim::small::Elim` + `Unit::AsType` /
//! `Unit::Tt` + `Dtt::{BelowPairType, BelowPair, BelowPairProj}` — zero
//! `NormalForm` bounds, zero fake `BelowAsType`, zero per-ctor helper traits.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::{
    CtorView, apply_sigma, bound_implies_has_eval, canonical_field_bound, is_self_value,
    rewrite_self,
};
use crate::emit::render::{angle, decls_with_lifetimes, life_names, ts_decls};
use crate::ir::DomainIndexTable;
use crate::syntax::{Ctor, Zenum};
use crate::tokens::app;

/// Whether `z` has at least one constructor with a recursive self-domain field.
pub fn has_recursive_ctor(z: &Zenum, views: &[Result<CtorView, TokenStream>]) -> bool {
    let dom = z.name.to_string();
    views.iter().any(|res| {
        res.as_ref().is_ok_and(|view| {
            view.fields
                .iter()
                .any(|(_, raw_bound)| is_self_value(raw_bound, &dom))
        })
    })
}

/// Fold a slice of types `[T_0, ..., T_{k-1}]` into a right-associated
/// `Dtt::BelowPairType` tree (`Unit::AsType` when empty).
fn fold_pair_types(tys: &[TokenStream]) -> TokenStream {
    match tys {
        [] => quote! { Unit::AsType },
        [single] => single.clone(),
        [head, rest @ ..] => {
            let tail = fold_pair_types(rest);
            quote! { Dtt::BelowPairType<#head, #tail> }
        }
    }
}

/// Fold a slice of terms `[E_0, ..., E_{k-1}]` into a right-associated
/// `Dtt::BelowPair` tree (`Unit::Tt` when empty).
fn fold_pair_terms(terms: &[TokenStream]) -> TokenStream {
    match terms {
        [] => quote! { Unit::Tt },
        [single] => single.clone(),
        [head, rest @ ..] => {
            let tail = fold_pair_terms(rest);
            quote! { Dtt::BelowPair<#head, #tail> }
        }
    }
}

/// Emit `pub mod below` for a recursive `zenum` (or empty `TokenStream` for a
/// non-recursive `zenum`).
pub fn emit_below_mod(
    z: &Zenum,
    views: &[Result<CtorView, TokenStream>],
    params: &[(Ident, TokenStream)],
    indices: &[(Ident, TokenStream)],
    table: &DomainIndexTable,
) -> TokenStream {
    if !has_recursive_ctor(z, views) {
        return TokenStream::new();
    }

    let dom = z.name.to_string();
    let lifetimes = &z.lifetimes;
    let decl = decls_with_lifetimes(lifetimes, params);
    let generics = angle(&decl);
    let mut param_names: Vec<TokenStream> = life_names(lifetimes);
    param_names.extend(params.iter().map(|(n, _)| quote! { #n }));

    let idx_decl = ts_decls(indices);
    let idx_names: Vec<TokenStream> = indices.iter().map(|(n, _)| quote! { #n }).collect();
    let mut all_names = param_names.clone();
    all_names.extend(idx_names.iter().cloned());

    let mut motive_all_params = params.to_vec();
    motive_all_params.extend(indices.iter().cloned());
    let motive_decl = decls_with_lifetimes(lifetimes, &motive_all_params);

    let mf_trait = app(quote! { MotiveFamily }, &param_names);
    let mf_motive_assoc = if indices.is_empty() {
        let m_bound = app(quote! { small::Motive }, &param_names);
        quote! { type Motive: #m_bound; }
    } else {
        let m_bound = app(quote! { small::Motive }, &all_names);
        quote! { type Motive<#idx_decl>: #m_bound; }
    };

    let m_ident = Ident::new("__BRecM", Span::call_site());
    let f_ident = Ident::new("__BRecF", Span::call_site());
    let p_ident = {
        let mut s = String::from("__BRecP");
        while motive_all_params.iter().any(|(n, _)| *n == s) {
            s.push('_');
        }
        Ident::new(&s, Span::call_site())
    };

    let mut below_matcher_arms: Vec<TokenStream> = Vec::new();
    let mut step_arms: Vec<TokenStream> = Vec::new();
    let mut brec_matcher_arms: Vec<TokenStream> = Vec::new();

    for (c, view_res) in z.ctors.iter().zip(views.iter()) {
        let Ok(view) = view_res else {
            continue;
        };
        emit_ctor_below_arms(
            z,
            c,
            view,
            &dom,
            &param_names,
            &m_ident,
            &f_ident,
            table,
            &mut below_matcher_arms,
            &mut step_arms,
            &mut brec_matcher_arms,
        );
    }

    let large_matcher_trait = app(quote! { large::Matcher }, &param_names);
    let large_default_motive = app(quote! { large::DefaultMotive }, &all_names);
    let large_motive_assoc = if indices.is_empty() {
        quote! { type Motive = #large_default_motive; }
    } else {
        quote! { type Motive<#idx_decl> = #large_default_motive; }
    };

    let mut bm_impl_params = params.to_vec();
    bm_impl_params.push((m_ident.clone(), mf_trait.clone()));
    let bm_impl_decl = decls_with_lifetimes(lifetimes, &bm_impl_params);

    let mut below_alias_params: Vec<TokenStream> = life_names(lifetimes);
    below_alias_params.extend(params.iter().map(|(n, _)| quote! { #n }));
    below_alias_params.push(quote! { #m_ident });
    below_alias_params.push(quote! { #p_ident });

    let large_elim_trait = app(quote! { large::Elim }, &param_names);
    let intro_trait = app(quote! { Intro }, &param_names);
    let mut p_sort_args = param_names.clone();
    for (iname, _) in indices {
        p_sort_args.push(quote! { <#p_ident as #intro_trait>::#iname });
    }
    let p_sort_bump = app(quote! { large::SortBump }, &p_sort_args);
    let mut p_large_infer_args = param_names.clone();
    p_large_infer_args.push(p_sort_bump);
    let p_large_infer = app(quote! { large::LargeInfer }, &p_large_infer_args);

    let small_elim_at_idx = if indices.is_empty() {
        app(quote! { small::Elim }, &param_names)
    } else {
        let mut args = param_names.clone();
        for (n, b) in indices {
            if bound_implies_has_eval(b) {
                args.push(quote! { #n: IsDefEq<#n> });
            } else {
                args.push(quote! { #n = #n });
            }
        }
        app(quote! { small::Elim }, &args)
    };

    let mut brec_motive_impl_params = motive_all_params.clone();
    brec_motive_impl_params.push((m_ident.clone(), mf_trait.clone()));
    let brec_motive_impl_decl = decls_with_lifetimes(lifetimes, &brec_motive_impl_params);
    let small_motive_trait = app(quote! { small::Motive }, &all_names);
    let m_at_p = if indices.is_empty() {
        quote! { <<#m_ident as #mf_trait>::Motive as #small_motive_trait>::At<#p_ident> }
    } else {
        quote! { <<#m_ident as #mf_trait>::Motive<#(#idx_names),*> as #small_motive_trait>::At<#p_ident> }
    };
    let mut below_p_args = param_names.clone();
    below_p_args.push(quote! { #m_ident });
    below_p_args.push(quote! { #p_ident });
    let below_p = app(quote! { Below }, &below_p_args);

    let brec_motive_struct_args: Vec<TokenStream> = if indices.is_empty() {
        vec![quote! { #m_ident }]
    } else {
        let mut v = vec![quote! { #m_ident }];
        v.extend(idx_names.iter().cloned());
        v
    };
    let brec_motive_app = app(quote! { BRecMotive }, &brec_motive_struct_args);
    let brec_motive_phantom = if brec_motive_struct_args.len() == 1 {
        quote! { #m_ident }
    } else {
        quote! { (#(#brec_motive_struct_args),*) }
    };

    let step_trait = app(quote! { BRecStep }, &param_names);
    let small_matcher_trait = app(quote! { small::Matcher }, &param_names);
    let mut brec_matcher_impl_params = params.to_vec();
    brec_matcher_impl_params.push((f_ident.clone(), step_trait));
    let brec_matcher_impl_decl = decls_with_lifetimes(lifetimes, &brec_matcher_impl_params);

    let brec_motive_assoc = if indices.is_empty() {
        quote! { type Motive = BRecMotive<#f_ident::Motive>; }
    } else {
        let mut bm_args = vec![quote! { #f_ident::Motive }];
        bm_args.extend(idx_names.iter().cloned());
        let bm_app = app(quote! { BRecMotive }, &bm_args);
        quote! { type Motive<#idx_decl> = #bm_app; }
    };

    let mut brec_on_params = param_names.clone();
    brec_on_params.push(quote! { #p_ident });
    brec_on_params.push(quote! { #f_ident });
    let small_elim_trait = app(quote! { small::Elim }, &param_names);

    let _ = motive_decl;

    let mut kind_as_type_args: Vec<TokenStream> = lifetimes
        .iter()
        .map(|_| quote! { 'static })
        .collect();
    for _ in 0..(params.len() + indices.len()) {
        kind_as_type_args.push(quote! { Unit::AsType });
    }
    let kind_as_type = app(quote! { AsType }, &kind_as_type_args);

    quote! {
        #[doc = "Course-of-values `below` / `BRecOn` recursion (exact Lean 4 `below` + `brecOn.go` + `brecOn` built on `elim::large` + `elim::small`)."]
        pub mod below {
            use super::elim::large::{self, LargeInfer, SortBump, SortWrap};
            use super::elim::small;
            use super::*;

            #[doc = "Target small motive family parameterized over indices (Lean's `motive`)."]
            pub trait MotiveFamily #generics : Dtt::BelowMotiveFamily {
                #[doc = "The small motive at the domain's indices."]
                #mf_motive_assoc
            }

            #[doc = "Large matcher computing Lean's `below` course-of-values `Type` via `elim::large::Elim`."]
            pub struct BelowLargeMatcher<#m_ident>(::core::marker::PhantomData<fn() -> #m_ident>);

            impl<#m_ident> Dtt::Expr for BelowLargeMatcher<#m_ident> {
                type __DttExprKind = Dtt::ExprKind::BelowLargeMatcher<#kind_as_type>;
            }

            impl<#bm_impl_decl> #large_matcher_trait for BelowLargeMatcher<#m_ident> {
                #large_motive_assoc

                #(#below_matcher_arms)*
            }

            #[doc = "Course-of-values table `Type` below `P` (exact Lean `below`)."]
            pub type Below<#(#below_alias_params),*> =
                <<#p_ident as #large_elim_trait>::Rec<BelowLargeMatcher<#m_ident>> as #p_large_infer>::__DttUnwrap;

            #[doc = "Small motive for `brecOn.go`: `PProd (M::At<P>) (Below<..., M, P>)`."]
            pub struct BRecMotive<#(#brec_motive_struct_args),*>(
                ::core::marker::PhantomData<fn() -> #brec_motive_phantom>,
            );

            impl<#(#brec_motive_struct_args),*> Dtt::Expr for #brec_motive_app {
                type __DttExprKind = Dtt::ExprKind::BRecMotive<#kind_as_type>;
            }

            impl<#brec_motive_impl_decl> #small_motive_trait for #brec_motive_app {
                type At<#p_ident: #small_elim_at_idx> = Dtt::BelowPairType<#m_at_p, #below_p>;
            }

            #[doc = "Step arms implemented by multi-step structural recursive functions (Lean's `F` in `brecOn`)."]
            pub trait BRecStep #generics : Dtt::BRecStep {
                #[doc = "The target small motive family."]
                type Motive: #mf_trait;

                #(#step_arms)*
            }

            #[doc = "Small matcher constructing the `Dtt::BelowPair` course-of-values tree (Lean's `brecOn.go`)."]
            pub struct BRecMatcher<#f_ident>(::core::marker::PhantomData<fn() -> #f_ident>);

            impl<#f_ident> Dtt::Expr for BRecMatcher<#f_ident> {
                type __DttExprKind = Dtt::ExprKind::BRecMatcher<#kind_as_type>;
            }

            impl<#brec_matcher_impl_decl> #small_matcher_trait for BRecMatcher<#f_ident> {
                #brec_motive_assoc

                #(#brec_matcher_arms)*
            }

            #[doc = "Course-of-values eliminator `brecOn.go` returning `Dtt::BelowPair<Answer, Below>`."]
            pub type BRecOnGo<#(#brec_on_params),*> =
                <#p_ident as #small_elim_trait>::Rec<BRecMatcher<#f_ident>>;

            #[doc = "Course-of-values eliminator `brecOn`: `(brecOn.go X F).1`."]
            pub type BRecOn<#(#brec_on_params),*> =
                <BRecOnGo<#(#brec_on_params),*> as Dtt::BelowPairProj>::Fst;
        }
    }
}

/// Emit the `BelowLargeMatcher`, `BRecStep`, and `BRecMatcher` arms for one constructor.
#[allow(clippy::too_many_arguments)]
fn emit_ctor_below_arms(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    dom: &str,
    param_names: &[TokenStream],
    m_ident: &Ident,
    f_ident: &Ident,
    table: &DomainIndexTable,
    below_matcher_arms: &mut Vec<TokenStream>,
    step_arms: &mut Vec<TokenStream>,
    brec_matcher_arms: &mut Vec<TokenStream>,
) {
    let cname = &c.name;

    let mut ctor_args: Vec<TokenStream> = life_names(&z.lifetimes);
    for coord in &view.coords {
        if let Some((_, v)) = view.sigma.iter().find(|(k, _)| *k == coord.to_string()) {
            ctor_args.push(quote! { #v });
        }
    }
    for (fname, _) in &view.fields {
        ctor_args.push(quote! { #fname });
    }
    let ctor_app = app(quote! { #cname }, &ctor_args);

    let ret_idxs: Vec<TokenStream> = view
        .ret_indices
        .iter()
        .map(|(_, val)| apply_sigma(&rewrite_self(val, dom), &view.sigma))
        .collect();

    let mut ret_sort_args = param_names.to_vec();
    ret_sort_args.extend(ret_idxs.iter().cloned());

    let mf_trait = app(quote! { MotiveFamily }, param_names);
    let motive_at_ctor = |mf_path: TokenStream| -> TokenStream {
        if z.indices.is_empty() {
            let m_trait = app(quote! { small::Motive }, param_names);
            quote! { <<#mf_path as #mf_trait>::Motive as #m_trait>::At<#ctor_app> }
        } else {
            let mut m_args = param_names.to_vec();
            m_args.extend(ret_idxs.iter().cloned());
            let m_trait = app(quote! { small::Motive }, &m_args);
            quote! { <<#mf_path as #mf_trait>::Motive<#(#ret_idxs),*> as #m_trait>::At<#ctor_app> }
        }
    };

    let motive_at_field = |mf_path: TokenStream, fname: &Ident| -> TokenStream {
        if z.indices.is_empty() {
            let m_trait = app(quote! { small::Motive }, param_names);
            quote! { <<#mf_path as #mf_trait>::Motive as #m_trait>::At<#fname> }
        } else {
            let field_idxs: Vec<TokenStream> = z
                .indices
                .iter()
                .map(|idx| {
                    let iname = &idx.name;
                    quote! { #fname::#iname }
                })
                .collect();
            let mut m_args = param_names.to_vec();
            m_args.extend(field_idxs.iter().cloned());
            let m_trait = app(quote! { small::Motive }, &m_args);
            quote! { <<#mf_path as #mf_trait>::Motive<#(#field_idxs),*> as #m_trait>::At<#fname> }
        }
    };

    let mut field_gats: Vec<TokenStream> = Vec::new();
    let mut field_names: Vec<TokenStream> = Vec::new();
    let mut rec_fields: Vec<Ident> = Vec::new();
    for (fname, raw_bound) in &view.fields {
        let rewritten = rewrite_self(raw_bound, dom);
        let sigma_b = apply_sigma(&rewritten, &view.sigma);
        let b = canonical_field_bound(fname, &sigma_b, Some(table));
        field_gats.push(quote! { #fname: #b });
        field_names.push(quote! { #fname });
        if is_self_value(raw_bound, dom) {
            rec_fields.push(fname.clone());
        }
    }

    let mut bm_gats = field_gats.clone();
    let mut child_pair_tys: Vec<TokenStream> = Vec::new();
    for fname in &rec_fields {
        let ih = format_ident!("IH_{}", fname);
        let mut f_sort_args = param_names.to_vec();
        for idx in &z.indices {
            let iname = &idx.name;
            f_sort_args.push(quote! { #fname::#iname });
        }
        let f_sort = app(quote! { SortBump }, &f_sort_args);
        let mut li_args = param_names.to_vec();
        li_args.push(f_sort);
        let li_trait = app(quote! { LargeInfer }, &li_args);
        bm_gats.push(quote! { #ih: #li_trait });
        let m_f = motive_at_field(quote! { #m_ident }, fname);
        child_pair_tys.push(quote! { Dtt::BelowPairType<#m_f, #ih::__DttUnwrap> });
    }
    let below_ty = fold_pair_types(&child_pair_tys);
    let mut wrap_args = ret_sort_args;
    wrap_args.push(below_ty);
    let sort_wrap_app = app(quote! { SortWrap }, &wrap_args);
    let bm_gat_decl = if bm_gats.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#(#bm_gats),*> }
    };
    below_matcher_arms.push(quote! {
        type #cname #bm_gat_decl = #sort_wrap_app;
    });

    let b_param = Ident::new("__Below", Span::call_site());
    let mut step_gats = field_gats.clone();
    let step_below_ty = if rec_fields.is_empty() {
        quote! { Unit::AsType }
    } else {
        let mut b_args = param_names.to_vec();
        b_args.push(quote! { Self::Motive });
        b_args.push(ctor_app.clone());
        app(quote! { Below }, &b_args)
    };
    step_gats.push(quote! { #b_param: InferType<Type: IsDefEq<#step_below_ty>> });
    let step_out = motive_at_ctor(quote! { Self::Motive });
    step_arms.push(quote! {
        #[doc = "Step arm."]
        type #cname<#(#step_gats),*>: InferType<Type: IsDefEq<#step_out>>;
    });

    let mut rec_gats = field_gats;
    let mut ih_terms: Vec<TokenStream> = Vec::new();
    for fname in &rec_fields {
        let ih = format_ident!("IH_{}", fname);
        let m_f = motive_at_field(quote! { #f_ident::Motive }, fname);
        let mut bf_args = param_names.to_vec();
        bf_args.push(quote! { #f_ident::Motive });
        bf_args.push(quote! { #fname });
        let below_f = app(quote! { Below }, &bf_args);
        rec_gats.push(quote! { #ih: InferType<Type: IsDefEq<Dtt::BelowPairType<#m_f, #below_f>>> });
        ih_terms.push(quote! { #ih });
    }
    let below_val = fold_pair_terms(&ih_terms);
    let mut step_call_args = field_names;
    step_call_args.push(below_val.clone());
    let step_call = quote! { #f_ident::#cname<#(#step_call_args),*> };
    let rec_gat_decl = if rec_gats.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#(#rec_gats),*> }
    };
    brec_matcher_arms.push(quote! {
        type #cname #rec_gat_decl = Dtt::BelowPair<#step_call, #below_val>;
    });
}
