//! Per-arm match lowering extracted from `lower/match_.rs` to keep every file
//! well under the 1000 LoC discipline.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::cancall::lower_cancall_expr;
use crate::analyze::recursion::DescentEntry;
use crate::analyze::{
    BoundMode, Oblig, ScrutType, arm_field_bounds, dedup_obligs, has_interface,
    is_recursive_arm_field, scrut_canonical_bound, split_pat_args, subst_idents,
    subst_param_with_indices, token_occurs, translate_bound, translate_where_pred,
};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::ir::{ArmBody, ArmSpec, DomainIndexTable, MatchKind, RetKind, TypeParam};
use crate::lower::body::lower_body;
use crate::lower::holes::{body_contains_hole, carrier_in_path};
use crate::lower::match_atb::derive_captures_from_indices;
use crate::lower::ret::{index_preds_for_bound, parse_ret_spec};
use crate::lower::{Amb, LowerCtx};
use crate::syntax::{Arm, Body, LifetimeParam};
use crate::tokens::{app, is_lifetime, path_ts};

/// Immutable match-wide environment shared across all arms of a `_match_k`.
pub(crate) struct ArmLowerEnv<'a> {
    pub st: &'a ScrutType,
    pub lifetimes: &'a [LifetimeParam],
    pub full_amb: &'a [Amb],
    pub stripped_pairs: &'a [(Ident, TokenStream)],
    pub scrut_param: &'a Ident,
    pub scrut_str: &'a str,
    pub dom_path: &'a TokenStream,
    pub dom_short_name: &'a str,
    pub dom_intro: &'a TokenStream,
    pub dom_params: &'a [TokenStream],
    pub dom_indices: &'a [TypeParam],
    pub captures: &'a [TypeParam],
    pub raw_captures: &'a [(Ident, TokenStream)],
    pub capture_let_canons: &'a [(Ident, TokenStream)],
    pub scrut_orig_atbs: &'a [(String, TokenStream)],
    pub ret_bound: &'a TokenStream,
    pub ret_idx_items: &'a [(Ident, bool)],
    pub user_where: &'a [TokenStream],
    pub match_kind: MatchKind,
    pub is_top_match: bool,
    pub use_below_step: bool,
    pub use_large_elim: bool,
    pub is_large_below: bool,
    pub parent_descent: Option<&'a DescentEntry>,
    pub mat_param_names: &'a [TokenStream],
    pub motive_fam_app: &'a TokenStream,
    pub match_as_type_path: &'a TokenStream,
    pub current_dom: Option<&'a Ident>,
    pub table: &'a DomainIndexTable,
}

