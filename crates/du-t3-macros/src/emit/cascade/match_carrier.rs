//! Helpers for emitting `Arm*__CanCall` and nested `_match_k::Match` +
//! `Match__CanCall` + `Match__LocalEval` carriers.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::cancall::bridge_param_arg;
use crate::analyze::{
    BoundMode, Oblig, canonical_field_bound, dedup_obligs, translate_bound,
};
use crate::convention::names;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, impl_head_spanned, life_names, life_phantoms,
    phantom_tuple, where_ts,
};
use crate::ir::{ArmSpec, DomainIndexTable, MatchCaptureSpec, RetKind};
use crate::lower::ret::{index_where_preds, ret_canon_bound_for_cancall};
use crate::tokens::app;

/// Emit `Arm<Ctor>__CanCall`, `impl Arm<Ctor>__CanCall for Dtt::Evaluator`,
/// `impl HasEval for Arm<Ctor>`, and `impl ArmCheck for Arm<Ctor>` for a
/// `MatchKind::Small` arm.
#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_small_arm_cancall(
    spec: &MatchCaptureSpec,
    arm: &ArmSpec,
    arm_app: &TokenStream,
    arm_impl_head: &TokenStream,
    arm_check_ref: &TokenStream,
    input_obligs: &[Oblig],
    rhs_span: proc_macro2::Span,
    expr: &TokenStream,
    canon_expr: &TokenStream,
    cancalls: &[TokenStream],
    obligs: &[Oblig],
    ret_idx_assigns: &[(Ident, TokenStream)],
    arm_ret_spec: &crate::ir::RetSpec,
    table: &DomainIndexTable,
) -> TokenStream {
    let lifetimes = &spec.input_telescope.lifetimes;
    let life_args = life_names(lifetimes);
    let cc_id = format_ident!("{}{}", arm.arm_struct_name, names::CAN_CALL_SUFFIX);
    let out_id = Ident::new(names::ARM_OUT_ASSOC, rhs_span);
    let has_eval_id = Ident::new(names::HAS_EVAL, rhs_span);
    let eval_out_id = Ident::new(names::NF_ASSOC, rhs_span);

    let mut cc_pairs: Vec<(Ident, TokenStream)> = Vec::new();
    let mut cc_args: Vec<TokenStream> = life_args.clone();
    let mut cc_bridged_args: Vec<TokenStream> = life_args.clone();
    for (n, raw_b) in &arm.arm_captures_raw {
        cc_pairs.push((n.clone(), canonical_field_bound(n, raw_b, Some(table))));
        cc_args.push(quote! { #n });
        cc_bridged_args.push(quote! { #n });
    }
    for (n, raw_b) in &arm.fields_raw {
        cc_pairs.push((n.clone(), canonical_field_bound(n, raw_b, Some(table))));
        cc_args.push(quote! { #n });
        cc_bridged_args.push(quote! { #n });
    }
    for (ih, cb, vb) in &arm.ih_cancall_params {
        cc_pairs.push((ih.clone(), cb.clone()));
        cc_args.push(quote! { #ih });
        if cb.to_string() != vb.to_string() {
            cc_bridged_args.push(quote! { Eval<#ih> });
        } else {
            cc_bridged_args.push(quote! { #ih });
        }
    }
    let cc_decl = decls_with_lifetimes(lifetimes, &cc_pairs);
    let cc_generics = angle(&cc_decl);
    let cc_head = impl_head_spanned(&cc_decl, rhs_span);
    let cc_ref = app(quote! { #cc_id }, &cc_args);
    let cc_bridged = app(quote! { #cc_id }, &cc_bridged_args);

    let out_self_proj = quote! { <Self as #cc_ref>::#out_id };
    let out_bound = match &arm_ret_spec.kind {
        RetKind::Value(info) => {
            let mut segs = info.dom_segs.clone();
            segs.push(Ident::new(names::VALUE, rhs_span));
            app(crate::tokens::path_ts(&segs), &info.positional)
        }
        RetKind::OfType(t) => quote! { OfType<#t> + HasEval<__NF = #out_self_proj> },
        RetKind::Type => TokenStream::new(),
        RetKind::Other => quote! { HasEval },
    };

    let super_chain = if cancalls.is_empty() {
        quote! { Dtt::CanCompute }
    } else {
        quote! { Dtt::CanCompute #(+ #cancalls)* }
    };

    let (canon_expr_effective, is_stripped_cap_eval): (TokenStream, bool) =
        if let Some(id) = crate::tokens::single_ident(canon_expr) {
            let stripped_cap = arm
                .arm_captures_raw
                .iter()
                .find(|(n, _)| *n == id)
                .is_some_and(|(_, b)| b.is_empty());
            if stripped_cap && matches!(arm_ret_spec.kind, RetKind::OfType(_)) {
                (quote! { Eval<#id> }, true)
            } else {
                (canon_expr.clone(), false)
            }
        } else if matches!(arm_ret_spec.kind, RetKind::OfType(_))
            && !canon_expr.to_string().contains(names::LOCAL_EVAL_SUFFIX)
            && !canon_expr.to_string().starts_with("Eval <")
        {
            (quote! { Eval<#canon_expr> }, false)
        } else {
            (canon_expr.clone(), false)
        };

    let mut trait_extra: Vec<Oblig> = input_obligs.to_vec();
    trait_extra.extend(obligs.iter().cloned());
    let has_iface_field = arm
        .fields_raw
        .iter()
        .any(|(_, b)| crate::analyze::has_interface(b));
    if has_iface_field {
        match &arm_ret_spec.kind {
            RetKind::OfType(t) => {
                let ctoks: Vec<proc_macro2::TokenTree> =
                    canon_expr_effective.clone().into_iter().collect();
                let inner: TokenStream = if ctoks.len() >= 3
                    && matches!(&ctoks[0], proc_macro2::TokenTree::Ident(id) if id == "Eval")
                    && matches!(&ctoks[1], proc_macro2::TokenTree::Punct(p) if p.as_char() == '<')
                    && crate::tokens::angle_end(&ctoks, 1) == Some(ctoks.len())
                {
                    ctoks[2..ctoks.len() - 1].iter().cloned().collect()
                } else {
                    canon_expr_effective.clone()
                };
                trait_extra.push(Oblig {
                    pred: quote! { #inner: HasEval },
                });
                trait_extra.push(Oblig {
                    pred: quote! { Eval<#inner>: OfType<#t> + HasEval<__NF = Eval<#inner>> },
                });
            }
            _ => {
                trait_extra.push(Oblig {
                    pred: quote! { #canon_expr_effective: #out_bound },
                });
            }
        }
    } else if !is_stripped_cap_eval {
        let ctoks: Vec<proc_macro2::TokenTree> =
            canon_expr_effective.clone().into_iter().collect();
        if ctoks.len() >= 3
            && matches!(&ctoks[0], proc_macro2::TokenTree::Ident(id) if id == "Eval")
            && matches!(&ctoks[1], proc_macro2::TokenTree::Punct(p) if p.as_char() == '<')
            && crate::tokens::angle_end(&ctoks, 1) == Some(ctoks.len())
        {
            let inner: TokenStream = ctoks[2..ctoks.len() - 1].iter().cloned().collect();
            if !matches!(arm_ret_spec.kind, RetKind::OfType(_)) {
                trait_extra.push(Oblig {
                    pred: quote! { #inner: HasEval<__NF: #out_bound> },
                });
            }
        }
    }
    let trait_where = where_ts(&dedup_obligs(trait_extra.clone()));

    let mut impl_obligs: Vec<Oblig> = Vec::new();
    if !cancalls.is_empty() {
        impl_obligs.push(Oblig {
            pred: quote! { Self: #(#cancalls)+* },
        });
    }
    impl_obligs.extend(trait_extra.iter().cloned());
    let impl_where = where_ts(&dedup_obligs(impl_obligs));

    let mut eval_obligs: Vec<Oblig> = input_obligs.to_vec();
    for ob in &trait_extra {
        if !crate::analyze::token_occurs("Self", &ob.pred) {
            eval_obligs.push(ob.clone());
        }
    }
    eval_obligs.push(Oblig {
        pred: quote! { Dtt::Evaluator: #cc_bridged },
    });
    let eval_where = where_ts(&dedup_obligs(eval_obligs));

    let eval_arm_head = if arm.ih_cancall_params.is_empty() {
        arm_impl_head.clone()
    } else {
        let mut epairs: Vec<(Ident, TokenStream)> = Vec::new();
        for (n, raw_b) in &arm.arm_captures_raw {
            epairs.push((n.clone(), canonical_field_bound(n, raw_b, Some(table))));
        }
        for (n, raw_b) in &arm.fields_raw {
            epairs.push((n.clone(), canonical_field_bound(n, raw_b, Some(table))));
        }
        for (ih, ib) in &arm.ih_params {
            if let Some((_, _, vb)) = arm.ih_cancall_params.iter().find(|(n, _, _)| n == ih) {
                epairs.push((ih.clone(), vb.clone()));
            } else {
                epairs.push((ih.clone(), ib.clone()));
            }
        }
        impl_head_spanned(&decls_with_lifetimes(lifetimes, &epairs), rhs_span)
    };

    let ret_idx_items_out: Vec<TokenStream> = ret_idx_assigns
        .iter()
        .map(|(assoc, val)| quote! { type #assoc = #val; })
        .collect();
    let check_res = quote_spanned! { rhs_span => type Result = #expr; };
    let arm_diag_msg = format!("cannot evaluate match arm `{}`", arm.ctor_name);
    let arm_diag_label = format!("`{{Self}}` does not satisfy `{cc_id}`");
    let arm_diag_note = "check the arm's pattern bounds and the arm body expression";

    let arm_out_decl = if out_bound.is_empty() {
        quote! { type #out_id; }
    } else {
        quote! { type #out_id: #out_bound; }
    };
    let cc_trait_and_impl = if arm.first_for_ctor {
        quote_spanned! { rhs_span =>
            #[doc = "Computation trait for this match arm."]
            #[diagnostic::on_unimplemented(
                message = #arm_diag_msg,
                label = #arm_diag_label,
                note = #arm_diag_note
            )]
            pub trait #cc_id #cc_generics : #super_chain #trait_where {
                #[doc = "Evaluated canonical output of this arm."]
                #arm_out_decl
            }

            #cc_head #cc_ref for Dtt::Evaluator #impl_where {
                type #out_id = #canon_expr_effective;
            }
        }
    } else {
        TokenStream::new()
    };

    quote_spanned! { arm.span =>
        #cc_trait_and_impl

        #eval_arm_head #has_eval_id for #arm_app #eval_where {
            type #eval_out_id = <Dtt::Evaluator as #cc_bridged>::#out_id;
        }

        #eval_arm_head #arm_check_ref for #arm_app #eval_where {
            #(#ret_idx_items_out)*
            #check_res
        }
    }
}

/// Emit the nested `Match` + `Match__CanCall` + `Match__LocalEval` carrier
/// inside a non-top-level `MatchKind::Small` `_match_k` module.
pub(crate) fn emit_nested_match_carrier(
    spec: &MatchCaptureSpec,
    table: &DomainIndexTable,
) -> TokenStream {
    if !spec.emit_match_carrier {
        return TokenStream::new();
    }
    let span = spec.span;
    let lifetimes = &spec.input_telescope.lifetimes;
    let raw_pairs = &spec.raw_input_pairs;

    let unb_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let unb_decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let unb_head = impl_head(&unb_decl);

    let match_context: TokenStream = raw_pairs.iter().map(|(_, bb)| bb.clone()).collect();
    let mut earlier_weak: Vec<Ident> = Vec::new();
    let weak_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| {
            let bridged = crate::analyze::bridge_dep_positional(b, &earlier_weak);
            let mode = if crate::analyze::has_value_conjunct(b)
                && crate::emit::cascade::occurs_bare(n, &match_context)
            {
                earlier_weak.push(n.clone());
                BoundMode::RawValue
            } else {
                BoundMode::Weak
            };
            (n.clone(), translate_bound(&bridged, mode, Some(table)))
        })
        .collect();
    let weak_decl = decls_with_lifetimes(lifetimes, &weak_pairs);
    let weak_head = impl_head(&weak_decl);

    let mut earlier_val: Vec<Ident> = Vec::new();
    let val_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| {
            let bridged = crate::analyze::bridge_dep_positional(b, &earlier_val);
            if crate::analyze::has_value_conjunct(b) {
                earlier_val.push(n.clone());
            }
            (n.clone(), translate_bound(&bridged, BoundMode::RawValue, Some(table)))
        })
        .collect();
    let val_decl = decls_with_lifetimes(lifetimes, &val_pairs);
    let val_head = impl_head(&val_decl);

    let canon_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| (n.clone(), canonical_field_bound(n, b, Some(table))))
        .collect();
    let canon_decl = decls_with_lifetimes(lifetimes, &canon_pairs);
    let canon_generics = angle(&canon_decl);
    let canon_head = impl_head(&canon_decl);

    let mut all_names: Vec<TokenStream> = life_names(lifetimes);
    all_names.extend(raw_pairs.iter().map(|(n, _)| quote! { #n }));

    let mut bridged_names: Vec<TokenStream> = life_names(lifetimes);
    bridged_names.extend(raw_pairs.iter().map(|(n, b)| bridge_param_arg(n, b)));

    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(spec.captures.iter().map(|c| {
        let n = &c.name;
        quote! { #n }
    }));

    let match_app = app(quote! { Match }, &all_names);
    let match_struct_def = if unb_decl.is_empty() {
        quote! { #[doc(hidden)] pub struct Match; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(raw_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { #[doc(hidden)] pub struct Match<#unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let cc_ref = app(quote! { Match__CanCall }, &all_names);
    let cc_bridged = app(quote! { Match__CanCall }, &bridged_names);
    let out_id = Ident::new(names::MATCH_OUT_ASSOC, span);
    let out_self_proj = quote! { <Self as #cc_ref>::#out_id };

    let mut supertraits: Vec<TokenStream> = Vec::new();
    let ret_canon_bound = ret_canon_bound_for_cancall(
        &spec.ret_spec,
        &out_self_proj,
        raw_pairs,
        spec.current_dom.as_ref(),
        table,
        &mut supertraits,
    );

    let super_chain = if supertraits.is_empty() {
        quote! { Dtt::CanCompute }
    } else {
        quote! { Dtt::CanCompute #(+ #supertraits)* }
    };

    let scrut_param = &spec.scrut_param;
    let dom_elim = &spec.dom_elim;
    let matcher_app = app(quote! { Matcher }, &cap_names);
    let elim_expr = quote! { <#scrut_param as #dom_elim>::Rec<#matcher_app> };

    let mut impl_obligs: Vec<Oblig> = Vec::new();
    if !supertraits.is_empty() {
        impl_obligs.push(Oblig {
            pred: quote! { Self: #(#supertraits)+* },
        });
    }
    impl_obligs.extend(spec.capture_index_preds.iter().cloned());
    if let RetKind::OfType(t) = &spec.ret_spec.kind {
        impl_obligs.push(Oblig {
            pred: quote! { #elim_expr: HasEval },
        });
        impl_obligs.push(Oblig {
            pred: quote! { Eval<#elim_expr>: OfType<#t> + HasEval<__NF = Eval<#elim_expr>> },
        });
    } else if ret_canon_bound.is_empty() {
        impl_obligs.push(Oblig {
            pred: quote! { #elim_expr: HasEval },
        });
    } else {
        impl_obligs.push(Oblig {
            pred: quote! { #elim_expr: HasEval<__NF: #ret_canon_bound> },
        });
    }
    let impl_where = where_ts(&dedup_obligs(impl_obligs));
    let trait_where = where_ts(&spec.capture_index_preds);

    let mut le_params: Vec<TokenStream> = life_names(lifetimes);
    le_params.push(quote! { __E: #cc_ref });
    le_params.extend(canon_pairs.iter().map(|(n, b)| {
        if b.is_empty() {
            quote! { #n }
        } else {
            quote! { #n: #b }
        }
    }));

    let mut infer_obligs = Vec::new();
    if let RetKind::Value(info) = &spec.ret_spec.kind {
        infer_obligs.extend(index_where_preds(
            info,
            raw_pairs,
            false,
            spec.current_dom.as_ref(),
            table,
        ));
    }
    let infer_where = where_ts(&dedup_obligs(infer_obligs));

    let infer_and_intro = match &spec.ret_spec.kind {
        RetKind::Value(info) => {
            let dp = &info.dom_path;
            let as_type = app(quote! { #dp::AsType }, &info.as_type_args);
            let intro_impl = if info.is_indexed {
                let intro_path = app(quote! { #dp::Intro }, &info.positional);
                let assigns: Vec<TokenStream> = info
                    .indices
                    .iter()
                    .map(|idx| {
                        let n = &idx.name;
                        let v = &idx.value;
                        quote! { type #n = #v; }
                    })
                    .collect();
                quote! {
                    #weak_head #intro_path for #match_app #infer_where {
                        #(#assigns)*
                    }
                }
            } else {
                TokenStream::new()
            };
            quote! {
                #weak_head InferType for #match_app #infer_where {
                    type Type = #as_type;
                }
                #intro_impl
            }
        }
        RetKind::OfType(t) => quote! {
            #weak_head InferType for #match_app {
                type Type = #t;
            }
        },
        RetKind::Type => quote! {
            #val_head Type for #match_app
            where
                Dtt::Evaluator: #cc_bridged,
            {}
        },
        RetKind::Other => TokenStream::new(),
    };

    let match_out_decl = if ret_canon_bound.is_empty() {
        quote! { type #out_id; }
    } else {
        quote! { type #out_id: #ret_canon_bound; }
    };
    let fn_id = Ident::new(names::FN_ALIAS, span);
    let as_term_id = Ident::new(names::AS_TERM, span);
    quote_spanned! { span =>
        #[doc = "Nested match carrier expression."]
        #match_struct_def

        #unb_head Dtt::Expr for #match_app {
            type __DttExprKind = Dtt::ExprKind::Match<#fn_id::#as_term_id>;
        }

        #infer_and_intro

        #[doc = "Computation trait for this nested match."]
        #[diagnostic::on_unimplemented(
            message = "cannot evaluate nested `match`",
            label = "`{Self}` does not satisfy `Match__CanCall`",
            note = "check the match scrutinee type and every arm body"
        )]
        pub trait Match__CanCall #canon_generics : #super_chain #trait_where {
            #[doc = "Evaluated canonical output of the nested match."]
            #match_out_decl
        }

        #[doc = "Local projection alias for this nested match."]
        pub type Match__LocalEval<#(#le_params),*> = <__E as #cc_ref>::#out_id;

        #canon_head #cc_ref for Dtt::Evaluator #impl_where {
            type #out_id = Eval<#elim_expr>;
        }

        #val_head HasEval for #match_app
        where
            Dtt::Evaluator: #cc_bridged,
        {
            type __NF = <Dtt::Evaluator as #cc_bridged>::#out_id;
        }
    }
}
