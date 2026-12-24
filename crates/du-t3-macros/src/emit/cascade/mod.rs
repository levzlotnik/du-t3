//! Emission for bare `pub struct Fn<...>` + hidden `__du_t3_compute_<Fn>`
//! clause-functions (`__CanCall` + `__LocalEval` + `Dtt::Evaluator`),
//! `_match_k`, `_block_k`, `_struct_k`, and `holes`.

mod carrier;
mod match_;
mod match_carrier;
mod match_large;
mod pi_motive;
mod traits;

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::cancall::{bridge_param_arg, lower_cancall_expr, push_unique_ts};
use crate::analyze::{
    BoundMode, Oblig, canonical_field_bound, dedup_obligs, has_value_conjunct, parse_value_bound,
    subst_idents, translate_bound, translate_where_pred,
};
use crate::convention::names;
use crate::diagnostics::compile_error;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head_spanned, life_names, life_phantoms, module_allow,
    phantom_tuple, where_ts,
};
use crate::ir::{
    CascadeBody, CascadeSpec, ChildMod, DomainIndexTable, HoleSpec, MatchKind, RetKind,
    ScopeNesting,
};
use crate::lower::ret::{
    index_preds_for_bound, index_where_preds, raw_bound_for_ret, ret_canon_bound_for_cancall,
};
use crate::tokens::app;

/// Emit one child helper module (`_match_k`, `_block_k`, or `_struct_k`).
pub(crate) fn emit_child_mod(child: &ChildMod, table: &DomainIndexTable) -> TokenStream {
    match child {
        ChildMod::Match(m) => match_::emit_match_capture(m, table),
        ChildMod::Block(b) => carrier::emit_block(b, table),
        ChildMod::Carrier(c) => carrier::emit_carrier(c, table),
    }
}