/// Lower all arms of a `match` expression into `Vec<ArmSpec>`.
pub(crate) fn lower_match_arms(
    arms_in: &[Arm],
    env: &ArmLowerEnv<'_>,
    outer_ctx: &LowerCtx<'_>,
    match_ctx: &mut LowerCtx<'_>,
) -> Result<Vec<ArmSpec>, Error> {
    let ret_idx_assoc = |name: &Ident| format_ident!("__RetIdx_{}", name);
    let mut seen_ctors: Vec<String> = Vec::new();
    let mut arms: Vec<ArmSpec> = Vec::with_capacity(arms_in.len());

    for arm in arms_in {
        let ctor_name = arm
            .ctor
            .last()
            .expect("constructor path has at least one segment")
            .clone();
        let ctor_str = ctor_name.to_string();
        let first_for_ctor = !seen_ctors.contains(&ctor_str);
        if first_for_ctor {
            seen_ctors.push(ctor_str.clone());
        }
        let arm_struct_name = format_ident!("{}{}", names::ARM_PREFIX, ctor_name, span = arm.span);

        let (bare, typed) = split_pat_args(&arm.args);
        let ctor_ts = path_ts(&arm.ctor);
        let mut ctor_args: Vec<TokenStream> = env
            .st
            .params
            .iter()
            .filter(|p| is_lifetime(p))
            .cloned()
            .collect();
        ctor_args.extend(bare.into_iter().filter(|t| !is_lifetime(t)));
        for (n, _) in &typed {
            ctor_args.push(quote! { #n });
        }
        let ctor_app = app(ctor_ts, &ctor_args);

        let arm_field_names: Vec<String> = typed.iter().map(|(n, _)| n.to_string()).collect();
        let ambient_capture_names: Vec<String> = env
            .captures
            .iter()
            .map(|c| c.name.to_string())
            .filter(|name| !arm_field_names.contains(name))
            .collect();

        let mut matcher_fields: Vec<(Ident, TokenStream)> = Vec::with_capacity(typed.len());
        let mut arm_fields: Vec<(Ident, TokenStream)> = Vec::with_capacity(typed.len());
        let mut ih_params: Vec<(Ident, TokenStream)> = Vec::new();
        let mut eval_fields: Vec<Ident> = Vec::new();

        for (n, b) in &typed {
            let (mb, ab) =
                arm_field_bounds(n, b, env.st, &ambient_capture_names, Some(env.table));
            matcher_fields.push((n.clone(), mb));
            arm_fields.push((n.clone(), ab));
            if !has_interface(b) && is_recursive_arm_field(b, env.st) {
                eval_fields.push(n.clone());
                let dom_path = env.dom_path;
                if env.use_large_elim {
                    let ih = format_ident!("IH_{}", n);
                    let mut sort_args = env.dom_params.to_vec();
                    for idx in env.dom_indices {
                        let iname = &idx.name;
                        sort_args.push(quote! { #n::#iname });
                    }
                    let sort_bump = app(quote! { #dom_path::elim::large::SortBump }, &sort_args);
                    let mut li_args = env.dom_params.to_vec();
                    li_args.push(sort_bump);
                    let li = app(quote! { #dom_path::elim::large::LargeInfer }, &li_args);
                    ih_params.push((ih, li));
                } else if !env.use_below_step {
                    let ih = format_ident!("IH_{}", n);
                    let ih_ty = if env.is_large_below {
                        let mut sort_args = env.dom_params.to_vec();
                        for idx in env.dom_indices {
                            let iname = &idx.name;
                            sort_args.push(quote! { #n::#iname });
                        }
                        app(quote! { #dom_path::elim::large::SortBump }, &sort_args)
                    } else if !env.dom_indices.is_empty() {
                        let field_idxs: Vec<TokenStream> = env
                            .dom_indices
                            .iter()
                            .map(|idx| {
                                let iname = &idx.name;
                                quote! { #n::#iname }
                            })
                            .collect();
                        quote! { MatchAsType<#(#field_idxs),*> }
                    } else if !env.mat_param_names.is_empty() {
                        let mp = env.mat_param_names;
                        quote! { MatchAsType<#(#mp),*> }
                    } else {
                        quote! { MatchAsType }
                    };
                    ih_params.push((ih, quote! { InferType<Type: IsDefEq<#ih_ty>> }));
                }
            }
        }
        if env.use_below_step {
            let bp = format_ident!("__Below");
            let below_bound = if eval_fields.is_empty() {
                quote! { InferType<Type: IsDefEq<Unit::AsType>> }
            } else {
                let dom_path = env.dom_path;
                let mut b_args = env.dom_params.to_vec();
                b_args.push(env.motive_fam_app.clone());
                b_args.push(ctor_app.clone());
                quote! { InferType<Type: IsDefEq<#dom_path::below::Below<#(#b_args),*>>> }
            };
            ih_params.push((bp, below_bound));
        }

        let (derived, ctor_indices) = derive_captures_from_indices(
            env.dom_short_name,
            &ctor_str,
            &typed,
            env.scrut_orig_atbs,
            &env.st.atbs,
            env.captures,
            env.scrut_str,
            env.table,
        );
        let is_derived = |name: &str| derived.iter().any(|(d, _)| d == name);

        let arm_captures: Vec<TypeParam> = env
            .captures
            .iter()
            .filter(|c| !is_derived(&c.name.to_string()))
            .cloned()
            .collect();
        let arm_captures_raw: Vec<(Ident, TokenStream)> = env
            .raw_captures
            .iter()
            .filter(|(n, _)| !is_derived(&n.to_string()))
            .cloned()
            .collect();
        let arm_capture_let_canons: Vec<(Ident, TokenStream)> = env
            .capture_let_canons
            .iter()
            .filter(|(n, _)| !is_derived(&n.to_string()))
            .cloned()
            .collect();

        let mut restored_where: Vec<Oblig> = Vec::new();
        let mut arm_ambient: Vec<Amb> = Vec::new();
        let mut arm_cancall_amb: Vec<(Ident, TokenStream)> = Vec::new();
        for a in env.full_amb {
            if a.name == *env.scrut_param || is_derived(&a.name.to_string()) {
                continue;
            }
            let subst_bound = if a.bound.is_empty() {
                TokenStream::new()
            } else {
                let s1 = subst_param_with_indices(
                    &a.bound,
                    env.scrut_str,
                    &ctor_app,
                    Some(env.dom_intro),
                    &ctor_indices,
                );
                subst_idents(&s1, &derived)
            };
            arm_ambient.push(Amb {
                name: a.name.clone(),
                bound: subst_bound.clone(),
                canon: a.canon.clone(),
                is_let: a.is_let,
            });
            arm_cancall_amb.push((a.name.clone(), subst_bound.clone()));
            if !a.bound.is_empty()
                && (token_occurs(env.scrut_str, &a.bound) || !derived.is_empty())
            {
                let tr = translate_bound(&subst_bound, BoundMode::Canonical, Some(env.table));
                let cname = &a.name;
                restored_where.push(Oblig {
                    pred: quote! { #cname: #tr },
                });
            } else if let Some((_, sb)) = env.stripped_pairs.iter().find(|(n, _)| *n == a.name) {
                restored_where.extend(index_preds_for_bound(
                    sb,
                    &arm_captures_raw,
                    true,
                    env.current_dom,
                    env.table,
                ));
            }
        }
        let fields_raw: Vec<(Ident, TokenStream)> = typed
            .iter()
            .map(|(fname, raw_b)| (fname.clone(), raw_b.clone()))
            .collect();
        for ((fname, raw_b), (_, ab)) in typed.iter().zip(arm_fields.iter()) {
            arm_ambient.push(Amb {
                name: fname.clone(),
                bound: ab.clone(),
                canon: None,
                is_let: false,
            });
            arm_cancall_amb.push((fname.clone(), raw_b.clone()));
            restored_where.extend(index_preds_for_bound(
                raw_b,
                &arm_cancall_amb,
                true,
                env.current_dom,
                env.table,
            ));
            if has_interface(raw_b) {
                let scrut_canon = scrut_canonical_bound(env.st, Some(env.table));
                restored_where.push(Oblig {
                    pred: quote! { #ctor_app: #scrut_canon },
                });
            }
        }
        let mut ih_candidate_info: Vec<(
            Ident,
            TokenStream,
            TokenStream,
            Vec<TokenStream>,
            Vec<Oblig>,
        )> = Vec::new();
        let _ = &mut ih_candidate_info;
        if env.use_below_step {
            if let Some((bp, _)) = ih_params.first() {
                arm_ambient.push(Amb {
                    name: bp.clone(),
                    bound: TokenStream::new(),
                    canon: None,
                    is_let: false,
                });
            }
        } else {
            let mat_path = env.match_as_type_path;
            for ((ih, ib), ef) in ih_params.iter().zip(eval_fields.iter()) {
                let bound = if env.use_large_elim {
                    ib.clone()
                } else if !env.dom_indices.is_empty() {
                    let field_idxs: Vec<TokenStream> = env
                        .dom_indices
                        .iter()
                        .map(|idx| {
                            let iname = &idx.name;
                            quote! { #ef::#iname }
                        })
                        .collect();
                    quote! { InferType<Type: IsDefEq<#mat_path<#(#field_idxs),*>>> }
                } else if !env.mat_param_names.is_empty() {
                    let mp = env.mat_param_names;
                    quote! { InferType<Type: IsDefEq<#mat_path<#(#mp),*>>> }
                } else {
                    quote! { InferType<Type: IsDefEq<#mat_path>> }
                };
                arm_ambient.push(Amb {
                    name: ih.clone(),
                    bound,
                    canon: None,
                    is_let: false,
                });
            }
        }

        for wp in env.user_where {
            let p1 = subst_param_with_indices(
                wp,
                env.scrut_str,
                &ctor_app,
                Some(env.dom_intro),
                &ctor_indices,
            );
            let p2 = subst_idents(&p1, &derived);
            let p3 = translate_where_pred(&p2, BoundMode::Canonical, Some(env.table));
            restored_where.push(Oblig { pred: p3 });
        }
        let restored_where = dedup_obligs(restored_where);

        let input_assigns: Vec<(Ident, TokenStream)> = env
            .full_amb
            .iter()
            .map(|a| {
                if a.name == *env.scrut_param {
                    (a.name.clone(), ctor_app.clone())
                } else if let Some((_, expr)) =
                    derived.iter().find(|(d, _)| *d == a.name.to_string())
                {
                    (a.name.clone(), expr.clone())
                } else {
                    let n = &a.name;
                    (n.clone(), quote! { #n })
                }
            })
            .collect();

        let (ih_cancall_params, arm_body) = match &arm.body {
            Body::Impossible(_) => (Vec::new(), ArmBody::Impossible),
            other => {
                let arm_ret = {
                    let r1 = subst_param_with_indices(
                        env.ret_bound,
                        env.scrut_str,
                        &ctor_app,
                        Some(env.dom_intro),
                        &ctor_indices,
                    );
                    subst_idents(&r1, &derived)
                };
                let arm_ret_spec = parse_ret_spec(&arm_ret, env.table);
                let mut ret_idx_assigns: Vec<(Ident, TokenStream)> = Vec::new();
                if !env.ret_idx_items.is_empty() {
                    if let RetKind::Value(ainfo) = &arm_ret_spec.kind {
                        for (iname, _) in env.ret_idx_items {
                            let assoc = ret_idx_assoc(iname);
                            let Some(idx_entry) = ainfo.indices.iter().find(|i| i.name == *iname)
                            else {
                                return Err(Error::new(
                                    arm.span,
                                    format!(
                                        "du_t3::program!: arm return bound `{arm_ret}` is missing index `{iname}`"
                                    ),
                                ));
                            };
                            ret_idx_assigns.push((assoc, idx_entry.value.clone()));
                        }
                    } else {
                        return Err(Error::new(
                            arm.span,
                            "du_t3::program!: arm return bound must be a `Value` bound with matching indices",
                        ));
                    }
                }

                let mut arm_arg_idents: Vec<Ident> =
                    arm_captures.iter().map(|c| c.name.clone()).collect();
                arm_arg_idents.extend(typed.iter().map(|(n, _)| n.clone()));
                arm_arg_idents.extend(ih_params.iter().map(|(ih, _)| ih.clone()));
                match_ctx.hole_enclosing = carrier_in_path(
                    &match_ctx.mod_path,
                    &arm_struct_name,
                    env.lifetimes,
                    &arm_arg_idents,
                );
                if outer_ctx.rec.is_recursor_first() {
                    let rec_count = eval_fields.len();
                    if env.is_top_match {
                        if env.use_below_step {
                            let bp = ih_params
                                .first()
                                .map(|(id, _)| id.clone())
                                .unwrap_or_else(|| format_ident!("__Below"));
                            match_ctx.rec.entries = eval_fields
                                .iter()
                                .enumerate()
                                .map(|(rec_idx, ef)| DescentEntry {
                                    var: ef.clone(),
                                    root_param: bp.clone(),
                                    steps: vec![(rec_idx, rec_count)],
                                    destructured: false,
                                })
                                .collect();
                        } else {
                            match_ctx.rec.entries = eval_fields
                                .iter()
                                .zip(ih_params.iter())
                                .map(|(ef, (rp, _))| DescentEntry {
                                    var: ef.clone(),
                                    root_param: rp.clone(),
                                    steps: Vec::new(),
                                    destructured: false,
                                })
                                .collect();
                        }
                    } else {
                        let mut next_entries: Vec<DescentEntry> = outer_ctx
                            .rec
                            .entries
                            .iter()
                            .filter(|e| !arm_field_names.contains(&e.var.to_string()))
                            .map(|e| {
                                let mut cloned = e.clone();
                                if cloned.var == *env.scrut_param {
                                    cloned.destructured = true;
                                }
                                cloned
                            })
                            .collect();
                        if let Some(parent) = env.parent_descent {
                            for (rec_idx, ef) in eval_fields.iter().enumerate() {
                                let mut steps = parent.steps.clone();
                                steps.push((rec_idx, rec_count));
                                next_entries.push(DescentEntry {
                                    var: ef.clone(),
                                    root_param: parent.root_param.clone(),
                                    steps,
                                    destructured: false,
                                });
                            }
                        }
                        match_ctx.rec.entries = next_entries;
                    }
                }
                let mut ih_cancall_params: Vec<(Ident, TokenStream, TokenStream)> = Vec::new();
                let arm_has_hole = body_contains_hole(other);
                let mut extra_ih_obligs: Vec<Oblig> = Vec::new();
                match_ctx.eval_fields = eval_fields;
                let lowered =
                    lower_body(other, env.lifetimes, &arm_ambient, &arm_ret, match_ctx)?;
                let self_subj = quote! { Self };
                let mut cancalls = lowered.cancalls;
                let canon_expr = lower_cancall_expr(
                    &lowered.expr,
                    &self_subj,
                    true,
                    &arm_cancall_amb,
                    env.current_dom,
                    env.table,
                    &mut cancalls,
                );
                if !ih_candidate_info.is_empty() {
                    let mut check_ts = canon_expr.clone();
                    for cc in &cancalls {
                        check_ts.extend(cc.clone());
                    }
                    for (ih, cb, vb, ih_ccs, ih_obs) in ih_candidate_info {
                        if arm_has_hole || token_occurs(&ih.to_string(), &check_ts) {
                            ih_cancall_params.push((ih, cb, vb));
                            for cc in ih_ccs {
                                crate::analyze::cancall::push_unique_ts(&mut cancalls, cc);
                            }
                            extra_ih_obligs.extend(ih_obs);
                        }
                    }
                } else if arm_has_hole
                    && env.match_kind == MatchKind::Small
                    && !env.use_below_step
                {
                    for (ih, ib) in &ih_params {
                        ih_cancall_params.push((ih.clone(), ib.clone(), ib.clone()));
                    }
                }
                let mut all_obligs = lowered.obligs;
                all_obligs.extend(extra_ih_obligs);
                (
                    ih_cancall_params,
                    ArmBody::Compute {
                        rhs_span: arm.rhs_span,
                        expr: lowered.expr,
                        canon_expr,
                        cancalls,
                        obligs: dedup_obligs(all_obligs),
                        ret_idx_assigns,
                        arm_ret_spec,
                    },
                )
            }
        };

        arms.push(ArmSpec {
            span: arm.span,
            ctor_name,
            ctor_app,
            arm_struct_name,
            first_for_ctor,
            arm_captures,
            arm_captures_raw,
            arm_capture_let_canons,
            fields: arm_fields,
            fields_raw,
            matcher_fields,
            ih_params,
            ih_cancall_params,
            input_assigns,
            restored_where,
            body: arm_body,
        });
    }

    Ok(arms)
}
