//! Lowering for `_block_k` (`let` compute blocks) and `_struct_k`
//! (whole-body and inline struct-literal carriers).

use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::{
    Oblig, capture_closure, capture_lifetimes, collect_calls, dedup_obligs,
    recognize_inline_struct_lit, rewrite_scope, scan_body, scan_struct_lit, subst_lets,
};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::ir::{BlockSpec, CarrierSpec, ChildMod, LetBinding, Telescope};
use crate::lower::LowerCtx;
use crate::lower::body::{LoweredExpr, lower_body};
use crate::lower::holes::{body_contains_hole, carrier_in_path, contains_hole, rewrite_holes};
use crate::parse::parse_lit_items;
use crate::syntax::{Body, Let, LifetimeParam, LitItem, StructLit};
use crate::tokens::{GroupMode, Step, app, first_span, path_ts, rewrite_groups};

/// Lower a `let` compute block into a `_block_k` child module whose result
/// tail may be an expression, a `match`, a struct literal, or a nested block.
pub(crate) fn lower_block(
    lets: &[Let],
    tail: &Body,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ret: &TokenStream,
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let mut scan = TokenStream::new();
    for l in lets {
        let b = &l.bound;
        let r = &l.rhs;
        scan.extend(quote! { #b #r });
    }
    scan.extend(scan_body(tail));
    scan.extend(ret.clone());

    let has_hole = lets.iter().any(|l| contains_hole(&l.rhs)) || body_contains_hole(tail);
    let (caps, cap_lifetimes) = if has_hole {
        (ambient.to_vec(), lifetimes.to_vec())
    } else {
        let caps = capture_closure(&scan, ambient);
        let cap_lifetimes = capture_lifetimes(&scan, &caps, lifetimes);
        (caps, cap_lifetimes)
    };
    let let_names: Vec<Ident> = lets.iter().map(|l| l.name.clone()).collect();

    let mod_name = ctx.next_block();
    let mut block_ctx = ctx.child(mod_name.clone());
    let cap_idents: Vec<Ident> = caps.iter().map(|(n, _)| n.clone()).collect();
    let local_cap_ident = Ident::new("LocalCapture", Span::call_site());
    block_ctx.hole_enclosing = carrier_in_path(
        &block_ctx.mod_path,
        &local_cap_ident,
        &cap_lifetimes,
        &cap_idents,
    );
    block_ctx.hole_enclosing_obligs = Vec::new();
    let mut let_ambient: Vec<(Ident, TokenStream)> = caps.clone();
    let mut obligs: Vec<Oblig> = Vec::new();
    let mut lets_sub: Vec<Let> = Vec::new();
    let mut inline_obligs: Vec<Oblig> = Vec::new();
    for l in lets {
        let lowered =
            rewrite_inline_struct_lits(&l.rhs, &cap_lifetimes, &let_ambient, &mut block_ctx)?;
        let rhs = rewrite_holes(&lowered.expr, &cap_lifetimes, &let_ambient, &mut block_ctx)?;
        let rhs_sub = subst_lets(&rhs, &lets_sub);
        obligs.extend(block_ctx.recursion.instantiate(&rhs_sub));
        obligs.extend(collect_calls(&rhs_sub, ambient));
        lets_sub.push(Let {
            span: l.span,
            name: l.name.clone(),
            bound: l.bound.clone(),
            rhs,
        });
        let_ambient.push((l.name.clone(), l.bound.clone()));
        inline_obligs.extend(lowered.obligs);
    }
    for ob in inline_obligs {
        obligs.push(Oblig {
            pred: subst_lets(&ob.pred, &lets_sub),
        });
    }

    let tail_lowered = lower_body(tail, &cap_lifetimes, &let_ambient, ret, &mut block_ctx)?;
    let tail_expr = rewrite_scope(&tail_lowered.expr, &let_names);
    for ob in tail_lowered.obligs {
        obligs.push(Oblig {
            pred: subst_lets(&ob.pred, &lets_sub),
        });
    }
    let obligs = dedup_obligs(obligs);

    let let_bindings: Vec<LetBinding> = lets_sub
        .iter()
        .enumerate()
        .map(|(i, l)| LetBinding {
            span: l.span,
            name: l.name.clone(),
            bound: rewrite_scope(&l.bound, &let_names[..i]),
            rhs: rewrite_scope(&l.rhs, &let_names[..i]),
        })
        .collect();

    let ret_rw = rewrite_scope(ret, &let_names);
    let block_span = lets
        .first()
        .map_or_else(|| first_span(&tail_expr).unwrap_or_else(Span::call_site), |l| l.span);
    let tail_span = first_span(&tail_expr).unwrap_or(block_span);

    let spec = BlockSpec {
        mod_name: mod_name.clone(),
        span: block_span,
        captures: Telescope::from_pairs(cap_lifetimes.clone(), &caps),
        lets: let_bindings,
        tail_expr,
        tail_span,
        ret: ret_rw,
        obligs,
        child_mods: block_ctx.child_mods,
    };
    ctx.child_mods.push(ChildMod::Block(Box::new(spec)));

    let mut cap_names: Vec<TokenStream> = life_names(&cap_lifetimes);
    cap_names.extend(caps.iter().map(|(n, _)| quote! { #n }));
    let local_capture = app(quote! { #mod_name::LocalCapture }, &cap_names);
    let compute_ref = app(quote! { #mod_name::ComputeBlock }, &cap_names);
    let return_ident = Ident::new(names::BLOCK_RETURN, Span::call_site());
    let expr = quote! { <#local_capture as #compute_ref>::#return_ident };
    let oblig = Oblig {
        pred: quote! { #local_capture: #compute_ref },
    };
    Ok(LoweredExpr {
        expr,
        obligs: vec![oblig],
    })
}

/// Lower a struct literal into a `_struct_k` carrier module and return
/// `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>` plus obligations.
pub(crate) fn lower_struct_lit(
    sl: &StructLit,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let mod_name = ctx.next_struct();
    let has_hole = sl.targs.iter().any(contains_hole)
        || sl
            .items
            .iter()
            .any(|i| matches!(i, LitItem::Type { rhs, .. } if contains_hole(rhs)));
    let (caps, cap_lifetimes) = if has_hole {
        (ambient.to_vec(), lifetimes.to_vec())
    } else {
        let scan = scan_struct_lit(sl);
        let caps = capture_closure(&scan, ambient);
        let cap_lifetimes = capture_lifetimes(&scan, &caps, lifetimes);
        (caps, cap_lifetimes)
    };

    let targs_has_hole = sl.targs.iter().any(contains_hole);
    let mut targs: Vec<TokenStream> = Vec::with_capacity(sl.targs.len());
    for targ in &sl.targs {
        targs.push(rewrite_holes(targ, lifetimes, ambient, ctx)?);
    }
    let mut struct_ctx = ctx.child(mod_name.clone());
    if !targs_has_hole {
        let cap_idents: Vec<Ident> = caps.iter().map(|(n, _)| n.clone()).collect();
        let carrier_ident = Ident::new("Carrier", sl.span);
        let mut targs_obligs = Vec::new();
        for targ in &targs {
            targs_obligs.extend(collect_calls(targ, &caps));
        }
        struct_ctx.hole_enclosing = carrier_in_path(
            &struct_ctx.mod_path,
            &carrier_ident,
            &cap_lifetimes,
            &cap_idents,
        );
        struct_ctx.hole_enclosing_obligs = dedup_obligs(targs_obligs);
    }
    let mut rhs_obligs: Vec<Oblig> = Vec::new();
    let mut items: Vec<LitItem> = Vec::new();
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
                let rhs = rewrite_holes(&lowered.expr, &cap_lifetimes, ambient, &mut struct_ctx)?;
                rhs_obligs.extend(lowered.obligs);
                rhs_obligs.extend(struct_ctx.recursion.instantiate(&rhs));
                rhs_obligs.extend(collect_calls(&rhs, ambient));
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
                let rhs = lowered.expr;
                rhs_obligs.extend(lowered.obligs);
                rhs_obligs.extend(struct_ctx.recursion.instantiate(&rhs));
                rhs_obligs.extend(collect_calls(&rhs, ambient));
                items.push(LitItem::Const {
                    name: name.clone(),
                    ty: ty.clone(),
                    rhs,
                });
            }
            LitItem::Fn { body, .. } => {
                rhs_obligs.extend(struct_ctx.recursion.instantiate(body));
                rhs_obligs.extend(collect_calls(body, ambient));
                items.push(item.clone());
            }
        }
    }
    let rhs_obligs = dedup_obligs(rhs_obligs);

    let mut cap_names: Vec<TokenStream> = life_names(&cap_lifetimes);
    cap_names.extend(caps.iter().map(|(n, _)| quote! { #n }));
    let dom_path = path_ts(&sl.dom);
    let dom_str = sl
        .dom
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join("::");
    let carrier = app(quote! { #mod_name::Carrier }, &cap_names);
    let mut data_args: Vec<TokenStream> = targs.clone();
    data_args.push(carrier.clone());
    let data = app(quote! { #dom_path::Data }, &data_args);
    let iface = app(quote! { #dom_path::Interface }, &targs);
    let iface_oblig = Oblig {
        pred: quote! { #carrier: #iface },
    };

    let has_rhs_obligs = !rhs_obligs.is_empty();
    let spec = CarrierSpec {
        mod_name,
        span: sl.span,
        dom_path,
        dom_str,
        targs,
        captures: Telescope::from_pairs(cap_lifetimes, &caps),
        items,
        obligs: rhs_obligs,
        child_mods: struct_ctx.child_mods,
    };
    ctx.child_mods.push(ChildMod::Carrier(Box::new(spec)));

    Ok(LoweredExpr {
        expr: data,
        obligs: if has_rhs_obligs {
            vec![iface_oblig]
        } else {
            Vec::new()
        },
    })
}

/// Rewrite every inline struct literal `Dom::AsTrait [<TArgs>]? { ... }` inside
/// `ts` into `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`.
pub(crate) fn rewrite_inline_struct_lits(
    ts: &TokenStream,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ctx: &mut LowerCtx<'_>,
) -> Result<LoweredExpr, Error> {
    let mut obligs: Vec<Oblig> = Vec::new();
    let mut failure: Option<Error> = None;
    let mut step = |toks: &[TokenTree], i: usize| {
        let rec = recognize_inline_struct_lit(toks, i)?;
        let consumed = rec.end - i;
        let lowered = parse_lit_items(rec.items).and_then(|items| {
            let sl = StructLit {
                span: rec.span,
                dom: rec.dom.clone(),
                targs: rec.targs.clone(),
                items,
            };
            lower_struct_lit(&sl, lifetimes, ambient, ctx)
        });
        match lowered {
            Ok(lowered) => {
                obligs.extend(lowered.obligs);
                Some(Step::verbatim(consumed, lowered.expr.into_iter().collect()))
            }
            Err(e) => {
                failure = Some(e);
                Some(Step::verbatim(consumed, toks[i..rec.end].to_vec()))
            }
        }
    };
    let out = rewrite_groups(ts, GroupMode::NonBrace, &mut step);
    match failure {
        Some(e) => Err(e),
        None => Ok(LoweredExpr { expr: out, obligs }),
    }
}
