//! Lowering for `_block_k` (`Block` + `Block__CanCall` carrying `let`
//! associated types and supertrait computation) and `_struct_k` (whole-body
//! and inline struct-literal carriers).

use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::cancall::{lower_cancall_expr, push_unique_ts};
use crate::analyze::recursion::{collect_needed_root_params, rewrite_structural_self_calls};
use crate::analyze::{
    BoundMode, Oblig, canonical_from_bound, capture_closure, capture_lifetimes, dedup_obligs,
    has_of_type_conjunct, has_value_conjunct, recognize_inline_struct_lit, rewrite_let_assoc,
    scan_body, scan_struct_lit, subst_idents, translate_bound,
};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::ir::{BlockSpec, CarrierSpec, ChildMod, LetBinding, Telescope};
use crate::lower::body::{LoweredExpr, lower_body};
use crate::lower::holes::{body_contains_hole, carrier_in_path, contains_hole, rewrite_holes};
use crate::lower::ret::{index_preds_for_bound, parse_ret_spec, ret_canon_bound_for_cancall};
use crate::lower::{Amb, LowerCtx};
use crate::parse::parse_lit_items;
use crate::syntax::{Body, Let, LifetimeParam, LitItem, StructLit};
use crate::tokens::{GroupMode, Step, app, first_span, path_ts, rewrite_groups, single_ident};

/// Filter `ambient` to entries selected by `capture_closure`, preserving `Amb` metadata.
fn filter_ambient(selected: &[(Ident, TokenStream)], ambient: &[Amb]) -> Vec<Amb> {
    ambient
        .iter()
        .filter(|a| selected.iter().any(|(n, _)| *n == a.name))
        .cloned()
        .collect()
}

/// Build the canonical associated-type bound for a `let Name: Bound` item on
/// `Block__CanCall<Caps...>`.
fn let_assoc_canon_bound(
    name: &Ident,
    bound: &TokenStream,
    cc_ref: &TokenStream,
    table: &crate::ir::DomainIndexTable,
) -> TokenStream {
    if !has_value_conjunct(bound) && has_of_type_conjunct(bound) {
        let mut out = Vec::new();
        for c in crate::tokens::split_top_level(bound, '+') {
            if single_ident(&c)
                .is_some_and(|id| id == names::NORMALIZES || id == names::HAS_EVAL)
            {
                continue;
            }
            out.push(c);
        }
        quote! { #(#out)+* + HasEval<__NF = <Self as #cc_ref>::#name> }
    } else {
        translate_bound(bound, BoundMode::Canonical, Some(table))
    }
}

/// Whether `ts` already has a canonical outer head (`__LocalEval`, `Eval<...>`,
/// bare ident, `<Self as ...>::...`, or `...::Data<...>`).
fn is_already_canon_head(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    if toks.is_empty() {
        return true;
    }
    if matches!(toks.first(), Some(TokenTree::Punct(p)) if p.as_char() == '<')
        && matches!(toks.get(1), Some(TokenTree::Ident(id)) if id == "Self")
    {
        return true;
    }
    if let Some((segs, consumed)) = crate::tokens::leading_path(&toks) {
        let Some(last) = segs.last() else {
            return false;
        };
        let s = last.to_string();
        if s == "Eval" || s.ends_with(names::LOCAL_EVAL_SUFFIX) || s == "Data" {
            return true;
        }
        if consumed == toks.len() {
            return true;
        }
    }
    false
}

/// Scan `ts` for the maximum rigid dependency layer among earlier `let`s
/// (recursing into delimited groups and skipping identifiers immediately
/// preceded by `::`).
fn max_let_dep_level(ts: &TokenStream, dep_levels: &[(String, Option<usize>)]) -> Option<usize> {
    if dep_levels.is_empty() {
        return None;
    }
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut best: Option<usize> = None;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Ident(id) => {
                let prev_cc = i >= 2
                    && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
                let followed_by_eq = matches!(
                    toks.get(i + 1),
                    Some(TokenTree::Punct(p)) if p.as_char() == '='
                );
                if !prev_cc && !followed_by_eq {
                    let s = id.to_string();
                    if let Some((_, Some(lvl))) = dep_levels.iter().rev().find(|(k, _)| *k == s) {
                        best = Some(best.map_or(*lvl, |b| b.max(*lvl)));
                    }
                }
            }
            TokenTree::Group(g) => {
                if let Some(lvl) = max_let_dep_level(&g.stream(), dep_levels) {
                    best = Some(best.map_or(lvl, |b| b.max(lvl)));
                }
            }
            _ => {}
        }
    }
    best
}