/// Whether `name` appears bare (not followed by `::`) inside `ts`.
fn occurs_bare(name: &Ident, ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Ident(id) if id == name => {
                let prev_cc = i >= 2
                    && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
                let next_cc = matches!(toks.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':')
                    && matches!(toks.get(i + 2), Some(TokenTree::Punct(p)) if p.as_char() == ':');
                if !prev_cc && !next_cc {
                    return true;
                }
            }
            TokenTree::Group(g) => {
                if occurs_bare(name, &g.stream()) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Emit one bare `pub struct Fn<...>` plus its hidden `__du_t3_compute_<Fn>`
/// compute module (`__CanCall`, `__LocalEval`, `Dtt::Evaluator`, `HasEval`).
pub fn emit_zfn(spec: &CascadeSpec, table: &DomainIndexTable) -> TokenStream {
    let attrs = &spec.attrs;
    let name = &spec.name;
    let span = spec.span;
    let lint = module_allow();
    let compute_mod = format_ident!("{}{}", names::COMPUTE_MOD_PREFIX, name, span = span);
    let scope_imports = traits::scope_imports(&spec.nesting, name);
    let use_items: Vec<TokenStream> = spec.uses.iter().map(|u| quote! { use #u; }).collect();
    let current_dom = match &spec.nesting {
        ScopeNesting::InDomain { dom } => Some(dom),
        _ => None,
    };

    let lifetimes = &spec.telescope.lifetimes;
    let life_args = life_names(lifetimes);
    let raw_pairs = spec.telescope.as_pairs();

    let unb_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let unb_decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let unb_head = impl_head_spanned(&unb_decl, span);

    let mut arg_names: Vec<TokenStream> = life_args.clone();
    arg_names.extend(raw_pairs.iter().map(|(n, _)| quote! { #n }));
    let struct_app = app(quote! { #name }, &arg_names);

    let mut bridged_args: Vec<TokenStream> = life_args.clone();
    bridged_args.extend(raw_pairs.iter().map(|(n, b)| bridge_param_arg(n, b)));

    let (surface_alias, hidden_struct_def) = if arg_names.is_empty() {
        (
            quote_spanned! { span =>
                #attrs
                #[allow(non_camel_case_types)]
                pub type #name = #compute_mod::#name;
            },
            quote_spanned! { span =>
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                pub struct #name;
            },
        )
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(raw_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        (
            quote_spanned! { span =>
                #attrs
                #[allow(non_camel_case_types)]
                pub type #name<#unb_decl> = #compute_mod::#name<#(#arg_names),*>;
            },
            quote_spanned! { span =>
                #[doc(hidden)]
                #[allow(non_camel_case_types)]
                pub struct #name<#unb_decl>(::core::marker::PhantomData<fn() -> #tuple>);
            },
        )
    };

    let is_large_match = matches!(
        &spec.body,
        CascadeBody::Match { kind, .. } if kind.is_large()
    );
    let is_has_eval_ret = matches!(spec.ret.kind, RetKind::Other) && spec.ret.is_has_eval;
    let needs_type_sort = matches!(spec.ret.kind, RetKind::Type) && !is_large_match;
    let is_type_ret = matches!(spec.ret.kind, RetKind::Type);
    let type_tokens = match &spec.ret.kind {
        RetKind::Value(info) => {
            let dp = &info.dom_path;
            app(quote! { #dp::AsType }, &info.as_type_args)
        }
        RetKind::OfType(t) => quote! { #t },
        RetKind::Type => quote! { TypeSort },
        RetKind::Other if is_has_eval_ret => TokenStream::new(),
        RetKind::Other => {
            return compile_error(span, "du_t3::program!: unsupported zfn return bound");
        }
    };

    let type_sort = if needs_type_sort {
        quote! {
            #[doc = "Internal sort for type-returning clause-function expressions."]
            #[doc(hidden)]
            pub struct TypeSort;
            impl Dtt::Expr for TypeSort {
                type __DttExprKind = Dtt::ExprKind::InternalType;
            }
            impl Dtt::HasEval for TypeSort {
                type __NF = Self;
            }
            impl Type for TypeSort {}
        }
    } else {
        TokenStream::new()
    };

    let mut context_ts: TokenStream = raw_pairs.iter().map(|(_, b)| b.clone()).collect();
    for wp in &spec.where_preds {
        context_ts.extend(wp.clone());
    }
    let mut earlier_val_weak: Vec<Ident> = Vec::new();
    let weak_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| {
            let bridged = crate::analyze::bridge_dep_positional(b, &earlier_val_weak);
            let mode = if has_value_conjunct(b)
                && (occurs_bare(n, &type_tokens) || occurs_bare(n, &context_ts))
            {
                earlier_val_weak.push(n.clone());
                BoundMode::RawValue
            } else {
                BoundMode::Weak
            };
            (n.clone(), translate_bound(&bridged, mode, Some(table)))
        })
        .collect();
    let weak_decl = decls_with_lifetimes(lifetimes, &weak_pairs);
    let weak_head = impl_head_spanned(&weak_decl, span);

    let mut earlier_val_strong: Vec<Ident> = Vec::new();
    let strong_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| {
            let bridged = crate::analyze::bridge_dep_positional(b, &earlier_val_strong);
            if has_value_conjunct(b) {
                earlier_val_strong.push(n.clone());
            }
            (n.clone(), translate_bound(&bridged, BoundMode::RawValue, Some(table)))
        })
        .collect();
    let strong_decl = decls_with_lifetimes(lifetimes, &strong_pairs);

    let canon_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| (n.clone(), canonical_field_bound(n, b, Some(table))))
        .collect();
    let canon_decl = decls_with_lifetimes(lifetimes, &canon_pairs);
    let canon_generics = angle(&canon_decl);

    let mut param_has_zfn_idx: Vec<Ident> = Vec::new();
    for (pname, b) in &raw_pairs {
        let idx_obs = index_preds_for_bound(b, &raw_pairs, true, current_dom, table);
        if !idx_obs.is_empty() {
            param_has_zfn_idx.push(pname.clone());
        }
    }

    let mut zfn_idx_eval_obligs: Vec<Oblig> = Vec::new();
    let mut zfn_idx_canon_obligs: Vec<Oblig> = Vec::new();
    if !param_has_zfn_idx.is_empty() {
        let eval_subj = quote! { Dtt::Evaluator };
        if let CascadeBody::Direct { expr, .. } = &spec.body {
            let mut val_ccs = Vec::new();
            let _ = lower_cancall_expr(
                expr,
                &eval_subj,
                false,
                &raw_pairs,
                current_dom,
                table,
                &mut val_ccs,
            );
            for cc in val_ccs {
                if !param_has_zfn_idx.iter().any(|p| occurs_bare(p, &cc)) {
                    zfn_idx_eval_obligs.push(Oblig {
                        pred: quote! { Dtt::Evaluator: #cc },
                    });
                }
            }
            let mut can_ccs = Vec::new();
            let _ = lower_cancall_expr(
                expr,
                &eval_subj,
                true,
                &raw_pairs,
                current_dom,
                table,
                &mut can_ccs,
            );
            for cc in can_ccs {
                if !param_has_zfn_idx.iter().any(|p| occurs_bare(p, &cc)) {
                    zfn_idx_canon_obligs.push(Oblig {
                        pred: quote! { Dtt::Evaluator: #cc },
                    });
                }
            }
        }
    }

    let mut infer_obligs: Vec<Oblig> = zfn_idx_eval_obligs.clone();
    if let RetKind::Value(info) = &spec.ret.kind {
        infer_obligs.extend(index_where_preds(
            info,
            &raw_pairs,
            false,
            current_dom,
            table,
        ));
    }
    for wp in &spec.where_preds {
        infer_obligs.push(Oblig {
            pred: translate_where_pred(wp, BoundMode::Weak, Some(table)),
        });
    }
    let infer_where = where_ts(&dedup_obligs(infer_obligs));

    let infer_impl = if is_large_match || is_has_eval_ret {
        TokenStream::new()
    } else {
        quote_spanned! { span =>
            #[doc = "Syntactic type inference on this clause-function expression."]
            #weak_head InferType for #struct_app #infer_where {
                type Type = #type_tokens;
            }
        }
    };

    let intro_impl = match &spec.ret.kind {
        RetKind::Value(info) if info.is_indexed => {
            let dp = &info.dom_path;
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
            quote_spanned! { span =>
                #[doc = "Syntactic index exposure on this indexed clause-function expression."]
                #weak_head #intro_path for #struct_app #infer_where {
                    #(#assigns)*
                }
            }
        }
        _ => TokenStream::new(),
    };

    let cc_id = traits::abi_ident(names::CAN_CALL_TRAIT);
    let out_id = traits::abi_ident(names::OUT_ASSOC);
    let cc_ref = app(quote! { #cc_id }, &arg_names);
    let cc_bridged = app(quote! { #cc_id }, &bridged_args);
    let out_self_proj = quote! { <Self as #cc_ref>::#out_id };

    let mut supertraits: Vec<TokenStream> = Vec::new();
    let ret_canon_bound = ret_canon_bound_for_cancall(
        &spec.ret,
        &out_self_proj,
        &raw_pairs,
        current_dom,
        table,
        &mut supertraits,
    );

    let mut user_canon_where: Vec<Oblig> = zfn_idx_canon_obligs;
    for wp in &spec.where_preds {
        if !crate::analyze::token_occurs("IsDefEq", wp)
            && crate::analyze::bounds::split_top_level_defeq(wp).is_none()
            && crate::analyze::bounds::split_eval_eq(wp).is_none()
        {
            user_canon_where.push(Oblig {
                pred: translate_where_pred(wp, BoundMode::Canonical, Some(table)),
            });
        }
    }

    let mut user_val_where: Vec<Oblig> = zfn_idx_eval_obligs;
    for wp in &spec.where_preds {
        user_val_where.push(Oblig {
            pred: translate_where_pred(wp, BoundMode::RawValue, Some(table)),
        });
    }

    let mut impl_only_supers: Vec<TokenStream> = Vec::new();
    let (
        body_span,
        direct_expr_opt,
        cc_impl_rhs,
        cc_impl_extra_obligs,
        is_match_body,
        top_match_mod,
    ) = match &spec.body {
        CascadeBody::Direct {
            span: bspan,
            expr,
            cancalls,
            obligs,
        } => {
            let self_subj = quote! { Self };
            let mut body_supers: Vec<TokenStream> = Vec::new();
            for cc in cancalls {
                push_unique_ts(&mut body_supers, cc.clone());
            }
            let canon_body = lower_cancall_expr(
                expr,
                &self_subj,
                true,
                &raw_pairs,
                current_dom,
                table,
                &mut body_supers,
            );
            for cc in body_supers {
                let mentions_zfn_idx_param = param_has_zfn_idx
                    .iter()
                    .any(|p| occurs_bare(p, &cc));
                if spec.is_block_body || mentions_zfn_idx_param {
                    push_unique_ts(&mut impl_only_supers, cc);
                } else {
                    push_unique_ts(&mut supertraits, cc);
                }
            }
            let canon_body = if matches!(spec.ret.kind, RetKind::Value(_) | RetKind::OfType(_))
                && crate::tokens::single_ident(&canon_body).is_none()
                && !canon_body.to_string().contains(names::LOCAL_EVAL_SUFFIX)
                && !canon_body.to_string().starts_with("Eval <")
            {
                quote! { Eval<#canon_body> }
            } else {
                canon_body
            };
            (
                *bspan,
                Some(expr.clone()),
                canon_body,
                obligs.clone(),
                false,
                TokenStream::new(),
            )
        }
        CascadeBody::Match {
            span: mspan,
            scrut_expr,
            dom_path,
            dom_elim,
            dom_params,
            scrut_indices,
            matcher_args,
            kind,
            obligs,
            match_mod,
        } => {
            let mod_ident = &match_mod.mod_name;
            let make_large_infer = || {
                let mut sort_args = dom_params.clone();
                for iname in scrut_indices {
                    sort_args.push(quote! { <#scrut_expr as #dom_path::Intro<#(#dom_params),*>>::#iname });
                }
                let sort_bump = app(quote! { #dom_path::elim::large::SortBump }, &sort_args);
                let mut li_args = dom_params.clone();
                li_args.push(sort_bump);
                app(quote! { #dom_path::elim::large::LargeInfer }, &li_args)
            };
            let mut extra = obligs.clone();
            let rhs = match kind {
                MatchKind::Large => {
                    let matcher_app = app(quote! { #mod_ident::Matcher }, matcher_args);
                    let large_elim = app(quote! { #dom_path::elim::large::Elim }, dom_params);
                    let li = make_large_infer();
                    quote! {
                        Eval<<<#scrut_expr as #large_elim>::Rec<#matcher_app> as #li>::__DttUnwrap>
                    }
                }
                MatchKind::LargeBelow => {
                    let step_app = app(quote! { #mod_ident::StepImpl }, matcher_args);
                    let li = make_large_infer();
                    let rec = quote! {
                        <#scrut_expr as #dom_elim>::Rec<#dom_path::below::BRecMatcher<#step_app>>
                    };
                    extra.push(Oblig {
                        pred: quote! { #rec: Dtt::BelowPairProj<Fst: #li> },
                    });
                    quote! { Eval<<<#rec as Dtt::BelowPairProj>::Fst as #li>::__DttUnwrap> }
                }
                MatchKind::SmallBelow => {
                    let step_app = app(quote! { #mod_ident::StepImpl }, matcher_args);
                    let rec = quote! {
                        <#scrut_expr as #dom_elim>::Rec<#dom_path::below::BRecMatcher<#step_app>>
                    };
                    if let RetKind::OfType(t) = &spec.ret.kind {
                        extra.push(Oblig {
                            pred: quote! { #rec: HasEval },
                        });
                        extra.push(Oblig {
                            pred: quote! { Eval<#rec>: OfType<#t> + HasEval<__NF = Eval<#rec>> },
                        });
                    } else if ret_canon_bound.is_empty() {
                        extra.push(Oblig {
                            pred: quote! { #rec: HasEval },
                        });
                    } else {
                        extra.push(Oblig {
                            pred: quote! { #rec: HasEval<__NF: #ret_canon_bound> },
                        });
                    }
                    quote! { Eval<#rec> }
                }
                MatchKind::Small => {
                    let matcher_app = app(quote! { #mod_ident::Matcher }, matcher_args);
                    let rec = quote! {
                        <#scrut_expr as #dom_elim>::Rec<#matcher_app>
                    };
                    if let RetKind::OfType(t) = &spec.ret.kind {
                        extra.push(Oblig {
                            pred: quote! { #rec: HasEval },
                        });
                        extra.push(Oblig {
                            pred: quote! { Eval<#rec>: OfType<#t> + HasEval<__NF = Eval<#rec>> },
                        });
                    } else if ret_canon_bound.is_empty() {
                        extra.push(Oblig {
                            pred: quote! { #rec: HasEval },
                        });
                    } else {
                        extra.push(Oblig {
                            pred: quote! { #rec: HasEval<__NF: #ret_canon_bound> },
                        });
                    }
                    quote! { Eval<#rec> }
                }
            };
            let mm = match_::emit_match_capture(match_mod, table);
            (*mspan, None, rhs, extra, true, mm)
        }
        CascadeBody::PiMatch {
            span: pspan,
            pi_mod,
        } => {
            let mod_ident = &pi_mod.mod_name;
            let scrut = &pi_mod.scrut_name;
            let dom_elim = &pi_mod.dom_elim;
            let mut fixed_args: Vec<TokenStream> = life_args.clone();
            fixed_args.extend(pi_mod.fixed_raw.iter().map(|(n, _)| quote! { #n }));
            let matcher_app = app(quote! { #mod_ident::OuterMatcher }, &fixed_args);
            let rec = quote! { <#scrut as #dom_elim>::Rec<#matcher_app> };

            let mut pi_canon_args = fixed_args.clone();
            for (iname, ibound) in &pi_mod.scrut_indices {
                if crate::analyze::bound_implies_has_eval(ibound) {
                    pi_canon_args.push(quote! { #iname: IsDefEq<#scrut::#iname> });
                } else {
                    pi_canon_args.push(quote! { #iname = #scrut::#iname });
                }
            }
            let pi_canon_bound = app(quote! { _pi_motive::Value }, &pi_canon_args);

            let mut app_args = fixed_args;
            app_args.push(rec.clone());
            app_args.extend(pi_mod.changing_raw.iter().map(|(n, _)| quote! { #n }));
            let pi_app = app(quote! { _pi_motive::App }, &app_args);

            let mut extra = Vec::new();
            extra.push(Oblig {
                pred: quote! { #rec: HasEval<__NF: #pi_canon_bound> },
            });
            if let RetKind::OfType(t) = &spec.ret.kind {
                extra.push(Oblig {
                    pred: quote! { #pi_app: HasEval },
                });
                extra.push(Oblig {
                    pred: quote! { Eval<#pi_app>: OfType<#t> + HasEval<__NF = Eval<#pi_app>> },
                });
            } else if ret_canon_bound.is_empty() {
                extra.push(Oblig {
                    pred: quote! { #pi_app: HasEval },
                });
            } else {
                extra.push(Oblig {
                    pred: quote! { #pi_app: HasEval<__NF: #ret_canon_bound> },
                });
            }
            let pm = pi_motive::emit_pi_motive_match(pi_mod, table);
            (*pspan, None, quote! { Eval<#pi_app> }, extra, true, pm)
        }
    };

    let super_chain = if supertraits.is_empty() {
        quote! { Dtt::CanCompute }
    } else {
        quote! { Dtt::CanCompute #(+ #supertraits)* }
    };
    let cc_trait_where = where_ts(&dedup_obligs(user_canon_where.clone()));

    let mut cc_impl_obligs: Vec<Oblig> = Vec::new();
    let mut all_impl_supers = supertraits.clone();
    for cc in &impl_only_supers {
        push_unique_ts(&mut all_impl_supers, cc.clone());
    }
    if !all_impl_supers.is_empty() {
        cc_impl_obligs.push(Oblig {
            pred: quote! { Self: #(#all_impl_supers)+* },
        });
    }
    cc_impl_obligs.extend(user_canon_where.clone());
    cc_impl_obligs.extend(cc_impl_extra_obligs);

    let data_gate = if spec.is_block_body {
        raw_pairs.iter().enumerate().find_map(|(idx, (pname, raw_b))| {
            let vp = parse_value_bound(raw_b)?;
            if !vp.indices.is_empty() || !table.is_zstruct(&vp.dom_segs) {
                return None;
            }
            let used_in_other_param = canon_pairs
                .iter()
                .enumerate()
                .any(|(j, (_, b))| j != idx && occurs_bare(pname, b));
            if used_in_other_param {
                return None;
            }
            Some((idx, pname.clone(), vp))
        })
    } else {
        None
    };

    let (cc_impl_head, cc_impl_ref, cc_impl_where, cc_impl_rhs_final) =
        if let Some((idx, pname, vp)) = data_gate {
            let i_ident = Ident::new("__Dtt_I", body_span);
            let mut data_args = vp.positional;
            data_args.push(quote! { #i_ident });
            let dom_path = vp.dom_path;
            let data_ty = app(quote! { #dom_path::Data }, &data_args);
            let mut impl_pairs = canon_pairs.clone();
            let orig_canon_bound = impl_pairs[idx].1.clone();
            impl_pairs[idx] = (i_ident, TokenStream::new());
            let impl_decl = decls_with_lifetimes(lifetimes, &impl_pairs);
            let map = [(pname.to_string(), data_ty.clone())];
            let impl_ref = subst_idents(&cc_ref, &map);
            let impl_rhs = subst_idents(&cc_impl_rhs, &map);
            let mut impl_obligs: Vec<Oblig> = cc_impl_obligs
                .into_iter()
                .map(|o| Oblig {
                    pred: subst_idents(&o.pred, &map),
                })
                .collect();
            if !orig_canon_bound.is_empty() {
                impl_obligs.push(Oblig {
                    pred: quote! { #data_ty: #orig_canon_bound },
                });
            }
            (
                impl_head_spanned(&impl_decl, body_span),
                impl_ref,
                where_ts(&dedup_obligs(impl_obligs)),
                impl_rhs,
            )
        } else {
            (
                impl_head_spanned(&canon_decl, body_span),
                cc_ref.clone(),
                where_ts(&dedup_obligs(cc_impl_obligs)),
                cc_impl_rhs,
            )
        };

    let mut le_params: Vec<TokenStream> = life_args.clone();
    le_params.push(quote! { __E: #cc_ref });
    le_params.extend(canon_pairs.iter().map(|(n, b)| {
        if b.is_empty() {
            quote! { #n }
        } else {
            quote! { #n: #b }
        }
    }));

    let mut has_eval_obligs = user_val_where;
    has_eval_obligs.push(Oblig {
        pred: quote! { Dtt::Evaluator: #cc_bridged },
    });
    if !impl_only_supers.is_empty() {
        let eval_subj = quote! { Dtt::Evaluator };
        if let CascadeBody::Direct { expr, .. } = &spec.body {
            let mut val_ccs = Vec::new();
            let _ = lower_cancall_expr(
                expr,
                &eval_subj,
                false,
                &raw_pairs,
                current_dom,
                table,
                &mut val_ccs,
            );
            for cc in val_ccs {
                if param_has_zfn_idx.iter().any(|p| occurs_bare(p, &cc)) {
                    has_eval_obligs.push(Oblig {
                        pred: quote! { Dtt::Evaluator: #cc },
                    });
                }
            }
        }
    }
    let has_eval_where = where_ts(&dedup_obligs(has_eval_obligs));
    let bhead = impl_head_spanned(&strong_decl, body_span);

    let diag_msg = if raw_pairs.is_empty() {
        format!("cannot evaluate `{name}`")
    } else {
        let placeholders: Vec<String> = raw_pairs.iter().map(|(n, _)| format!("{{{n}}}")).collect();
        format!("cannot evaluate `{name}<{}>`", placeholders.join(", "))
    };
    let diag_label = format!("`{{Self}}` does not satisfy `{name}__CanCall`");
    let diag_note = "this failure can also be a return-type/domain mismatch: the body's normal form does not inhabit the declared return bound";

    let out_decl = if ret_canon_bound.is_empty() {
        quote! { type #out_id; }
    } else {
        quote! { type #out_id: #ret_canon_bound; }
    };
    let cc_and_eval_items = quote_spanned! { body_span =>
        #[doc = "Call judgement for this clause-function (`Dtt::Evaluator: Fn__CanCall<...>`)."]
        #[diagnostic::on_unimplemented(
            message = #diag_msg,
            label = #diag_label,
            note = #diag_note
        )]
        pub trait #cc_id #canon_generics : #super_chain #cc_trait_where {
            #[doc = "Evaluated canonical output of this clause-function."]
            #out_decl
        }

        #[doc = "Local projection alias for this clause-function inside trait bounds."]
        pub type __LocalEval<#(#le_params),*> #cc_trait_where = <__E as #cc_ref>::#out_id;

        #[doc = "Evaluates this clause-function on `Dtt::Evaluator`."]
        #cc_impl_head #cc_impl_ref for Dtt::Evaluator #cc_impl_where {
            type #out_id = #cc_impl_rhs_final;
        }

        #[doc = "Evaluates this clause-function expression by delegating solely to `Dtt::Evaluator: __CanCall`."]
        #bhead HasEval for #struct_app #has_eval_where {
            type __NF = <Dtt::Evaluator as #cc_bridged>::#out_id;
        }
    };

    let type_impl = if is_type_ret {
        quote_spanned! { body_span =>
            #[doc = "A type-returning clause-function expression is a `Type`."]
            #bhead Type for #struct_app #has_eval_where {}
        }
    } else {
        TokenStream::new()
    };

    let ret_check_head = impl_head_spanned(&canon_decl, body_span);
    let mut ret_check_obligs: Vec<Oblig> = user_canon_where.clone();
    ret_check_obligs.push(Oblig {
        pred: quote! { Dtt::Evaluator: #cc_ref },
    });
    let self_to_eval = [("Self".to_string(), quote! { Dtt::Evaluator })];
    for cc in &impl_only_supers {
        let cc_eval = crate::analyze::subst_idents(cc, &self_to_eval);
        ret_check_obligs.push(Oblig {
            pred: quote! { Dtt::Evaluator: #cc_eval },
        });
    }
    let ret_check_where = where_ts(&dedup_obligs(ret_check_obligs));
    let ret_check_diag_msg =
        "the body of this function does not satisfy the declared return bound (`_ReturnCheck`)";
    let ret_check_diag_label = "`{Self}` does not satisfy `_ReturnCheck`";
    let ret_check_diag_note =
        "check that the body's normal form inhabits the declared return domain";
    let return_check_items = if !is_match_body && !spec.is_block_body {
        if let Some(eval_expr) = direct_expr_opt {
            let ret_check_ref = app(quote! { _ReturnCheck }, &arg_names);
            match &spec.ret.kind {
                RetKind::Value(info) => {
                    let raw_ret = raw_bound_for_ret(info);
                    quote_spanned! { body_span =>
                        #[doc(hidden)]
                        #[diagnostic::on_unimplemented(
                            message = #ret_check_diag_msg,
                            label = #ret_check_diag_label,
                            note = #ret_check_diag_note
                        )]
                        pub trait _ReturnCheck #canon_generics : Dtt::ReturnCheck #ret_check_where {
                            type _Ret: #raw_ret;
                        }

                        #[doc(hidden)]
                        #ret_check_head #ret_check_ref for #struct_app #ret_check_where {
                            type _Ret = #eval_expr;
                        }
                    }
                }
                RetKind::OfType(t) => quote_spanned! { body_span =>
                    #[doc(hidden)]
                    #[diagnostic::on_unimplemented(
                        message = #ret_check_diag_msg,
                        label = #ret_check_diag_label,
                        note = #ret_check_diag_note
                    )]
                    pub trait _ReturnCheck #canon_generics : Dtt::ReturnCheck #ret_check_where {
                        type _Ret: OfType<#t>;
                    }

                    #[doc(hidden)]
                    #ret_check_head #ret_check_ref for #struct_app #ret_check_where {
                        type _Ret = #eval_expr;
                    }
                },
                RetKind::Type => quote_spanned! { body_span =>
                    #[doc(hidden)]
                    #[diagnostic::on_unimplemented(
                        message = #ret_check_diag_msg,
                        label = #ret_check_diag_label,
                        note = #ret_check_diag_note
                    )]
                    pub trait _ReturnCheck #canon_generics : Dtt::ReturnCheck {
                        type _Ret: Type;
                    }

                    #[doc(hidden)]
                    #ret_check_head #ret_check_ref for #struct_app #ret_check_where {
                        type _Ret = #eval_expr;
                    }
                },
                RetKind::Other => TokenStream::new(),
            }
        } else {
            TokenStream::new()
        }
    } else {
        TokenStream::new()
    };

    let as_term_id = traits::abi_ident(names::AS_TERM);
    let lambda_id = format_ident!("{}{}", name, names::LAMBDA_SUFFIX);
    let can_call_id = format_ident!("{}{}", name, names::CAN_CALL_SUFFIX);
    let local_eval_id = format_ident!("{}{}", name, names::LOCAL_EVAL_SUFFIX);
    let child_mods: Vec<TokenStream> = spec
        .child_mods
        .iter()
        .map(|c| emit_child_mod(c, table))
        .collect();
    let holes_mod = emit_holes_mod(&spec.holes, table);
    let module_doc = format!("Hidden compute module for clause-function `{name}`.");
    let lambda_doc = format!("Lambda token for clause-function `{name}`.");
    let cc_doc = format!("Call judgement for clause-function `{name}`.");

    quote_spanned! { span =>
        #surface_alias

        #[doc = #lambda_doc]
        #[allow(non_camel_case_types)]
        pub use #compute_mod::#as_term_id as #lambda_id;

        #[doc = #cc_doc]
        #[allow(non_camel_case_types)]
        pub use #compute_mod::#cc_id as #can_call_id;

        #[doc(hidden)]
        #[allow(non_camel_case_types)]
        pub use #compute_mod::__LocalEval as #local_eval_id;

        #[doc = #module_doc]
        #[doc(hidden)]
        #lint
        pub mod #compute_mod {
            #scope_imports
            #(#[allow(unused_imports)] #use_items)*

            #hidden_struct_def

            #[doc = "Zero-generic term token identifying this clause-function."]
            #[doc(hidden)]
            pub struct #as_term_id;

            #[doc = "The function term token is an expression."]
            impl Dtt::Expr for #as_term_id {
                type __DttExprKind = Dtt::ExprKind::Zfn;
            }

            #[doc = "The clause-function application is an expression."]
            #unb_head Dtt::Expr for #struct_app {
                type __DttExprKind = Dtt::ExprKind::ZfnApp<#as_term_id>;
            }

            #type_sort
            #infer_impl
            #intro_impl
            #cc_and_eval_items
            #type_impl
            #return_check_items

            #top_match_mod

            #(#child_mods)*

            #holes_mod
        }
    }
}

/// Emit `pub mod holes { ... }` when a `zfn` contains one or more `?name` holes.
fn emit_holes_mod(holes: &[HoleSpec], table: &DomainIndexTable) -> TokenStream {
    if holes.is_empty() {
        return TokenStream::new();
    }
    let holes_id = traits::abi_ident(names::HOLES_MOD);
    let lint = module_allow();
    let hole_mods: Vec<TokenStream> = holes.iter().map(|h| emit_one_hole(h, table)).collect();
    quote! {
        #[doc = "Named typed holes declared in this function."]
        #[doc(hidden)]
        #lint
        pub mod #holes_id {
            #(#hole_mods)*
        }
    }
}

/// Emit one `pub mod <name> { pub struct Hole<...>(...); impl Expr ... }`
/// hole carrier inside `pub mod holes`.
fn emit_one_hole(hole: &HoleSpec, table: &DomainIndexTable) -> TokenStream {
    let name = &hole.name;
    let span = hole.span;
    let hole_id = Ident::new(names::HOLE_STRUCT, span);
    let lifetimes = &hole.captures.lifetimes;
    let pairs: Vec<(Ident, TokenStream)> = hole
        .captures
        .as_pairs()
        .into_iter()
        .map(|(n, b)| (n, translate_bound(&b, BoundMode::Canonical, Some(table))))
        .collect();
    let unb_pairs: Vec<(Ident, TokenStream)> = pairs
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let head = impl_head_spanned(&decl, span);
    let mut args: Vec<TokenStream> = life_names(lifetimes);
    args.extend(pairs.iter().map(|(n, _)| quote! { #n }));
    let applied = app(quote! { #hole_id }, &args);
    let struct_def = if args.is_empty() {
        quote_spanned! { span => #[doc(hidden)] pub struct #hole_id; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote_spanned! { span =>
            #[doc(hidden)]
            pub struct #hole_id<#decl>(::core::marker::PhantomData<fn() -> #tuple>);
        }
    };
    let enclosing = &hole.enclosing;
    let mod_doc = format!("Named typed hole `?{name}`.");
    quote! {
        #[doc = #mod_doc]
        #[doc(hidden)]
        pub mod #name {
            use super::super::*;

            #[doc = "Carrier struct for this named typed hole (deliberately has no `HasEval` impl)."]
            #struct_def

            #head Dtt::Expr for #applied {
                type __DttExprKind = Dtt::ExprKind::Hole<super::super::AsTerm, #enclosing>;
            }
        }
    }
}
