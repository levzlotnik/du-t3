//! Large-elimination (`MatchKind::Large`), `MatchAsType`, and scrutinee ATB
//! check emission helpers split out from `emit/cascade/match_.rs`.

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{Oblig, bound_implies_has_eval, dedup_obligs};
use crate::convention::names;
use crate::emit::cascade::traits::{abi_ident, scope_imports};
use crate::emit::render::{
    decls_with_lifetimes, impl_head, life_names, life_phantoms, module_allow, phantom_tuple,
    ts_decls, where_ts,
};
use crate::ir::{ArmBody, MatchCaptureSpec, ScopeNesting, ScrutAtbCheck};
use crate::tokens::{app, is_lifetime};

/// Emit a direct `MatchKind::Large` (`Dom::elim::large::Matcher` with
/// `DefaultMotive` and `SortWrap` arms — zero `MatchAsType` / `TypeSort`).
pub(crate) fn emit_large_match_capture(spec: &MatchCaptureSpec) -> TokenStream {
    let mod_name = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, mod_name);

    let lifetimes = &spec.input_telescope.lifetimes;
    let life_args = life_names(lifetimes);
    let dom_path = &spec.dom_path;
    let dom_intro = &spec.dom_intro;

    let cap_pairs: Vec<(Ident, TokenStream)> = spec
        .captures
        .iter()
        .map(|c| (c.name.clone(), c.bound.clone().unwrap_or_default()))
        .collect();
    let cap_unbounded: Vec<(Ident, TokenStream)> = spec
        .captures
        .iter()
        .map(|c| (c.name.clone(), TokenStream::new()))
        .collect();
    let cap_impl_decl = decls_with_lifetimes(lifetimes, &cap_pairs);
    let cap_impl_head = impl_head(&cap_impl_decl);
    let cap_struct_decl = decls_with_lifetimes(lifetimes, &cap_unbounded);
    let cap_struct_head = impl_head(&cap_struct_decl);
    let mut cap_names: Vec<TokenStream> = life_args.clone();
    cap_names.extend(spec.captures.iter().map(|c| {
        let n = &c.name;
        quote! { #n }
    }));
    let matcher_app = app(quote! { Matcher }, &cap_names);
    let matcher_struct_def = if cap_names.is_empty() {
        quote! { #[doc(hidden)] pub struct Matcher; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(cap_unbounded.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { #[doc(hidden)] pub struct Matcher<#cap_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let idx_params: Vec<(Ident, Ident, TokenStream)> = spec
        .dom_indices
        .iter()
        .map(|idx| (idx.name.clone(), idx.name.clone(), idx.bound.clone().unwrap_or_default()))
        .collect();
    let motive_item = if idx_params.is_empty() {
        let dm = app(quote! { #dom_path::elim::large::DefaultMotive }, &spec.dom_params);
        quote! { type Motive = #dm; }
    } else {
        let idx_decl_pairs: Vec<(Ident, TokenStream)> = idx_params
            .iter()
            .map(|(_, g, b)| (g.clone(), b.clone()))
            .collect();
        let idx_decl_ts = ts_decls(&idx_decl_pairs);
        let mut dm_args = spec.dom_params.clone();
        dm_args.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
        let dm = app(quote! { #dom_path::elim::large::DefaultMotive }, &dm_args);
        quote! { type Motive<#idx_decl_ts> = #dm; }
    };

    let mut matcher_arms = TokenStream::new();
    for arm in &spec.arms {
        let ctor_name = &arm.ctor_name;
        let mut gat_params: Vec<TokenStream> = arm
            .matcher_fields
            .iter()
            .map(|(n, b)| if b.is_empty() { quote! { #n } } else { quote! { #n: #b } })
            .collect();
        for (ih, ib) in &arm.ih_params {
            gat_params.push(quote! { #ih: #ib });
        }
        let gat_decl = if gat_params.is_empty() {
            TokenStream::new()
        } else {
            quote! { <#(#gat_params),*> }
        };
        let ArmBody::Compute { expr, .. } = &arm.body else {
            continue;
        };
        let ctor_app = &arm.ctor_app;
        let mut wrap_args = spec.dom_params.clone();
        for (orig_name, _, _) in &idx_params {
            wrap_args.push(quote! { <#ctor_app as #dom_intro>::#orig_name });
        }
        wrap_args.push(expr.clone());
        let sort_wrap = app(quote! { #dom_path::elim::large::SortWrap }, &wrap_args);
        matcher_arms.extend(quote_spanned! { arm.span =>
            type #ctor_name #gat_decl = #sort_wrap;
        });
    }

    let dom_large_matcher = app(quote! { #dom_path::elim::large::Matcher }, &spec.dom_params);
    let mut matcher_wheres = spec.capture_index_preds.clone();
    for (n, c) in &spec.capture_let_canons {
        matcher_wheres.push(Oblig {
            pred: quote! { #n: HasEval<__NF: #c> },
        });
    }
    let matcher_where = where_ts(&dedup_obligs(matcher_wheres));
    let scrut_atb_check = spec
        .scrut_atb_check
        .as_ref()
        .map(emit_scrut_atb_check)
        .unwrap_or_default();

    let mut kind_as_type_args: Vec<TokenStream> = spec
        .dom_params
        .iter()
        .filter(|p| is_lifetime(p))
        .cloned()
        .collect();
    let non_life_dom_count = spec
        .dom_params
        .iter()
        .filter(|p| !is_lifetime(p))
        .count()
        + idx_params.len();
    for _ in 0..non_life_dom_count {
        kind_as_type_args.push(quote! { Unit::AsType });
    }
    let kind_as_type = app(quote! { #dom_path::AsType }, &kind_as_type_args);
    let kind_default_motive = app(
        quote! { #dom_path::elim::large::DefaultMotive },
        &kind_as_type_args,
    );

    quote_spanned! { span =>
        #[doc = "The large-elimination match module (`Dom::elim::large::Matcher` with `SortWrap`)."]
        #[doc(hidden)]
        #lint
        pub mod #mod_name {
            #imports

            #[doc = "The exhaustive large match-arms record."]
            #matcher_struct_def

            #cap_struct_head Dtt::Expr for #matcher_app {
                type __DttExprKind = Dtt::ExprKind::Matcher<#kind_as_type, #kind_default_motive>;
            }

            #cap_impl_head #dom_large_matcher for #matcher_app #matcher_where {
                #motive_item
                #matcher_arms
            }

            #scrut_atb_check
        }
    }
}

/// Emit `MatchAsType` (when applicable) and compute the RHS of `Motive::At<...>`.
pub(crate) fn emit_match_as_type(
    spec: &MatchCaptureSpec,
    is_large_below: bool,
    idx_params: &[(Ident, Ident, TokenStream)],
    motive_trait_args: &[TokenStream],
) -> (TokenStream, TokenStream) {
    let dom_path = &spec.dom_path;
    let expr_id = abi_ident(names::EXPR);
    let expr_kind_id = abi_ident(names::EXPR_KIND_ASSOC);
    let has_eval_id = abi_ident(names::HAS_EVAL);
    let eval_out_id = abi_ident(names::NF_ASSOC);
    let match_as_type_id = abi_ident(names::MATCH_AS_TYPE);

    if is_large_below {
        let sb = app(quote! { #dom_path::elim::large::SortBump }, motive_trait_args);
        (TokenStream::new(), sb)
    } else if !idx_params.is_empty() {
        let mat_unb: Vec<(Ident, TokenStream)> = idx_params
            .iter()
            .map(|(_, g, _)| (g.clone(), TokenStream::new()))
            .collect();
        let mat_unb_decl = ts_decls(&mat_unb);
        let mat_names: Vec<TokenStream> =
            idx_params.iter().map(|(_, g, _)| quote! { #g }).collect();
        let mat_phantom = phantom_tuple(&mat_names);
        let mat_app = app(quote! { #match_as_type_id }, &mat_names);
        let mat_eval_pairs: Vec<(Ident, TokenStream)> = idx_params
            .iter()
            .map(|(_, g, b)| {
                if bound_implies_has_eval(b) {
                    (g.clone(), quote! { HasEval })
                } else {
                    (g.clone(), TokenStream::new())
                }
            })
            .collect();
        let mat_eval_decl = ts_decls(&mat_eval_pairs);
        let mat_eval_outs: Vec<TokenStream> = idx_params
            .iter()
            .map(|(_, g, b)| {
                if bound_implies_has_eval(b) {
                    quote! { Eval<#g> }
                } else {
                    quote! { #g }
                }
            })
            .collect();
        let mat_eval_out = app(quote! { #match_as_type_id }, &mat_eval_outs);
        let def = quote! {
            #[doc = "Index-parameterized motive type former for this match."]
            #[doc(hidden)]
            pub struct #match_as_type_id<#mat_unb_decl>(::core::marker::PhantomData<fn() -> #mat_phantom>);

            impl<#mat_unb_decl> Dtt::#expr_id for #mat_app {
                type #expr_kind_id = Dtt::ExprKind::InternalType;
            }
            impl<#mat_eval_decl> Dtt::#has_eval_id for #mat_app {
                type #eval_out_id = #mat_eval_out;
            }
            impl<#mat_eval_decl> Type for #mat_app {}
        };
        (def, mat_app)
    } else if let Some(mat_nf) = &spec.match_as_type_nf {
        let nf_body = &mat_nf.nf_body;
        if mat_nf.mat_params.is_empty() {
            let def = quote! {
                #[doc = "Constant motive type former evaluating to the match's real return `Type`."]
                #[doc(hidden)]
                pub struct #match_as_type_id;

                impl Dtt::#expr_id for #match_as_type_id {
                    type #expr_kind_id = Dtt::ExprKind::InternalType;
                }
                impl Dtt::#has_eval_id for #match_as_type_id {
                    type #eval_out_id = #nf_body;
                }
                impl Type for #match_as_type_id {}
            };
            (def, quote! { #match_as_type_id })
        } else {
            let mat_unb: Vec<(Ident, TokenStream)> = mat_nf
                .mat_params
                .iter()
                .map(|(n, _)| (n.clone(), TokenStream::new()))
                .collect();
            let mat_unb_decl = ts_decls(&mat_unb);
            let mat_names: Vec<TokenStream> = mat_nf
                .mat_params
                .iter()
                .map(|(n, _)| quote! { #n })
                .collect();
            let mat_phantom = phantom_tuple(&mat_names);
            let mat_app = app(quote! { #match_as_type_id }, &mat_names);
            let mat_eval_pairs: Vec<(Ident, TokenStream)> = mat_nf
                .mat_params
                .iter()
                .map(|(n, _)| (n.clone(), quote! { HasEval }))
                .collect();
            let mat_eval_decl = ts_decls(&mat_eval_pairs);
            let mat_ty_decl = ts_decls(&mat_nf.mat_params);
            let def = quote! {
                #[doc = "Parameterized motive type former evaluating to the match's real return `Type`."]
                #[doc(hidden)]
                pub struct #match_as_type_id<#mat_unb_decl>(::core::marker::PhantomData<fn() -> #mat_phantom>);

                impl<#mat_unb_decl> Dtt::#expr_id for #mat_app {
                    type #expr_kind_id = Dtt::ExprKind::InternalType;
                }
                impl<#mat_eval_decl> Dtt::#has_eval_id for #mat_app {
                    type #eval_out_id = #nf_body;
                }
                impl<#mat_ty_decl> Type for #mat_app {}
            };
            (def, mat_app)
        }
    } else {
        let def = quote! {
            #[doc = "Zero-generic constant motive type former for this match."]
            #[doc(hidden)]
            pub struct #match_as_type_id;

            impl Dtt::#expr_id for #match_as_type_id {
                type #expr_kind_id = Dtt::ExprKind::InternalType;
            }
            impl Dtt::#has_eval_id for #match_as_type_id {
                type #eval_out_id = Self;
            }
            impl Type for #match_as_type_id {}
        };
        (def, quote! { #match_as_type_id })
    }
}

/// Emit the definition-time check verifying that a variable scrutinee satisfies
/// explicit ATB index bindings in `match V as Dom::Value<..., Idx = Expr>`.
/// Uses `#[doc(hidden)] pub fn` so no `#[allow(dead_code)]` is needed.
pub(crate) fn emit_scrut_atb_check(chk: &ScrutAtbCheck) -> TokenStream {
    let assert_pairs = chk.assert_telescope.as_pairs();
    let assert_decl = decls_with_lifetimes(&chk.assert_telescope.lifetimes, &assert_pairs);
    let check_pairs = chk.check_telescope.as_pairs();
    let check_decl = decls_with_lifetimes(&chk.check_telescope.lifetimes, &check_pairs);
    let check_where = where_ts(&chk.check_where);
    let call_args = &chk.check_call_args;
    let call = if call_args.is_empty() {
        quote! { _assert_scrut() }
    } else {
        quote! { _assert_scrut::<#(#call_args),*>() }
    };
    quote! {
        #[doc(hidden)]
        pub fn _assert_scrut<#assert_decl>() {}

        #[doc(hidden)]
        pub fn _scrut_atb_check<#check_decl>() #check_where {
            #call;
        }
    }
}
