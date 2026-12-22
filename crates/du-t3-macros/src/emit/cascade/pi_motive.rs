//! Emission for `RecStrategy::PiMotive`: emits `pub mod _pi_motive` (via
//! `emit::domain::emit_decl_zfn`) and `pub mod _match_0` (`OuterMotive`,
//! per-arm `Step_<Ctor>` + `Step_<Ctor>__CanCall` + `Lam_<Ctor>`, and
//! `OuterMatcher`), with zero recursive self-calls.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::cancall::bridge_param_arg;
use crate::analyze::{
    BoundMode, Oblig, bound_implies_has_eval, canonical_field_bound, dedup_obligs, translate_bound,
};
use crate::convention::names;
use crate::emit::cascade::emit_child_mod;
use crate::emit::cascade::traits::scope_imports;
use crate::emit::domain::emit_decl_zfn;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, impl_head_spanned, life_names, life_phantoms,
    module_allow, phantom_tuple, where_ts,
};
use crate::ir::{DomainIndexTable, PiMotiveSpec, RetKind, ScopeNesting};
use crate::lower::ret::{index_where_preds, ret_canon_bound_for_cancall};
use crate::tokens::app;

/// Emit `pub mod _pi_motive` + `pub mod _match_0` for a `PiMotiveSpec`.
pub(crate) fn emit_pi_motive_match(spec: &PiMotiveSpec, table: &DomainIndexTable) -> TokenStream {
    let pi_mod_tokens = emit_decl_zfn(&spec.pi_decl, table);

    let mod_name = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, mod_name);

    let lifetimes = &spec.lifetimes;
    let life_args = life_names(lifetimes);
    let dom_path = &spec.dom_path;
    let dom_params = &spec.dom_params;

    let fixed_unb: Vec<(Ident, TokenStream)> = spec
        .fixed_raw
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let fixed_typed: Vec<(Ident, TokenStream)> = spec
        .fixed_raw
        .iter()
        .map(|(n, b)| (n.clone(), translate_bound(b, BoundMode::Verbatim, Some(table))))
        .collect();
    let fixed_canon: Vec<(Ident, TokenStream)> = spec
        .fixed_raw
        .iter()
        .map(|(n, b)| (n.clone(), canonical_field_bound(n, b, Some(table))))
        .collect();
    let mut fixed_names: Vec<TokenStream> = life_args.clone();
    fixed_names.extend(spec.fixed_raw.iter().map(|(n, _)| quote! { #n }));

    let mut motive_unb = fixed_unb.clone();
    let mut motive_typed = fixed_typed.clone();
    let mut motive_names = fixed_names.clone();
    for (iname, ibound) in &spec.scrut_indices {
        motive_unb.push((iname.clone(), TokenStream::new()));
        motive_typed.push((
            iname.clone(),
            translate_bound(ibound, BoundMode::Verbatim, Some(table)),
        ));
        motive_names.push(quote! { #iname });
    }
    let motive_unb_decl = decls_with_lifetimes(lifetimes, &motive_unb);
    let motive_unb_head = impl_head(&motive_unb_decl);
    let motive_typed_decl = decls_with_lifetimes(lifetimes, &motive_typed);
    let motive_typed_head = impl_head(&motive_typed_decl);
    let motive_app = app(quote! { OuterMotive }, &motive_names);
    let motive_def = if motive_unb_decl.is_empty() {
        quote! { #[doc(hidden)] pub struct OuterMotive; }
    } else {
        let mut ph = life_phantoms(lifetimes);
        ph.extend(motive_unb.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { #[doc(hidden)] pub struct OuterMotive<#motive_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let mut dom_motive_args = dom_params.clone();
    let mut dom_elim_at_args = dom_params.clone();
    for (iname, ibound) in &spec.scrut_indices {
        dom_motive_args.push(quote! { #iname });
        if bound_implies_has_eval(ibound) {
            dom_elim_at_args.push(quote! { #iname: IsDefEq<#iname> });
        } else {
            dom_elim_at_args.push(quote! { #iname = #iname });
        }
    }
    let dom_motive_trait = app(quote! { #dom_path::Motive }, &dom_motive_args);
    let dom_elim_at = app(quote! { #dom_path::Elim }, &dom_elim_at_args);
    let pi_as_type_motive = app(quote! { __fn::_pi_motive::AsType }, &motive_names);

    let mut kind_dom_args: Vec<TokenStream> = Vec::new();
    for _ in dom_params {
        kind_dom_args.push(quote! { Unit::AsType });
    }
    for _ in &spec.scrut_indices {
        kind_dom_args.push(quote! { Unit::AsType });
    }
    let kind_dom_as_type = app(quote! { #dom_path::AsType }, &kind_dom_args);

    let mut matcher_motive_args = fixed_names.clone();
    for (iname, _) in &spec.scrut_indices {
        matcher_motive_args.push(quote! { #iname });
    }
    let matcher_motive_app = app(quote! { OuterMotive }, &matcher_motive_args);
    let mut kind_motive_args = fixed_names.clone();
    for _ in &spec.scrut_indices {
        kind_motive_args.push(quote! { Unit::AsType });
    }
    let kind_motive_app = app(quote! { OuterMotive }, &kind_motive_args);
    let kind_matcher_app = app(quote! { OuterMatcher }, &fixed_names);
    let kind_pi_as_type = app(quote! { __fn::_pi_motive::AsType }, &kind_motive_args);
    let fn_id = Ident::new(names::FN_ALIAS, span);
    let as_term_id = Ident::new(names::AS_TERM, span);

    let mut arm_items = TokenStream::new();
    let mut matcher_arms = TokenStream::new();
    let mut all_child_mods = Vec::new();

    let pi_iface_ref = app(quote! { __fn::_pi_motive::Interface }, &fixed_names);
    let pi_canon_ref = app(quote! { __fn::_pi_motive::Canonical }, &fixed_names);
    let pi_value_ref = app(quote! { __fn::_pi_motive::Value }, &fixed_names);
    let pi_intro_ref = app(quote! { __fn::_pi_motive::Intro }, &fixed_names);

    for arm in &spec.arms {
        let ctor = &arm.ctor_name;
        let step_id = format_ident!("Step_{}", ctor);
        let step_cc_id = format_ident!("Step_{}{}", ctor, names::CAN_CALL_SUFFIX);
        let lam_id = format_ident!("Lam_{}", ctor);
        let out_id = Ident::new(names::OUT_ASSOC, arm.rhs_span);

        let fields_canon: Vec<(Ident, TokenStream)> = arm
            .fields_raw
            .iter()
            .map(|(n, b)| (n.clone(), canonical_field_bound(n, b, Some(table))))
            .collect();

        let mut step_unb = fixed_unb.clone();
        let mut step_names = fixed_names.clone();
        let mut lam_unb = fixed_unb.clone();
        let mut lam_names = fixed_names.clone();
        let mut lam_typed = fixed_canon.clone();

        for (fnm, fcb) in &fields_canon {
            step_unb.push((fnm.clone(), TokenStream::new()));
            step_names.push(quote! { #fnm });
            lam_unb.push((fnm.clone(), TokenStream::new()));
            lam_names.push(quote! { #fnm });
            lam_typed.push((fnm.clone(), fcb.clone()));
        }

        let mut ih_infer_bounds: Vec<(Ident, TokenStream)> = Vec::new();
        let mut ih_canon_bounds: Vec<(Ident, TokenStream)> = Vec::new();
        let mut ih_val_bounds: Vec<(Ident, TokenStream)> = Vec::new();
        for (ih, _fnm, f_idxs) in &arm.ih_fields {
            let mut at_args = fixed_names.clone();
            at_args.extend(f_idxs.iter().cloned());
            let at_ty = app(quote! { __fn::_pi_motive::AsType }, &at_args);
            let inf_b = quote! { InferType<Type: IsDefEq<#at_ty>> };
            ih_infer_bounds.push((ih.clone(), inf_b.clone()));

            if spec.scrut_indices.is_empty() {
                ih_canon_bounds.push((ih.clone(), pi_canon_ref.clone()));
                ih_val_bounds.push((ih.clone(), pi_value_ref.clone()));
            } else {
                let mut c_args = fixed_names.clone();
                for ((iname, ib), fexpr) in spec.scrut_indices.iter().zip(f_idxs) {
                    if bound_implies_has_eval(ib) {
                        c_args.push(quote! { #iname: IsDefEq<#fexpr> });
                    } else {
                        c_args.push(quote! { #iname = #fexpr });
                    }
                }
                let c_bound = app(quote! { __fn::_pi_motive::Canonical }, &c_args);
                let mut v_args = fixed_names.clone();
                v_args.push(quote! { __NF: #c_bound });
                let v_bound = app(quote! { __fn::_pi_motive::Value }, &v_args);
                ih_canon_bounds.push((ih.clone(), c_bound));
                ih_val_bounds.push((ih.clone(), v_bound));
            }

            step_unb.push((ih.clone(), TokenStream::new()));
            step_names.push(quote! { #ih });
            lam_unb.push((ih.clone(), TokenStream::new()));
            lam_names.push(quote! { #ih });
            lam_typed.push((ih.clone(), inf_b));
        }

        let changing_canon: Vec<(Ident, TokenStream)> = arm
            .changing_raw
            .iter()
            .map(|(n, b)| (n.clone(), canonical_field_bound(n, b, Some(table))))
            .collect();
        let changing_weak: Vec<(Ident, TokenStream)> = arm
            .changing_raw
            .iter()
            .map(|(n, b)| (n.clone(), translate_bound(b, BoundMode::Weak, Some(table))))
            .collect();
        for (cnm, _) in &arm.changing_raw {
            step_unb.push((cnm.clone(), TokenStream::new()));
            step_names.push(quote! { #cnm });
        }

        let step_unb_decl = decls_with_lifetimes(lifetimes, &step_unb);
        let step_unb_head = impl_head_spanned(&step_unb_decl, arm.span);
        let step_app = app(quote! { #step_id }, &step_names);
        let step_def = if step_unb_decl.is_empty() {
            quote! { #[doc(hidden)] pub struct #step_id; }
        } else {
            let mut ph = life_phantoms(lifetimes);
            ph.extend(step_unb.iter().map(|(n, _)| quote! { #n }));
            let tuple = phantom_tuple(&ph);
            quote! { #[doc(hidden)] pub struct #step_id<#step_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
        };

        let mut step_weak_pairs = fixed_canon.clone();
        step_weak_pairs.extend(fields_canon.clone());
        step_weak_pairs.extend(ih_infer_bounds.clone());
        step_weak_pairs.extend(changing_weak.clone());
        let step_weak_head = impl_head_spanned(&decls_with_lifetimes(lifetimes, &step_weak_pairs), arm.span);

        let mut infer_obs = Vec::new();
        let mut step_amb_raw = spec.fixed_raw.clone();
        step_amb_raw.extend(arm.fields_raw.clone());
        step_amb_raw.extend(arm.changing_raw.clone());
        if let RetKind::Value(info) = &arm.arm_ret_spec.kind {
            infer_obs.extend(index_where_preds(
                info,
                &step_amb_raw,
                false,
                spec.current_dom.as_ref(),
                table,
            ));
        }
        let step_infer_where = where_ts(&dedup_obligs(infer_obs));

        let step_infer_and_intro = match &arm.arm_ret_spec.kind {
            RetKind::Value(info) => {
                let dp = &info.dom_path;
                let as_ty = app(quote! { #dp::AsType }, &info.as_type_args);
                let intro_impl = if info.is_indexed {
                    let ip = app(quote! { #dp::Intro }, &info.positional);
                    let assigns: Vec<TokenStream> = info
                        .indices
                        .iter()
                        .map(|idx| {
                            let iname = &idx.name;
                            let iv = &idx.value;
                            quote! { type #iname = #iv; }
                        })
                        .collect();
                    quote! {
                        #step_weak_head #ip for #step_app #step_infer_where {
                            #(#assigns)*
                        }
                    }
                } else {
                    TokenStream::new()
                };
                quote! {
                    #step_weak_head InferType for #step_app #step_infer_where {
                        type Type = #as_ty;
                    }
                    #intro_impl
                }
            }
            RetKind::OfType(t) => quote! {
                #step_weak_head InferType for #step_app #step_infer_where {
                    type Type = #t;
                }
            },
            RetKind::Type | RetKind::Other => TokenStream::new(),
        };

        let mut cc_pairs = fixed_canon.clone();
        cc_pairs.extend(fields_canon.clone());
        cc_pairs.extend(ih_canon_bounds.clone());
        cc_pairs.extend(changing_canon.clone());
        let cc_decl = decls_with_lifetimes(lifetimes, &cc_pairs);
        let cc_generics = angle(&cc_decl);
        let cc_head = impl_head_spanned(&cc_decl, arm.rhs_span);
        let cc_ref = app(quote! { #step_cc_id }, &step_names);
        let out_self_proj = quote! { <Self as #cc_ref>::#out_id };

        let mut cc_supers: Vec<TokenStream> = arm.body_cancalls.clone();
        let out_bound = ret_canon_bound_for_cancall(
            &arm.arm_ret_spec,
            &out_self_proj,
            &step_amb_raw,
            spec.current_dom.as_ref(),
            table,
            &mut cc_supers,
        );
        let super_chain = if cc_supers.is_empty() {
            quote! { Dtt::CanCompute }
        } else {
            quote! { Dtt::CanCompute #(+ #cc_supers)* }
        };

        let mut canon_body = arm.body_canon_expr.clone();
        if matches!(arm.arm_ret_spec.kind, RetKind::Value(_) | RetKind::OfType(_))
            && crate::tokens::single_ident(&canon_body).is_none()
            && !canon_body.to_string().contains(names::LOCAL_EVAL_SUFFIX)
            && !canon_body.to_string().starts_with("Eval <")
        {
            canon_body = quote! { Eval<#canon_body> };
        }

        let mut impl_obligs: Vec<Oblig> = Vec::new();
        if !cc_supers.is_empty() {
            impl_obligs.push(Oblig {
                pred: quote! { Self: #(#cc_supers)+* },
            });
        }
        impl_obligs.extend(arm.body_obligs.iter().cloned());
        let cc_impl_where = where_ts(&dedup_obligs(impl_obligs));
        let cc_trait_where = where_ts(&dedup_obligs(arm.body_obligs.clone()));

        let mut has_eval_pairs = fixed_canon.clone();
        has_eval_pairs.extend(fields_canon.clone());
        has_eval_pairs.extend(ih_val_bounds.clone());
        has_eval_pairs.extend(changing_canon.clone());
        let has_eval_head =
            impl_head_spanned(&decls_with_lifetimes(lifetimes, &has_eval_pairs), arm.rhs_span);

        let mut cc_bridged_args = fixed_names.clone();
        for (fnm, _) in &fields_canon {
            cc_bridged_args.push(quote! { #fnm });
        }
        for (ih, _, _) in &arm.ih_fields {
            cc_bridged_args.push(quote! { Eval<#ih> });
        }
        for (cnm, _) in &changing_canon {
            cc_bridged_args.push(quote! { #cnm });
        }
        let cc_bridged = app(quote! { #step_cc_id }, &cc_bridged_args);

        let lam_unb_decl = decls_with_lifetimes(lifetimes, &lam_unb);
        let lam_unb_head = impl_head_spanned(&lam_unb_decl, arm.span);
        let lam_typed_decl = decls_with_lifetimes(lifetimes, &lam_typed);
        let lam_typed_head = impl_head_spanned(&lam_typed_decl, arm.span);
        let lam_app = app(quote! { #lam_id }, &lam_names);
        let lam_def = if lam_unb_decl.is_empty() {
            quote! { #[doc(hidden)] pub struct #lam_id; }
        } else {
            let mut ph = life_phantoms(lifetimes);
            ph.extend(lam_unb.iter().map(|(n, _)| quote! { #n }));
            let tuple = phantom_tuple(&ph);
            quote! { #[doc(hidden)] pub struct #lam_id<#lam_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
        };

        let idx_assigns: Vec<TokenStream> = arm
            .ctor_ret_indices
            .iter()
            .map(|(iname, val)| quote! { type #iname = #val; })
            .collect();

        let apply_gat_params: Vec<TokenStream> = if spec.scrut_indices.is_empty() {
            let mut prev_args = fixed_names.clone();
            let mut out = Vec::with_capacity(spec.changing_raw.len());
            for (k, (cnm, _)) in spec.changing_raw.iter().enumerate() {
                let arg_trait = format_ident!("{}{}", names::PI_ARG_PREFIX, k);
                let arg_ref = app(quote! { __fn::_pi_motive::intro::#arg_trait }, &prev_args);
                out.push(quote! { #cnm: #arg_ref });
                prev_args.push(quote! { #cnm });
            }
            out
        } else {
            spec.pi_decl
                .iargs
                .iter()
                .map(|p| {
                    let cn = &p.name;
                    let mut bs = p.bound.clone();
                    for (inm, _) in &spec.scrut_indices {
                        bs = crate::analyze::subst_param_with_indices(
                            &bs,
                            &inm.to_string(),
                            &quote! { Self::#inm },
                            None,
                            &[],
                        );
                    }
                    let cb = canonical_field_bound(cn, &bs, Some(table));
                    if cb.is_empty() {
                        quote! { #cn }
                    } else {
                        quote! { #cn: #cb }
                    }
                })
                .collect()
        };

        let apply_where = if spec.scrut_indices.is_empty() {
            let mut aw_args = fixed_names.clone();
            for (cnm, _) in &spec.changing_raw {
                aw_args.push(quote! { #cnm });
            }
            let aw_id = format_ident!("{}", names::PI_APPLY_WHERE);
            let aw_ref = app(quote! { __fn::_pi_motive::intro::#aw_id }, &aw_args);
            quote! { where Dtt::Evaluator: #aw_ref }
        } else {
            TokenStream::new()
        };

        let out_decl = if out_bound.is_empty() {
            quote! { type #out_id; }
        } else {
            quote! { type #out_id: #out_bound; }
        };

        arm_items.extend(quote_spanned! { arm.span =>
            #[doc = "Pi-motive arm step carrier expression."]
            #step_def

            #step_unb_head Dtt::Expr for #step_app {
                type __DttExprKind = Dtt::ExprKind::PiMotiveStep<
                    #kind_dom_as_type,
                    #kind_motive_app,
                    #kind_matcher_app,
                >;
            }

            #step_infer_and_intro

            #[doc = "Pi-motive arm step computation trait."]
            pub trait #step_cc_id #cc_generics : #super_chain #cc_trait_where {
                #[doc = "Evaluated canonical output of this arm step."]
                #out_decl
            }

            #cc_head #cc_ref for Dtt::Evaluator #cc_impl_where {
                type #out_id = #canon_body;
            }

            #has_eval_head HasEval for #step_app
            where
                Dtt::Evaluator: #cc_bridged,
            {
                type __NF = <Dtt::Evaluator as #cc_bridged>::#out_id;
            }

            #[doc = "Pi-motive arm lambda witness."]
            #lam_def

            #lam_unb_head Dtt::Expr for #lam_app {
                type __DttExprKind = Dtt::ExprKind::PiMotiveLam<
                    #kind_pi_as_type,
                    #fn_id::#as_term_id,
                >;
            }

            #lam_typed_head #pi_iface_ref for #lam_app {
                #(#idx_assigns)*
                type Apply<#(#apply_gat_params),*> = #step_app #apply_where;
            }
        });

        let mut gat_params: Vec<TokenStream> = fields_canon
            .iter()
            .map(|(n, b)| {
                if b.is_empty() {
                    quote! { #n }
                } else {
                    quote! { #n: #b }
                }
            })
            .collect();
        for (ih, ib) in &ih_infer_bounds {
            gat_params.push(quote! { #ih: #ib });
        }
        let gat_decl = if gat_params.is_empty() {
            TokenStream::new()
        } else {
            quote! { <#(#gat_params),*> }
        };
        let mut pi_lam_args = fixed_names.clone();
        pi_lam_args.push(lam_app);
        let pi_lam_app = app(quote! { __fn::_pi_motive::Lambda }, &pi_lam_args);
        matcher_arms.extend(quote_spanned! { arm.span =>
            type #ctor #gat_decl = #pi_lam_app;
        });

        for cm in &arm.child_mods {
            all_child_mods.push(emit_child_mod(cm, table));
        }
    }

    let matcher_unb_decl = decls_with_lifetimes(lifetimes, &fixed_unb);
    let matcher_unb_head = impl_head(&matcher_unb_decl);
    let matcher_typed_decl = decls_with_lifetimes(lifetimes, &fixed_canon);
    let matcher_typed_head = impl_head(&matcher_typed_decl);
    let matcher_app = app(quote! { OuterMatcher }, &fixed_names);
    let matcher_def = if matcher_unb_decl.is_empty() {
        quote! { #[doc(hidden)] pub struct OuterMatcher; }
    } else {
        let mut ph = life_phantoms(lifetimes);
        ph.extend(fixed_unb.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { #[doc(hidden)] pub struct OuterMatcher<#matcher_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let dom_matcher_trait = app(quote! { #dom_path::Matcher }, dom_params);
    let motive_assoc_item = if spec.scrut_indices.is_empty() {
        quote! { type Motive = #matcher_motive_app; }
    } else {
        let idx_decls: Vec<TokenStream> = spec
            .scrut_indices
            .iter()
            .map(|(n, b)| {
                let vb = translate_bound(b, BoundMode::Verbatim, Some(table));
                if vb.is_empty() {
                    quote! { #n }
                } else {
                    quote! { #n: #vb }
                }
            })
            .collect();
        quote! { type Motive<#(#idx_decls),*> = #matcher_motive_app; }
    };

    let _ = (pi_intro_ref, bridge_param_arg);

    quote_spanned! { span =>
        #pi_mod_tokens

        #[doc = "Pi-valued motive outer match module (zero recursive self-calls)."]
        #[doc(hidden)]
        #lint
        pub mod #mod_name {
            #imports

            #[doc = "Outer motive mapping each scrutinee point to `_pi_motive::AsType`."]
            #motive_def

            #motive_unb_head Dtt::Expr for #motive_app {
                type __DttExprKind = Dtt::ExprKind::Motive<#kind_dom_as_type>;
            }

            #motive_typed_head #dom_motive_trait for #motive_app {
                type At<__At: #dom_elim_at> = #pi_as_type_motive;
            }

            #arm_items

            #[doc = "Outer matcher returning `_pi_motive::Lambda` on every constructor."]
            #matcher_def

            #matcher_unb_head Dtt::Expr for #matcher_app {
                type __DttExprKind = Dtt::ExprKind::Matcher<#kind_dom_as_type, #kind_motive_app>;
            }

            #matcher_typed_head #dom_matcher_trait for #matcher_app {
                #motive_assoc_item
                #matcher_arms
            }

            #(#all_child_mods)*
        }
    }
}
