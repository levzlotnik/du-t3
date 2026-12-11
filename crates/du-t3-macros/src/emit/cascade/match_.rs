//! `_match_k` emission under the `Expr` / `Eval` ABI: stripped `Input`,
//! 0-generic `ArmCheck`, `MatchAsType`, unbounded `Arm*` carriers implementing
//! `Expr` + `InferType` + `Input` (+ `Eval` and `ArmCheck` for computing arms),
//! `Motive`, `Matcher` (real `E0046` exhaustiveness), `=> !` impossible arms,
//! and optional definition-time ATB check.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{dedup_obligs, subst_idents};
use crate::convention::names;
use crate::emit::cascade::emit_child_mod;
use crate::emit::cascade::traits::{abi_ident, scope_imports};
use crate::emit::meta::meta_const;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, impl_head, impl_head_spanned, life_decls,
    life_names, life_phantoms, module_allow, phantom_tuple, ts_decls, where_ts,
};
use crate::ir::{ArmBody, MatchCaptureSpec, ScopeNesting, ScrutAtbCheck};
use crate::tokens::app;

/// Emit one `_match_k` capture module from `MatchCaptureSpec`.
pub(crate) fn emit_match_capture(spec: &MatchCaptureSpec) -> TokenStream {
    let mod_name = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, mod_name);
    let meta = meta_const(span, &spec.meta);

    let lifetimes = &spec.input_telescope.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let input_id = abi_ident(names::INPUT);
    let input_ref = app(quote! { #input_id }, &life_args);
    let expr_id = abi_ident(names::EXPR);
    let expr_kind_id = abi_ident(names::EXPR_KIND_ASSOC);
    let eval_id = abi_ident(names::EVAL);
    let eval_out_id = abi_ident(names::EVAL_OUT_ASSOC);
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

    let ret_self = &spec.ret.self_bound;
    let arm_check_where = where_ts(&spec.ret.self_precond_obligs);
    let arm_check_decl = quote! {
        #[doc = "Definition-time arm return-type check and result projection."]
        pub trait #arm_check_id #life_generics : #input_ref + Dtt::#eval_id #arm_check_where {
            #[doc = "The checked arm result."]
            type Result: #ret_self;
        }
    };

    let dom_path = &spec.dom_path;
    let idx_params: Vec<(Ident, Ident, TokenStream)> = spec
        .dom_indices
        .iter()
        .map(|idx| {
            let collides = spec.captures.iter().any(|c| c.name == idx.name);
            let gen_name = if collides {
                format_ident!("__Idx_{}", idx.name)
            } else {
                idx.name.clone()
            };
            (idx.name.clone(), gen_name, idx.bound.clone().unwrap_or_default())
        })
        .collect();
    let idx_placeholders: Vec<TokenStream> = idx_params
        .iter()
        .map(|_| quote! { #match_as_type_id })
        .collect();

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
        for ih in &arm.ih_names {
            struct_unbounded.push((ih.clone(), TokenStream::new()));
        }
        let struct_decl = decls_with_lifetimes(lifetimes, &struct_unbounded);
        let struct_head = impl_head_spanned(&struct_decl, arm.span);

        let mut arm_arg_names: Vec<TokenStream> = life_args.clone();
        arm_arg_names.extend(struct_unbounded.iter().map(|(n, _)| quote! { #n }));
        let arm_app = app(quote! { #arm_struct }, &arm_arg_names);

        let mut impl_pairs: Vec<(Ident, TokenStream)> = Vec::new();
        for c in &arm.arm_captures {
            impl_pairs.push((c.name.clone(), c.bound.clone().unwrap_or_default()));
        }
        for (fname, fbound) in &arm.fields {
            impl_pairs.push((fname.clone(), fbound.clone()));
        }
        for ih in &arm.ih_names {
            impl_pairs.push((ih.clone(), quote! { TypeCheck<#match_as_type_id> }));
        }
        let impl_decl = decls_with_lifetimes(lifetimes, &impl_pairs);
        let arm_impl_head = impl_head_spanned(&impl_decl, arm.span);

        if arm.first_for_ctor {
            let struct_def = if arm_arg_names.is_empty() {
                quote_spanned! { arm.span => pub struct #arm_struct; }
            } else {
                let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
                phantoms.extend(struct_unbounded.iter().map(|(n, _)| quote! { #n }));
                let tuple = phantom_tuple(&phantoms);
                quote_spanned! { arm.span =>
                    pub struct #arm_struct<#struct_decl>(::core::marker::PhantomData<fn() -> #tuple>);
                }
            };
            let mut omitted_subs: Vec<(String, TokenStream)> = Vec::new();
            let mut arm_cap_names: Vec<TokenStream> = life_args.clone();
            for c in &spec.captures {
                if arm.arm_captures.iter().any(|ac| ac.name == c.name) {
                    let n = &c.name;
                    arm_cap_names.push(quote! { #n });
                } else {
                    omitted_subs.push((c.name.to_string(), quote! { #match_as_type_id }));
                    arm_cap_names.push(quote! { #match_as_type_id });
                }
            }
            let mut arm_dom_args: Vec<TokenStream> = spec
                .dom_params
                .iter()
                .map(|p| {
                    if omitted_subs.is_empty() {
                        p.clone()
                    } else {
                        subst_idents(p, &omitted_subs)
                    }
                })
                .collect();
            arm_dom_args.extend(idx_placeholders.iter().cloned());
            let arm_dom_as_type = app(quote! { #dom_path::AsType }, &arm_dom_args);
            let mut arm_motive_args = arm_cap_names.clone();
            arm_motive_args.extend(idx_placeholders.iter().cloned());
            let arm_motive_app = app(quote! { Motive }, &arm_motive_args);
            let arm_matcher_app = app(quote! { Matcher }, &arm_cap_names);

            arm_items.extend(quote_spanned! { arm.span =>
                #[doc = "The arm carrier record."]
                #struct_def

                #struct_head Dtt::#expr_id for #arm_app {
                    type #expr_kind_id = Dtt::ExprKind::MatchArm<
                        #arm_dom_as_type,
                        #arm_motive_app,
                        #arm_matcher_app,
                    >;
                }

                #struct_head InferType for #arm_app {
                    type Type = #match_as_type_id;
                }
            });

            let mut gat_params: Vec<TokenStream> = arm
                .matcher_fields
                .iter()
                .map(|(n, b)| quote! { #n: #b })
                .collect();
            for ih in &arm.ih_names {
                gat_params.push(quote! { #ih: TypeCheck<#match_as_type_id> });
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
        let mut input_obligs = spec.input_plain_preds.clone();
        input_obligs.extend(arm.restored_where.iter().cloned());
        let arm_input_where = where_ts(&dedup_obligs(input_obligs.clone()));

        if arm.first_for_ctor {
            arm_items.extend(quote_spanned! { arm.span =>
                #arm_impl_head #input_ref for #arm_app #arm_input_where {
                    #(#input_assigns)*
                }
            });
        }

        if let ArmBody::Compute {
            rhs_span,
            expr,
            obligs,
        } = &arm.body
        {
            let mut compute_obligs = input_obligs;
            compute_obligs.extend(obligs.iter().cloned());
            let compute_where = where_ts(&dedup_obligs(compute_obligs));
            let eval_out = quote_spanned! { *rhs_span => type #eval_out_id = #expr; };
            let check_res = quote_spanned! { *rhs_span => type Result = #expr; };

            arm_items.extend(quote_spanned! { arm.span =>
                #arm_impl_head Dtt::#eval_id for #arm_app #compute_where {
                    #eval_out
                }

                #arm_impl_head #arm_check_ref for #arm_app #compute_where {
                    #check_res
                }
            });
        }
    }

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

    let mut motive_struct_pairs = cap_unbounded.clone();
    for (_, gen_name, _) in &idx_params {
        motive_struct_pairs.push((gen_name.clone(), TokenStream::new()));
    }
    let motive_struct_decl = decls_with_lifetimes(lifetimes, &motive_struct_pairs);
    let motive_struct_head = impl_head(&motive_struct_decl);
    let mut motive_impl_pairs = cap_pairs;
    for (_, gen_name, bound) in &idx_params {
        motive_impl_pairs.push((gen_name.clone(), bound.clone()));
    }
    let motive_impl_decl = decls_with_lifetimes(lifetimes, &motive_impl_pairs);
    let motive_impl_head = impl_head(&motive_impl_decl);
    let mut motive_names: Vec<TokenStream> = cap_names.clone();
    motive_names.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
    let motive_app = app(quote! { Motive }, &motive_names);

    let mut motive_dom_args = spec.dom_params.clone();
    motive_dom_args.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
    let motive_dom_as_type = app(quote! { #dom_path::AsType }, &motive_dom_args);

    let mut matcher_dom_args = spec.dom_params.clone();
    matcher_dom_args.extend(idx_placeholders.iter().cloned());
    let matcher_dom_as_type = app(quote! { #dom_path::AsType }, &matcher_dom_args);
    let mut matcher_motive_args = cap_names.clone();
    matcher_motive_args.extend(idx_placeholders.iter().cloned());
    let matcher_motive_app = app(quote! { Motive }, &matcher_motive_args);

    let motive_struct_def = if motive_names.is_empty() {
        quote! { pub struct Motive; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(motive_struct_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct Motive<#motive_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let matcher_struct_def = if cap_names.is_empty() {
        quote! { pub struct Matcher; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(cap_unbounded.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct Matcher<#cap_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let dom_motive = app(quote! { #dom_path::Motive }, &spec.dom_params);
    let dom_matcher = app(quote! { #dom_path::Matcher }, &spec.dom_params);
    let dom_has_elim_base = app(quote! { #dom_path::HasElim }, &spec.dom_params);

    let has_elim_at_self_idx = if idx_params.is_empty() {
        dom_has_elim_base.clone()
    } else {
        let mut args = spec.dom_params.clone();
        for (orig_name, _, _) in &idx_params {
            args.push(quote! { #orig_name = Self::#orig_name });
        }
        app(quote! { #dom_path::HasElim }, &args)
    };

    let motive_idx_items: Vec<TokenStream> = idx_params
        .iter()
        .map(|(orig_name, gen_name, _)| quote! { type #orig_name = #gen_name; })
        .collect();

    let at_binder = {
        let mut s = String::from("__At");
        while motive_impl_pairs.iter().any(|(n, _)| n == &s) {
            s.push('_');
        }
        Ident::new(&s, span)
    };

    let matcher_motive_item = if idx_params.is_empty() {
        quote! { type Motive = #motive_app; }
    } else {
        let idx_decl_pairs: Vec<(Ident, TokenStream)> = idx_params
            .iter()
            .map(|(_, g, b)| (g.clone(), b.clone()))
            .collect();
        let idx_decl_ts = ts_decls(&idx_decl_pairs);
        quote! { type Motive<#idx_decl_ts> = #motive_app; }
    };

    let scrut_atb_check = spec
        .scrut_atb_check
        .as_ref()
        .map(emit_scrut_atb_check)
        .unwrap_or_default();

    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();

    quote_spanned! { span =>
        #[doc = "The match capture module: arms, motive, complete matcher, and definition-time arm check."]
        #[doc(hidden)]
        #lint
        pub mod #mod_name {
            #imports

            #meta

            #[doc = "The stripped capture telescope."]
            pub trait Input #life_generics {
                #(#input_types)*
            }

            #arm_check_decl

            #[doc = "Zero-generic constant motive type former for this match."]
            pub struct #match_as_type_id;

            impl Dtt::#expr_id for #match_as_type_id {
                type #expr_kind_id = Dtt::ExprKind::InternalType;
            }
            impl Dtt::#eval_id for #match_as_type_id {
                type #eval_out_id = Self;
            }
            impl Type for #match_as_type_id {}

            #arm_items

            #[doc = "The constant match motive."]
            #motive_struct_def

            #motive_struct_head Dtt::#expr_id for #motive_app {
                type #expr_kind_id = Dtt::ExprKind::Motive<#motive_dom_as_type>;
            }

            #motive_impl_head #dom_motive for #motive_app {
                #(#motive_idx_items)*
                type At<#at_binder: #has_elim_at_self_idx> = #match_as_type_id;
            }

            #[doc = "The exhaustive match-arms record."]
            #matcher_struct_def

            #cap_struct_head Dtt::#expr_id for #matcher_app {
                type #expr_kind_id = Dtt::ExprKind::Matcher<#matcher_dom_as_type, #matcher_motive_app>;
            }

            #cap_impl_head #dom_matcher for #matcher_app {
                #matcher_motive_item
                #matcher_arms
            }

            #scrut_atb_check

            #(#child_mods)*
        }
    }
}

/// Emit the definition-time check verifying that a variable scrutinee satisfies
/// explicit ATB index bindings in `match V as Dom::AsTrait<..., Idx = Expr>`.
fn emit_scrut_atb_check(chk: &ScrutAtbCheck) -> TokenStream {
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
        #[allow(dead_code)]
        fn _assert_scrut<#assert_decl>() {}

        #[allow(dead_code)]
        fn _scrut_atb_check<#check_decl>() #check_where {
            #call;
        }
    }
}