/// Insert or overwrite `(key, val)` in an association list so shadowed `let`
/// bindings always resolve to their latest definition.
fn upsert_map<V>(map: &mut Vec<(String, V)>, key: String, val: V) {
    if let Some((_, slot)) = map.iter_mut().find(|(k, _)| *k == key) {
        *slot = val;
    } else {
        map.push((key, val));
    }
}

/// Substitute `let` identifiers inside a `let` type bound (skipping associated
/// type labels `Idx = ...` and path tails `...::Id`).
fn subst_let_bound(ts: &TokenStream, map: &[(String, TokenStream)]) -> TokenStream {
    if map.is_empty() {
        return ts.clone();
    }
    let mut step = |toks: &[TokenTree], i: usize| {
        let prev_cc = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        let followed_by_eq = matches!(
            toks.get(i + 1),
            Some(TokenTree::Punct(p)) if p.as_char() == '='
        );
        let followed_by_single_colon = matches!(
            toks.get(i + 1),
            Some(TokenTree::Punct(p)) if p.as_char() == ':'
        ) && !matches!(
            toks.get(i + 2),
            Some(TokenTree::Punct(p)) if p.as_char() == ':'
        );
        match &toks[i] {
            TokenTree::Ident(id) if !prev_cc && !followed_by_eq && !followed_by_single_colon => map
                .iter()
                .find(|(k, _)| *k == id.to_string())
                .map(|(_, repl)| Step::one(repl.clone().into_iter().collect())),
            _ => None,
        }
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
}

/// Substitute earlier `let` projections throughout a structured `Body`.
fn subst_body_idents(b: &Body, map: &[(String, TokenStream)]) -> Body {
    if map.is_empty() {
        return b.clone();
    }
    match b {
        Body::Expr(e) => Body::Expr(subst_idents(e, map)),
        Body::Match(m) => Body::Match(crate::syntax::Match {
            span: m.span,
            scrut: subst_idents(&m.scrut, map),
            ty: m.ty.as_ref().map(|t| subst_idents(t, map)),
            arms: m
                .arms
                .iter()
                .map(|a| crate::syntax::Arm {
                    span: a.span,
                    rhs_span: a.rhs_span,
                    ctor: a.ctor.clone(),
                    args: a.args.clone(),
                    body: subst_body_idents(&a.body, map),
                })
                .collect(),
        }),
        Body::Lets(lets, tail) => Body::Lets(
            lets.iter()
                .map(|l| Let {
                    span: l.span,
                    name: l.name.clone(),
                    bound: subst_idents(&l.bound, map),
                    rhs: subst_idents(&l.rhs, map),
                    rhs_body: l.rhs_body.as_ref().map(|rb| Box::new(subst_body_idents(rb, map))),
                })
                .collect(),
            Box::new(subst_body_idents(tail, map)),
        ),
        Body::StructLit(sl) => {
            let mut sl = sl.clone();
            sl.targs = sl.targs.iter().map(|t| subst_idents(t, map)).collect();
            sl.items = sl
                .items
                .into_iter()
                .map(|item| match item {
                    LitItem::Type {
                        name,
                        generics,
                        rhs,
                        where_clause,
                    } => LitItem::Type {
                        name,
                        generics,
                        rhs: subst_idents(&rhs, map),
                        where_clause: subst_idents(&where_clause, map),
                    },
                    other => other,
                })
                .collect();
            Body::StructLit(sl)
        }
        Body::Impossible(sp) => Body::Impossible(*sp),
    }
}

/// Lower a `let` compute block into ONE `_block_k` child module (`Block` +
/// topological-frontier `_Let_d` supertraits + `Block__CanCall` + `Block__LocalEval`).
pub(crate) fn lower_block(
    lets: &[Let],
    tail: &Body,
    lifetimes: &[LifetimeParam],
    ambient: &[Amb],
    ret: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let amb_pairs = Amb::as_pairs(ambient);
    let mut scan = TokenStream::new();
    for l in lets {
        let b = &l.bound;
        let r = match &l.rhs_body {
            Some(rb) => scan_body(rb),
            None => l.rhs.clone(),
        };
        scan.extend(quote! { #b #r });
    }
    scan.extend(scan_body(tail));
    scan.extend(ret.clone());
    scan.extend(collect_needed_root_params(&scan, &ctx.self_call, &ctx.rec));

    let has_hole = lets
        .iter()
        .any(|l| contains_hole(&l.rhs) || l.rhs_body.as_deref().is_some_and(body_contains_hole))
        || body_contains_hole(tail);
    let (caps_amb, cap_lifetimes) = if has_hole {
        (ambient.to_vec(), lifetimes.to_vec())
    } else {
        let caps_pairs = capture_closure(&scan, &amb_pairs);
        let cap_lifetimes = capture_lifetimes(&scan, &caps_pairs, lifetimes);
        (filter_ambient(&caps_pairs, ambient), cap_lifetimes)
    };
    let caps_pairs = Amb::as_pairs(&caps_amb);

    let mod_name = ctx.next_block();
    let mut cap_names: Vec<TokenStream> = life_names(&cap_lifetimes);
    cap_names.extend(caps_amb.iter().map(|a| {
        let n = &a.name;
        quote! { #n }
    }));
    let cc_ref = app(quote! { Block__CanCall }, &cap_names);

    let mut block_ctx = ctx.child(mod_name.clone());
    let cap_idents: Vec<Ident> = caps_amb.iter().map(|a| a.name.clone()).collect();
    let block_struct_ident = Ident::new("Block", Span::call_site());
    block_ctx.hole_enclosing = carrier_in_path(
        &block_ctx.mod_path,
        &block_struct_ident,
        &cap_lifetimes,
        &cap_idents,
    );

    let self_subj = quote! { Self };
    let current_dom = block_ctx.self_call.dom.clone();

    let mut let_ambient: Vec<Amb> = caps_amb.clone();
    let mut let_proj_map: Vec<(String, TokenStream)> = Vec::new();
    let mut let_raw_rhs_map: Vec<(String, TokenStream)> = Vec::new();
    let mut let_dep_levels: Vec<(String, Option<usize>)> = Vec::new();
    let mut used_names_per_layer: Vec<Vec<String>> = Vec::new();
    let mut let_bindings: Vec<LetBinding> = Vec::with_capacity(lets.len());
    let mut tail_supertraits: Vec<TokenStream> = Vec::new();
    let mut extra_obligs: Vec<Oblig> = Vec::new();

    for l in lets {
        let structs_before = block_ctx.struct_counter.get();
        let matches_before = block_ctx.match_counter.get();
        let lowered = if let Some(rb) = &l.rhs_body {
            let subst_rb = subst_body_idents(rb, &let_proj_map);
            lower_body(&subst_rb, &cap_lifetimes, &let_ambient, &l.bound, &mut block_ctx)?
        } else {
            let rhs_lit = crate::lower::body::rewrite_literal_suffixes(&l.rhs);
            rewrite_inline_struct_lits(&rhs_lit, &cap_lifetimes, &let_ambient, &mut block_ctx)?
        };
        let created_struct_lit = block_ctx.struct_counter.get() > structs_before
            || block_ctx.match_counter.get() > matches_before;
        let let_amb_pairs = Amb::as_pairs(&let_ambient);
        let rhs = rewrite_holes(&lowered.expr, &cap_lifetimes, &let_amb_pairs, &mut block_ctx)?;
        let (rhs, rec_obs) = rewrite_structural_self_calls(
            &rhs,
            &block_ctx.self_call,
            &block_ctx.rec,
            block_ctx.domain_table,
        );
        extra_obligs.extend(rec_obs);

        let mut dep = max_let_dep_level(&rhs, &let_dep_levels);
        if let Some(bd) = max_let_dep_level(&l.bound, &let_dep_levels) {
            dep = Some(dep.map_or(bd, |d| d.max(bd)));
        }
        for c in &lowered.cancalls {
            if let Some(cd) = max_let_dep_level(c, &let_dep_levels) {
                dep = Some(dep.map_or(cd, |d| d.max(cd)));
            }
        }

        let mut let_supers: Vec<TokenStream> = Vec::new();
        for c in &lowered.cancalls {
            let cs = subst_idents(c, &let_proj_map);
            push_unique_ts(&mut let_supers, cs);
        }
        extra_obligs.extend(lowered.obligs);

        let rhs_subst = subst_idents(&rhs, &let_proj_map);
        let canon_rhs_raw = lower_cancall_expr(
            &rhs_subst,
            &self_subj,
            true,
            &caps_pairs,
            current_dom.as_ref(),
            block_ctx.domain_table,
            &mut let_supers,
        );
        let canon_rhs = if (has_value_conjunct(&l.bound) || has_of_type_conjunct(&l.bound))
            && !is_already_canon_head(&canon_rhs_raw)
        {
            quote! { Eval<#canon_rhs_raw> }
        } else {
            canon_rhs_raw
        };

        let bound_subst = subst_let_bound(&l.bound, &let_raw_rhs_map);
        let value_bound_spec = if has_value_conjunct(&bound_subst) {
            let rs = parse_ret_spec(&bound_subst, block_ctx.domain_table);
            if matches!(rs.kind, crate::ir::RetKind::Value(_)) {
                let dummy_proj = quote! { Self };
                Some(ret_canon_bound_for_cancall(
                    &rs,
                    &dummy_proj,
                    &caps_pairs,
                    current_dom.as_ref(),
                    block_ctx.domain_table,
                    &mut let_supers,
                ))
            } else {
                None
            }
        } else {
            None
        };

        let is_rigid_step = !let_supers.is_empty() || created_struct_lit;
        let (layer, step_ref_opt) = if is_rigid_step {
            let mut lvl = dep.map_or(0, |d| d + 1);
            let lname_str = l.name.to_string();
            while used_names_per_layer
                .get(lvl)
                .is_some_and(|names| names.contains(&lname_str))
            {
                lvl += 1;
            }
            if used_names_per_layer.len() <= lvl {
                used_names_per_layer.resize_with(lvl + 1, Vec::new);
            }
            used_names_per_layer[lvl].push(lname_str);
            let step_id = quote::format_ident!("_Let_{lvl}");
            let step_ref = app(quote! { #step_id }, &cap_names);
            (Some(lvl), Some(step_ref))
        } else {
            (None, None)
        };

        let canon_bound = if let Some(vb) = value_bound_spec {
            vb
        } else {
            let bound_owner = step_ref_opt.as_ref().unwrap_or(&cc_ref);
            let_assoc_canon_bound(&l.name, &bound_subst, bound_owner, block_ctx.domain_table)
        };

        let proj_expr = if let Some(step_ref) = &step_ref_opt {
            let lname = &l.name;
            quote! { <Self as #step_ref>::#lname }
        } else {
            canon_rhs.clone()
        };

        let raw_rhs_transparent = subst_idents(&rhs, &let_raw_rhs_map);

        let_bindings.push(LetBinding {
            span: l.span,
            name: l.name.clone(),
            layer,
            supertraits: let_supers,
            canon_bound,
            canon_rhs,
        });

        let lname_key = l.name.to_string();
        upsert_map(&mut let_proj_map, lname_key.clone(), proj_expr);
        upsert_map(&mut let_raw_rhs_map, lname_key.clone(), raw_rhs_transparent);
        let_dep_levels.push((lname_key, layer.or(dep)));
        let canon = canonical_from_bound(&l.bound, Some(block_ctx.domain_table));
        let_ambient.push(Amb {
            name: l.name.clone(),
            bound: l.bound.clone(),
            canon,
            is_let: true,
        });
        block_ctx.rec.entries.retain(|e| e.var != l.name);
    }

    let tail_lowered = lower_body(tail, &cap_lifetimes, &let_ambient, ret, &mut block_ctx)?;
    for c in &tail_lowered.cancalls {
        let cs = subst_idents(c, &let_proj_map);
        push_unique_ts(&mut tail_supertraits, cs);
    }
    extra_obligs.extend(tail_lowered.obligs);

    let tail_subst = subst_idents(&tail_lowered.expr, &let_proj_map);
    let tail_canon_raw = lower_cancall_expr(
        &tail_subst,
        &self_subj,
        true,
        &caps_pairs,
        current_dom.as_ref(),
        block_ctx.domain_table,
        &mut tail_supertraits,
    );

    let block_span = lets
        .first()
        .map_or_else(Span::call_site, |l| l.span);
    let tail_span = first_span(&tail_lowered.expr).unwrap_or(block_span);

    let ret_subst = subst_idents(ret, &let_proj_map);
    let ret_spec = parse_ret_spec(&ret_subst, block_ctx.domain_table);
    let tail_canon_expr = if matches!(
        ret_spec.kind,
        crate::ir::RetKind::Value(_) | crate::ir::RetKind::OfType(_)
    ) && !is_already_canon_head(&tail_canon_raw)
    {
        quote! { Eval<#tail_canon_raw> }
    } else {
        tail_canon_raw
    };
    let out_id = Ident::new(names::BLOCK_OUT_ASSOC, block_span);
    let out_self_proj = quote! { <Self as #cc_ref>::#out_id };
    let ret_canon_bound = ret_canon_bound_for_cancall(
        &ret_spec,
        &out_self_proj,
        &caps_pairs,
        current_dom.as_ref(),
        block_ctx.domain_table,
        &mut tail_supertraits,
    );

    let spec = BlockSpec {
        mod_name: mod_name.clone(),
        span: block_span,
        captures: Telescope::from_pairs(cap_lifetimes, &caps_pairs),
        supertraits: tail_supertraits,
        extra_obligs: dedup_obligs(extra_obligs),
        lets: let_bindings,
        tail_canon_expr,
        tail_span,
        ret_spec,
        ret_canon_bound,
        current_dom,
        child_mods: block_ctx.child_mods,
    };
    ctx.child_mods.push(ChildMod::Block(Box::new(spec)));

    let expr = app(quote! { #mod_name::Block }, &cap_names);
    Ok(LoweredExpr {
        expr,
        cancalls: Vec::new(),
        obligs: Vec::new(),
    })
}

/// Lower a struct literal into a `_struct_k` carrier module and return
/// `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>` plus bubbled `__CanCall`s.
pub(crate) fn lower_struct_lit(
    sl: &StructLit,
    lifetimes: &[LifetimeParam],
    ambient: &[Amb],
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let mod_name = ctx.next_struct();
    let amb_pairs = Amb::as_pairs(ambient);
    let has_hole = sl.targs.iter().any(contains_hole)
        || sl
            .items
            .iter()
            .any(|i| matches!(i, LitItem::Type { rhs, .. } if contains_hole(rhs)));
    let (caps_amb, cap_lifetimes) = if has_hole {
        (ambient.to_vec(), lifetimes.to_vec())
    } else {
        let mut scan = scan_struct_lit(sl);
        scan.extend(collect_needed_root_params(&scan, &ctx.self_call, &ctx.rec));
        let caps_pairs = capture_closure(&scan, &amb_pairs);
        let cap_lifetimes = capture_lifetimes(&scan, &caps_pairs, lifetimes);
        (filter_ambient(&caps_pairs, ambient), cap_lifetimes)
    };
    let caps_pairs = Amb::as_pairs(&caps_amb);

    let self_subj = quote! { Self };
    let eval_subj = quote! { Dtt::Evaluator };
    let current_dom = ctx.self_call.dom.clone();

    let targs_has_hole = sl.targs.iter().any(contains_hole);
    let mut targs: Vec<TokenStream> = Vec::with_capacity(sl.targs.len());
    let mut lit_obligs: Vec<Oblig> = Vec::new();
    let mut lit_cancalls: Vec<TokenStream> = Vec::new();
    for targ in &sl.targs {
        let (targ, rec_obs) =
            rewrite_structural_self_calls(targ, &ctx.self_call, &ctx.rec, ctx.domain_table);
        lit_obligs.extend(rec_obs);
        let _ = lower_cancall_expr(
            &targ,
            &self_subj,
            true,
            &amb_pairs,
            current_dom.as_ref(),
            ctx.domain_table,
            &mut lit_cancalls,
        );
        targs.push(rewrite_holes(&targ, lifetimes, &amb_pairs, ctx)?);
    }

    let mut struct_ctx = ctx.child(mod_name.clone());
    if !targs_has_hole {
        let cap_idents: Vec<Ident> = caps_amb.iter().map(|a| a.name.clone()).collect();
        let carrier_ident = Ident::new("Carrier", Span::call_site());
        struct_ctx.hole_enclosing = carrier_in_path(
            &struct_ctx.mod_path,
            &carrier_ident,
            &cap_lifetimes,
            &cap_idents,
        );
    }

    let let_assoc_map: Vec<(String, TokenStream)> = caps_amb
        .iter()
        .filter(|a| a.is_let)
        .filter_map(|a| a.canon.as_ref().map(|c| (a.name.to_string(), c.clone())))
        .collect();

    let mut items: Vec<LitItem> = Vec::with_capacity(sl.items.len());
    let mut iface_obligs: Vec<Oblig> = Vec::new();
    for item in &sl.items {
        match item {
            LitItem::Type {
                name,
                generics,
                rhs,
                where_clause,
            } => {
                let lowered =
                    rewrite_inline_struct_lits(rhs, &cap_lifetimes, ambient, &mut struct_ctx)?;
                let rhs = rewrite_holes(&lowered.expr, &cap_lifetimes, &amb_pairs, &mut struct_ctx)?;
                let (rhs, rec_obs) = rewrite_structural_self_calls(
                    &rhs,
                    &struct_ctx.self_call,
                    &struct_ctx.rec,
                    struct_ctx.domain_table,
                );
                let rhs = rewrite_let_assoc(&rhs, &let_assoc_map);

                let mut rhs_eval_ccs = Vec::new();
                let _ = lower_cancall_expr(
                    &rhs,
                    &eval_subj,
                    true,
                    &caps_pairs,
                    current_dom.as_ref(),
                    struct_ctx.domain_table,
                    &mut rhs_eval_ccs,
                );
                for cc in rhs_eval_ccs {
                    iface_obligs.push(Oblig {
                        pred: quote! { Dtt::Evaluator: #cc },
                    });
                }
                let _ = lower_cancall_expr(
                    &rhs,
                    &self_subj,
                    true,
                    &amb_pairs,
                    current_dom.as_ref(),
                    struct_ctx.domain_table,
                    &mut lit_cancalls,
                );
                for cc in &lowered.cancalls {
                    push_unique_ts(&mut lit_cancalls, cc.clone());
                }

                iface_obligs.extend(lowered.obligs.iter().cloned());
                iface_obligs.extend(rec_obs.iter().cloned());
                lit_obligs.extend(lowered.obligs);
                lit_obligs.extend(rec_obs);
                items.push(LitItem::Type {
                    name: name.clone(),
                    generics: generics.clone(),
                    rhs,
                    where_clause: where_clause.clone(),
                });
            }
            LitItem::Const { name, ty, rhs } => {
                let lowered =
                    rewrite_inline_struct_lits(rhs, &cap_lifetimes, ambient, &mut struct_ctx)?;
                let (rhs, rec_obs) = rewrite_structural_self_calls(
                    &lowered.expr,
                    &struct_ctx.self_call,
                    &struct_ctx.rec,
                    struct_ctx.domain_table,
                );
                let rhs = rewrite_let_assoc(&rhs, &let_assoc_map);
                for cc in &lowered.cancalls {
                    push_unique_ts(&mut lit_cancalls, cc.clone());
                }
                iface_obligs.extend(lowered.obligs.iter().cloned());
                iface_obligs.extend(rec_obs.iter().cloned());
                lit_obligs.extend(lowered.obligs);
                lit_obligs.extend(rec_obs);
                items.push(LitItem::Const {
                    name: name.clone(),
                    ty: ty.clone(),
                    rhs,
                });
            }
            LitItem::Fn { name, sig, body } => {
                let sig = rewrite_let_assoc(sig, &let_assoc_map);
                let (body, rec_obs) = rewrite_structural_self_calls(
                    body,
                    &struct_ctx.self_call,
                    &struct_ctx.rec,
                    struct_ctx.domain_table,
                );
                let body = rewrite_let_assoc(&body, &let_assoc_map);
                iface_obligs.extend(rec_obs.iter().cloned());
                lit_obligs.extend(rec_obs);
                items.push(LitItem::Fn {
                    name: name.clone(),
                    sig,
                    body,
                });
            }
        }
    }

    let mut capture_let_canons: Vec<(Ident, TokenStream)> = Vec::new();
    for a in &caps_amb {
        if a.is_let {
            if let Some(c) = &a.canon {
                capture_let_canons.push((a.name.clone(), c.clone()));
            }
        }
        iface_obligs.extend(index_preds_for_bound(
            &a.bound,
            &caps_pairs,
            false,
            current_dom.as_ref(),
            struct_ctx.domain_table,
        ));
    }
    let iface_obligs = dedup_obligs(iface_obligs);

    let translated_caps: Vec<(Ident, TokenStream)> = caps_amb
        .iter()
        .map(|a| {
            (
                a.name.clone(),
                translate_bound(&a.bound, BoundMode::Canonical, Some(struct_ctx.domain_table)),
            )
        })
        .collect();

    let mut cap_names: Vec<TokenStream> = life_names(&cap_lifetimes);
    cap_names.extend(caps_amb.iter().map(|a| {
        let n = &a.name;
        quote! { #n }
    }));
    let dom_path = path_ts(&sl.dom);
    let dom_str = sl
        .dom
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join("::");
    let carrier = app(quote! { #mod_name::Carrier }, &cap_names);
    let mut data_args: Vec<TokenStream> = targs.clone();
    data_args.push(carrier);
    let data = app(quote! { #dom_path::Data }, &data_args);

    let spec = CarrierSpec {
        mod_name,
        span: sl.span,
        dom_path,
        dom_str,
        targs,
        captures: Telescope::from_pairs(cap_lifetimes, &translated_caps),
        capture_let_canons,
        iface_obligs,
        items,
        child_mods: struct_ctx.child_mods,
    };
    ctx.child_mods.push(ChildMod::Carrier(Box::new(spec)));

    Ok(LoweredExpr {
        expr: data,
        cancalls: lit_cancalls,
        obligs: dedup_obligs(lit_obligs),
    })
}

/// Rewrite every inline struct literal `Dom::Value<TArgs...> { items }` inside
/// `ts` into its lowered `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`
/// expression, minting `_struct_k` child modules along the way.
pub(crate) fn rewrite_inline_struct_lits(
    ts: &TokenStream,
    lifetimes: &[LifetimeParam],
    ambient: &[Amb],
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let mut obligs: Vec<Oblig> = Vec::new();
    let mut cancalls: Vec<TokenStream> = Vec::new();
    let mut err: Option<Error> = None;

    let mut step = |toks: &[TokenTree], i: usize| -> Option<Step> {
        if err.is_some() {
            return None;
        }
        let rec = recognize_inline_struct_lit(toks, i)?;
        let items = match parse_lit_items(rec.items) {
            Ok(it) => it,
            Err(e) => {
                err = Some(e);
                return None;
            }
        };
        let sl = StructLit {
            dom: rec.dom,
            targs: rec.targs,
            items,
            span: rec.span,
        };
        match lower_struct_lit(&sl, lifetimes, ambient, ctx) {
            Ok(lowered) => {
                for cc in lowered.cancalls {
                    push_unique_ts(&mut cancalls, cc);
                }
                obligs.extend(lowered.obligs);
                Some(Step::verbatim(
                    rec.end - i,
                    lowered.expr.into_iter().collect(),
                ))
            }
            Err(e) => {
                err = Some(e);
                None
            }
        }
    };

    let expr = rewrite_groups(ts, GroupMode::All, &mut step);
    if let Some(e) = err {
        return Err(e);
    }
    Ok(LoweredExpr {
        expr,
        cancalls,
        obligs: dedup_obligs(obligs),
    })
}
