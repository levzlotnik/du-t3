//! `_match_k` emission under the MLTT + NbE ABI across all four `MatchKind`
//! variants (`Small`, `SmallBelow`, `Large`, `LargeBelow`):
//! - `Small`: stripped `Input`, `ArmCheck` with synthetic `__RetIdx_<Idx>`,
//!   `MatchAsType` (evaluating to `RetAsType` when non-indexed so `IH` needs
//!   zero double `Eval` and a single outer `where` clause), `Motive`, `Matcher`.
//! - `SmallBelow`: Lean-exact `Dom::below::{MotiveFamily, BRecStep, BRecMatcher}`
//!   + `Dtt::BelowPairProj`.
//! - `Large`: direct `Dom::elim::large::{DefaultMotive, Matcher, SortWrap}`
//!   (delegated to `emit/cascade/match_large.rs`).
//! - `LargeBelow`: Lean-exact `Dom::below::BRecStep` with `Motive = large::SortBump`
//!   and `LargeInfer<SortBump>` arms (plus nested `LargeBelow` matchers).

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{Oblig, bound_implies_has_eval, canonical_field_bound, dedup_obligs};
use crate::convention::names;
use crate::emit::cascade::emit_child_mod;
use crate::emit::cascade::match_carrier::{emit_nested_match_carrier, emit_small_arm_cancall};
use crate::emit::cascade::match_large::{
    emit_large_match_capture, emit_match_as_type, emit_scrut_atb_check,
};
use crate::emit::cascade::traits::{abi_ident, scope_imports};
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, impl_head, impl_head_spanned, life_decls,
    life_names, life_phantoms, module_allow, phantom_tuple, ts_decls, where_ts,
};
use crate::ir::{ArmBody, DomainIndexTable, MatchCaptureSpec, MatchKind, ScopeNesting};
use crate::tokens::{app, is_lifetime};

/// Emit one `_match_k` capture module from `MatchCaptureSpec`.
pub(crate) fn emit_match_capture(
    spec: &MatchCaptureSpec,
    table: &DomainIndexTable,
) -> TokenStream {
    if spec.kind == MatchKind::Large {
        return emit_large_match_capture(spec);
    }

    let mod_name = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, mod_name);

    let lifetimes = &spec.input_telescope.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let use_below_step = spec.is_top_match && spec.kind.is_below();
    let is_large_below = spec.kind == MatchKind::LargeBelow;

    let input_id = abi_ident(names::INPUT);
    let input_ref = app(quote! { #input_id }, &life_args);
    let expr_id = abi_ident(names::EXPR);
    let expr_kind_id = abi_ident(names::EXPR_KIND_ASSOC);
    let has_eval_id = abi_ident(names::HAS_EVAL);
    let eval_out_id = abi_ident(names::NF_ASSOC);
    let arm_check_id = abi_ident(names::ARM_CHECK);
    let arm_check_ref = app(quote! { #arm_check_id }, &life_args);
    let match_as_type_id = abi_ident(names::MATCH_AS_TYPE);

    let input_types: Vec<TokenStream> = spec
        .input_telescope
        .params
        .iter()
        .zip(spec.self_input_bounds.iter())
        .map(|(p, b)| {
            let bound = b.clone().unwrap_or_default();
            assoc_type_decl(&p.name, &bound, p.name.span())
        })
        .collect();

    let armcheck_ret_idx_items: Vec<TokenStream> = spec
        .ret_idx_items
        .iter()
        .map(|(iname, uses_def_eq)| {
            let assoc = format_ident!("__RetIdx_{}", iname);
            if *uses_def_eq {
                quote! { type #assoc: HasEval; }
            } else {
                quote! { type #assoc; }
            }
        })
        .collect();

    let self_ret = &spec.self_ret;
    let arm_check_trait_where = where_ts(&spec.arm_check_where);
    let arm_check_decl = if is_large_below {
        TokenStream::new()
    } else {
        quote! {
            #[doc = "Definition-time arm return-type check and result projection."]
            pub trait #arm_check_id #life_generics : Dtt::ArmCheck + #input_ref + #has_eval_id #arm_check_trait_where {
                #(#armcheck_ret_idx_items)*

                #[doc = "The checked arm result."]
                type Result: #self_ret;
            }
        }
    };

    let dom_path = &spec.dom_path;
    let dom_life_args: Vec<TokenStream> = spec
        .dom_params
        .iter()
        .filter(|p| is_lifetime(p))
        .cloned()
        .collect();
    let dom_non_life_params: Vec<TokenStream> = spec
        .dom_params
        .iter()
        .filter(|p| !is_lifetime(p))
        .cloned()
        .collect();

    let dom_param_pairs: Vec<(Ident, TokenStream)> = spec
        .dom_param_decls
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
        .collect();
    let idx_params: Vec<(Ident, Ident, TokenStream)> = spec
        .dom_indices
        .iter()
        .map(|idx| {
            let collides = dom_param_pairs.iter().any(|(n, _)| *n == idx.name);
            let gen_name = if collides {
                format_ident!("__Idx_{}", idx.name)
            } else {
                idx.name.clone()
            };
            (idx.name.clone(), gen_name, idx.bound.clone().unwrap_or_default())
        })
        .collect();

    let extra_mat_params: Vec<(Ident, TokenStream)> = spec
        .match_as_type_nf
        .as_ref()
        .map(|m| m.extra_params.clone())
        .unwrap_or_default();
    let mat_param_names: Vec<TokenStream> = spec
        .match_as_type_nf
        .as_ref()
        .map(|m| m.mat_params.iter().map(|(n, _)| quote! { #n }).collect())
        .unwrap_or_default();
    let extra_mat_names: Vec<TokenStream> = extra_mat_params
        .iter()
        .map(|(n, _)| quote! { #n })
        .collect();

    let mut motive_struct_unb: Vec<(Ident, TokenStream)> = dom_param_pairs
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    for (n, _) in &extra_mat_params {
        motive_struct_unb.push((n.clone(), TokenStream::new()));
    }
    for (_, g, _) in &idx_params {
        motive_struct_unb.push((g.clone(), TokenStream::new()));
    }
    let motive_struct_decl = decls_with_lifetimes(lifetimes, &motive_struct_unb);
    let motive_struct_head = impl_head(&motive_struct_decl);

    let mut motive_impl_pairs: Vec<(Ident, TokenStream)> = dom_param_pairs.clone();
    motive_impl_pairs.extend(extra_mat_params.clone());
    for (_, g, b) in &idx_params {
        motive_impl_pairs.push((g.clone(), b.clone()));
    }
    let motive_impl_decl = decls_with_lifetimes(lifetimes, &motive_impl_pairs);
    let motive_impl_head = impl_head(&motive_impl_decl);

    let mut motive_names: Vec<TokenStream> = life_args.clone();
    motive_names.extend(motive_struct_unb.iter().map(|(n, _)| quote! { #n }));
    let motive_app = app(quote! { Motive }, &motive_names);

    let mut kind_as_type_args: Vec<TokenStream> = dom_life_args.clone();
    for _ in 0..(dom_param_pairs.len() + idx_params.len()) {
        kind_as_type_args.push(quote! { Unit::AsType });
    }
    let kind_as_type = app(quote! { #dom_path::AsType }, &kind_as_type_args);

    let mut kind_motive_args: Vec<TokenStream> = life_args.clone();
    for _ in 0..motive_struct_unb.len() {
        kind_motive_args.push(quote! { Unit::AsType });
    }
    let kind_motive = app(quote! { Motive }, &kind_motive_args);

    let mut kind_matcher_args: Vec<TokenStream> = life_args.clone();
    for _ in 0..spec.captures.len() {
        kind_matcher_args.push(quote! { Unit::AsType });
    }
    let kind_matcher = if use_below_step {
        app(quote! { StepImpl }, &kind_matcher_args)
    } else {
        app(quote! { Matcher }, &kind_matcher_args)
    };

    let mut arm_items = TokenStream::new();
    let mut matcher_arms = TokenStream::new();

    for arm in &spec.arms {
        let arm_struct = &arm.arm_struct_name;

        let mut struct_unbounded: Vec<(Ident, TokenStream)> = Vec::new();
        for c in &arm.arm_captures {
            struct_unbounded.push((c.name.clone(), TokenStream::new()));
        }
        for (fname, _) in &arm.fields {
            struct_unbounded.push((fname.clone(), TokenStream::new()));
        }
        for (ih, _) in &arm.ih_params {
            struct_unbounded.push((ih.clone(), TokenStream::new()));
        }
        let struct_decl = decls_with_lifetimes(lifetimes, &struct_unbounded);
        let struct_head = impl_head_spanned(&struct_decl, arm.span);

        let mut arm_arg_names: Vec<TokenStream> = life_args.clone();
        arm_arg_names.extend(struct_unbounded.iter().map(|(n, _)| quote! { #n }));
        let arm_app = app(quote! { #arm_struct }, &arm_arg_names);

        let mut impl_pairs: Vec<(Ident, TokenStream)> = Vec::new();
        if spec.kind == MatchKind::Small && !use_below_step {
            for (n, raw_b) in &arm.arm_captures_raw {
                impl_pairs.push((n.clone(), canonical_field_bound(n, raw_b, Some(table))));
            }
        } else {
            for c in &arm.arm_captures {
                impl_pairs.push((c.name.clone(), c.bound.clone().unwrap_or_default()));
            }
        }
        for (fname, fbound) in &arm.fields {
            impl_pairs.push((fname.clone(), fbound.clone()));
        }
        for (ih, ibound) in &arm.ih_params {
            impl_pairs.push((ih.clone(), ibound.clone()));
        }
        let impl_decl = decls_with_lifetimes(lifetimes, &impl_pairs);
        let arm_impl_head = impl_head_spanned(&impl_decl, arm.span);

        let ctor_app = &arm.ctor_app;
        let dom_intro = &spec.dom_intro;
        let arm_sort_bump = {
            let mut sargs = spec.dom_params.clone();
            for (orig_name, _, _) in &idx_params {
                sargs.push(quote! { <#ctor_app as #dom_intro>::#orig_name });
            }
            app(quote! { #dom_path::elim::large::SortBump }, &sargs)
        };
        let arm_large_infer = {
            let mut li_args = spec.dom_params.clone();
            li_args.push(arm_sort_bump.clone());
            app(quote! { #dom_path::elim::large::LargeInfer }, &li_args)
        };

        if arm.first_for_ctor {
            let struct_def = if arm_arg_names.is_empty() {
                quote_spanned! { arm.span => #[doc(hidden)] pub struct #arm_struct; }
            } else {
                let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
                phantoms.extend(struct_unbounded.iter().map(|(n, _)| quote! { #n }));
                let tuple = phantom_tuple(&phantoms);
                quote_spanned! { arm.span =>
                    #[doc(hidden)]
                    pub struct #arm_struct<#struct_decl>(::core::marker::PhantomData<fn() -> #tuple>);
                }
            };

            let arm_expr_kind = quote! {
                Dtt::ExprKind::MatchArm<
                    #kind_as_type,
                    #kind_motive,
                    #kind_matcher,
                >
            };

            let infer_impl = if is_large_below {
                if idx_params.is_empty() && spec.dom_params.is_empty() {
                    quote_spanned! { arm.span =>
                        #struct_head InferType for #arm_app {
                            type Type = #arm_sort_bump;
                        }
                    }
                } else {
                    let mut infer_pairs: Vec<(Ident, TokenStream)> = Vec::new();
                    for c in &arm.arm_captures {
                        infer_pairs.push((c.name.clone(), c.bound.clone().unwrap_or_default()));
                    }
                    for (fname, mb) in &arm.matcher_fields {
                        infer_pairs.push((fname.clone(), mb.clone()));
                    }
                    for (ih, _) in &arm.ih_params {
                        infer_pairs.push((ih.clone(), TokenStream::new()));
                    }
                    let infer_decl = decls_with_lifetimes(lifetimes, &infer_pairs);
                    let infer_head = impl_head_spanned(&infer_decl, arm.span);
                    quote_spanned! { arm.span =>
                        #infer_head InferType for #arm_app {
                            type Type = #arm_sort_bump;
                        }
                    }
                }
            } else if idx_params.is_empty() {
                if mat_param_names.is_empty() {
                    quote_spanned! { arm.span =>
                        #struct_head InferType for #arm_app {
                            type Type = #match_as_type_id;
                        }
                    }
                } else {
                    let mut infer_pairs: Vec<(Ident, TokenStream)> = Vec::new();
                    for c in &arm.arm_captures {
                        infer_pairs.push((c.name.clone(), c.bound.clone().unwrap_or_default()));
                    }
                    for (fname, mb) in &arm.matcher_fields {
                        infer_pairs.push((fname.clone(), mb.clone()));
                    }
                    for (ih, _) in &arm.ih_params {
                        infer_pairs.push((ih.clone(), TokenStream::new()));
                    }
                    let infer_decl = decls_with_lifetimes(lifetimes, &infer_pairs);
                    let infer_head = impl_head_spanned(&infer_decl, arm.span);
                    let arm_infer_ty = quote! { #match_as_type_id<#(#mat_param_names),*> };
                    quote_spanned! { arm.span =>
                        #infer_head InferType for #arm_app {
                            type Type = #arm_infer_ty;
                        }
                    }
                }
            } else {
                let mut infer_pairs: Vec<(Ident, TokenStream)> = Vec::new();
                for c in &arm.arm_captures {
                    infer_pairs.push((c.name.clone(), c.bound.clone().unwrap_or_default()));
                }
                for (fname, mb) in &arm.matcher_fields {
                    infer_pairs.push((fname.clone(), mb.clone()));
                }
                for (ih, _) in &arm.ih_params {
                    infer_pairs.push((ih.clone(), TokenStream::new()));
                }
                let infer_decl = decls_with_lifetimes(lifetimes, &infer_pairs);
                let infer_head = impl_head_spanned(&infer_decl, arm.span);
                let arm_idx_args: Vec<TokenStream> = idx_params
                    .iter()
                    .map(|(orig_name, _, _)| quote! { <#ctor_app as #dom_intro>::#orig_name })
                    .collect();
                let arm_infer_ty = quote! { #match_as_type_id<#(#arm_idx_args),*> };
                quote_spanned! { arm.span =>
                    #infer_head InferType for #arm_app {
                        type Type = #arm_infer_ty;
                    }
                }
            };

            arm_items.extend(quote_spanned! { arm.span =>
                #[doc = "The arm carrier record."]
                #struct_def

                #struct_head Dtt::#expr_id for #arm_app {
                    type #expr_kind_id = #arm_expr_kind;
                }

                #infer_impl
            });

            let mut gat_params: Vec<TokenStream> = arm
                .matcher_fields
                .iter()
                .map(|(n, b)| {
                    if b.is_empty() {
                        quote! { #n }
                    } else {
                        quote! { #n: #b }
                    }
                })
                .collect();
            for (ih, ib) in &arm.ih_params {
                gat_params.push(quote! { #ih: #ib });
            }
            let gat_decl = if gat_params.is_empty() {
                TokenStream::new()
            } else {
                quote! { <#(#gat_params),*> }
            };
            let ctor_name = &arm.ctor_name;
            matcher_arms.extend(quote_spanned! { arm.span =>
                type #ctor_name #gat_decl = #arm_app;
            });
        }

        let input_assigns: Vec<TokenStream> = arm
            .input_assigns
            .iter()
            .map(|(n, expr)| quote! { type #n = #expr; })
            .collect();
        let mut input_obligs: Vec<Oblig> = arm.restored_where.clone();
        for (n, c) in &arm.arm_capture_let_canons {
            input_obligs.push(Oblig {
                pred: quote! { #n: HasEval<__NF: #c> },
            });
        }
        let arm_input_where = where_ts(&dedup_obligs(input_obligs.clone()));

        if arm.first_for_ctor && !is_large_below {
            arm_items.extend(quote_spanned! { arm.span =>
                #arm_impl_head #input_ref for #arm_app #arm_input_where {
                    #(#input_assigns)*
                }
            });
        }

        if let ArmBody::Compute {
            rhs_span,
            expr,
            canon_expr,
            cancalls,
            obligs,
            ret_idx_assigns,
            arm_ret_spec,
        } = &arm.body
        {
            if is_large_below {
                let mut lb_obligs = input_obligs;
                lb_obligs.extend(obligs.iter().cloned());
                let lb_where = where_ts(&dedup_obligs(lb_obligs));
                arm_items.extend(quote_spanned! { *rhs_span =>
                    #arm_impl_head #arm_large_infer for #arm_app #lb_where {
                        type __DttUnwrap = #expr;
                    }
                });
            } else if spec.kind == MatchKind::Small && !use_below_step {
                arm_items.extend(emit_small_arm_cancall(
                    spec,
                    arm,
                    &arm_app,
                    &arm_impl_head,
                    &arm_check_ref,
                    &input_obligs,
                    *rhs_span,
                    expr,
                    canon_expr,
                    cancalls,
                    obligs,
                    ret_idx_assigns,
                    arm_ret_spec,
                    table,
                ));
            } else {
                let mut compute_obligs = input_obligs;
                compute_obligs.extend(obligs.iter().cloned());
                for cc in cancalls {
                    compute_obligs.push(Oblig {
                        pred: quote! { Dtt::Evaluator: #cc },
                    });
                }
                compute_obligs.push(Oblig {
                    pred: quote! { #expr: HasEval },
                });
                let compute_where = where_ts(&dedup_obligs(compute_obligs));

                let eval_out = quote_spanned! { *rhs_span => type #eval_out_id = Eval<#expr>; };
                let ret_idx_items_out: Vec<TokenStream> = ret_idx_assigns
                    .iter()
                    .map(|(assoc, val)| quote! { type #assoc = #val; })
                    .collect();
                let check_res = quote_spanned! { *rhs_span => type Result = #expr; };

                arm_items.extend(quote_spanned! { arm.span =>
                    #arm_impl_head #has_eval_id for #arm_app #compute_where {
                        #eval_out
                    }

                    #arm_impl_head #arm_check_ref for #arm_app #compute_where {
                        #(#ret_idx_items_out)*
                        #check_res
                    }
                });
            }
        }
    }

    let cap_pairs: Vec<(Ident, TokenStream)> = if spec.kind == MatchKind::Small && !use_below_step {
        spec.raw_captures
            .iter()
            .map(|(n, raw_b)| (n.clone(), canonical_field_bound(n, raw_b, Some(table))))
            .collect()
    } else {
        spec.captures
            .iter()
            .map(|c| (c.name.clone(), c.bound.clone().unwrap_or_default()))
            .collect()
    };
    let cap_unbounded: Vec<(Ident, TokenStream)> = spec
        .captures
        .iter()
        .map(|c| (c.name.clone(), TokenStream::new()))
        .collect();
    let cap_impl_decl = decls_with_lifetimes(lifetimes, &cap_pairs);
    let cap_impl_head = impl_head_spanned(&cap_impl_decl, span);
    let cap_struct_decl = decls_with_lifetimes(lifetimes, &cap_unbounded);
    let cap_struct_head = impl_head(&cap_struct_decl);
    let mut cap_names: Vec<TokenStream> = life_args.clone();
    cap_names.extend(spec.captures.iter().map(|c| {
        let n = &c.name;
        quote! { #n }
    }));
    let matcher_app = app(quote! { Matcher }, &cap_names);

    let motive_struct_def = if motive_names.is_empty() {
        quote! { #[doc(hidden)] pub struct Motive; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(motive_struct_unb.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { #[doc(hidden)] pub struct Motive<#motive_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let matcher_struct_def = if cap_names.is_empty() {
        quote! { #[doc(hidden)] pub struct Matcher; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(cap_unbounded.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { #[doc(hidden)] pub struct Matcher<#cap_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let mut motive_trait_args: Vec<TokenStream> = dom_life_args.clone();
    motive_trait_args.extend(dom_param_pairs.iter().map(|(n, _)| quote! { #n }));
    motive_trait_args.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
    let dom_motive = app(quote! { #dom_path::Motive }, &motive_trait_args);
    let dom_matcher = app(quote! { #dom_path::Matcher }, &spec.dom_params);

    let mut elim_at_args: Vec<TokenStream> = dom_life_args.clone();
    elim_at_args.extend(dom_param_pairs.iter().map(|(n, _)| quote! { #n }));
    for (orig_name, gen_name, bound) in &idx_params {
        if bound_implies_has_eval(bound) {
            elim_at_args.push(quote! { #orig_name: IsDefEq<#gen_name> });
        } else {
            elim_at_args.push(quote! { #orig_name = #gen_name });
        }
    }
    let elim_at_idx = app(quote! { #dom_path::Elim }, &elim_at_args);

    let (match_as_type_def, motive_at_rhs) =
        emit_match_as_type(spec, is_large_below, &idx_params, &motive_trait_args);

    let at_binder = {
        let mut s = String::from("__At");
        while motive_impl_pairs.iter().any(|(n, _)| n == &s) {
            s.push('_');
        }
        Ident::new(&s, span)
    };

    let matcher_motive_item = if idx_params.is_empty() {
        let mut m_args = life_args.clone();
        m_args.extend(dom_non_life_params.iter().cloned());
        m_args.extend(extra_mat_names.iter().cloned());
        let m_app = app(quote! { Motive }, &m_args);
        quote! { type Motive = #m_app; }
    } else {
        let idx_decl_pairs: Vec<(Ident, TokenStream)> = idx_params
            .iter()
            .map(|(_, g, b)| (g.clone(), b.clone()))
            .collect();
        let idx_decl_ts = ts_decls(&idx_decl_pairs);
        let mut m_args = life_args.clone();
        m_args.extend(dom_non_life_params.iter().cloned());
        m_args.extend(extra_mat_names.iter().cloned());
        m_args.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
        let m_app = app(quote! { Motive }, &m_args);
        quote! { type Motive<#idx_decl_ts> = #m_app; }
    };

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

    let child_mods: Vec<TokenStream> = spec
        .child_mods
        .iter()
        .map(|c| emit_child_mod(c, table))
        .collect();
    let nested_match_carrier = emit_nested_match_carrier(spec, table);

    let matcher_and_motive_items = if use_below_step {
        let mf_unb: Vec<(Ident, TokenStream)> = extra_mat_params
            .iter()
            .map(|(n, _)| (n.clone(), TokenStream::new()))
            .collect();
        let mf_unb_decl = decls_with_lifetimes(lifetimes, &mf_unb);
        let mf_struct_head = impl_head(&mf_unb_decl);
        let mut mf_names: Vec<TokenStream> = life_args.clone();
        mf_names.extend(extra_mat_names.iter().cloned());
        let mf_app = app(quote! { MotiveFam }, &mf_names);
        let mf_struct_def = if mf_names.is_empty() {
            quote! { #[doc(hidden)] pub struct MotiveFam; }
        } else {
            let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
            ph.extend(extra_mat_names.iter().cloned());
            let tuple = phantom_tuple(&ph);
            quote! { #[doc(hidden)] pub struct MotiveFam<#mf_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
        };
        let mut mf_impl_pairs = dom_param_pairs.clone();
        mf_impl_pairs.extend(extra_mat_params.clone());
        let mf_impl_decl = decls_with_lifetimes(lifetimes, &mf_impl_pairs);
        let mf_impl_head = impl_head(&mf_impl_decl);
        let mut mf_dom_args: Vec<TokenStream> = dom_life_args.clone();
        mf_dom_args.extend(dom_param_pairs.iter().map(|(n, _)| quote! { #n }));
        let dom_motive_fam = app(quote! { #dom_path::below::MotiveFamily }, &mf_dom_args);
        let mf_motive_item = if idx_params.is_empty() {
            let mut m_args = life_args.clone();
            m_args.extend(dom_param_pairs.iter().map(|(n, _)| quote! { #n }));
            m_args.extend(extra_mat_names.iter().cloned());
            let m_app = app(quote! { Motive }, &m_args);
            quote! { type Motive = #m_app; }
        } else {
            let idx_decl_pairs: Vec<(Ident, TokenStream)> = idx_params
                .iter()
                .map(|(_, g, b)| (g.clone(), b.clone()))
                .collect();
            let idx_decl_ts = ts_decls(&idx_decl_pairs);
            let mut m_args = life_args.clone();
            m_args.extend(dom_param_pairs.iter().map(|(n, _)| quote! { #n }));
            m_args.extend(extra_mat_names.iter().cloned());
            m_args.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
            let m_app = app(quote! { Motive }, &m_args);
            quote! { type Motive<#idx_decl_ts> = #m_app; }
        };

        let step_app = app(quote! { StepImpl }, &cap_names);
        let step_struct_def = if cap_names.is_empty() {
            quote! { #[doc(hidden)] pub struct StepImpl; }
        } else {
            let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
            phantoms.extend(cap_unbounded.iter().map(|(n, _)| quote! { #n }));
            let tuple = phantom_tuple(&phantoms);
            quote! { #[doc(hidden)] pub struct StepImpl<#cap_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
        };
        let dom_step = app(quote! { #dom_path::below::BRecStep }, &spec.dom_params);
        quote_spanned! { span =>
            #match_as_type_def

            #[doc = "The match motive."]
            #motive_struct_def

            #motive_struct_head Dtt::#expr_id for #motive_app {
                type #expr_kind_id = Dtt::ExprKind::Motive<#kind_as_type>;
            }

            #motive_impl_head #dom_motive for #motive_app {
                type At<#at_binder: #elim_at_idx> = #motive_at_rhs;
            }

            #[doc = "Motive family adapter for `Dom::below::BRecStep`."]
            #mf_struct_def

            #mf_struct_head Dtt::#expr_id for #mf_app {
                type #expr_kind_id = Dtt::ExprKind::BelowMotiveFamily<#kind_as_type, #kind_motive>;
            }

            #mf_impl_head #dom_motive_fam for #mf_app {
                #mf_motive_item
            }

            #[doc = "The course-of-values `below::BRecStep` implementation."]
            #step_struct_def

            #cap_struct_head Dtt::#expr_id for #step_app {
                type #expr_kind_id = Dtt::ExprKind::BRecStepImpl<#kind_as_type, #kind_motive>;
            }

            #cap_impl_head #dom_step for #step_app #matcher_where {
                type Motive = #mf_app;
                #matcher_arms
            }
        }
    } else {
        quote_spanned! { span =>
            #match_as_type_def

            #[doc = "The match motive."]
            #motive_struct_def

            #motive_struct_head Dtt::#expr_id for #motive_app {
                type #expr_kind_id = Dtt::ExprKind::Motive<#kind_as_type>;
            }

            #motive_impl_head #dom_motive for #motive_app {
                type At<#at_binder: #elim_at_idx> = #motive_at_rhs;
            }

            #[doc = "The exhaustive match-arms record."]
            #matcher_struct_def

            #cap_struct_head Dtt::#expr_id for #matcher_app {
                type #expr_kind_id = Dtt::ExprKind::Matcher<#kind_as_type, #kind_motive>;
            }

            #cap_impl_head #dom_matcher for #matcher_app #matcher_where {
                #matcher_motive_item
                #matcher_arms
            }
        }
    };

    let input_decl = if is_large_below {
        TokenStream::new()
    } else {
        quote! {
            #[doc = "The stripped capture telescope."]
            pub trait Input #life_generics : Dtt::MatchInput {
                #(#input_types)*
            }
        }
    };

    quote_spanned! { span =>
        #[doc = "The match capture module: arms, motive, complete matcher, and definition-time arm check."]
        #[doc(hidden)]
        #lint
        pub mod #mod_name {
            #imports

            #input_decl

            #arm_check_decl

            #arm_items

            #matcher_and_motive_items

            #nested_match_carrier

            #scrut_atb_check

            #(#child_mods)*
        }
    }
}
