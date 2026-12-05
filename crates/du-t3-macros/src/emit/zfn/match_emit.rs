//! Nested and expression-scrutinee match lowering: mint a standalone
//! `_match_k` child module whose telescope captures exactly the ambient
//! variables the match mentions.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use crate::analyze::{
    capture_closure, collect_calls, dedup_obligs, resolve_scrut, scan_match,
    scan_match_arms_and_ty, strip_scrut_atb_bounds, Oblig,
};
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::emit::zfn::ctx::{collect_sig_obligs, FnKind, Form, Lowered, Lowering};
use crate::emit::zfn::meta::{expr_match_meta, nested_match_meta};
use crate::emit::zfn::struct_lit::rewrite_inline_struct_lits;
use crate::syntax::Match;
use crate::tokens::{app, single_ident};

/// Lower a nested match or a match whose scrutinee is an arbitrary expression
/// into a standalone child `_match_k` module. Works uniformly inside both
/// standalone `zfn` and `zfn as Sig`.
pub fn lower_nested_match(
    inner: &Match,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    ctx: &mut Lowering,
) -> Result<Lowered, Error> {
    let (k, module) = ctx.next_match();
    let resolved = resolve_scrut(inner, ambient)?;
    let scrut_ty = &resolved.ty;
    let scrut_parsed = &resolved.parsed;
    let atb_names: Vec<String> = scrut_parsed
        .atbs
        .iter()
        .map(|a| a.name.to_string())
        .collect();

    let ambient_ident = single_ident(&inner.scrut).filter(|id| ambient.iter().any(|(n, _)| n == id));

    let (telescope, scrut_slot, out_args, mut obligs, match_meta) = match ambient_ident {
        Some(scrut_id) => {
            let mut scan = scan_match(inner, scrut_ty);
            scan.extend(ret_bound.clone());
            scan.extend(quote! { #scrut_id });
            let telescope = capture_closure(&scan, ambient);
            let scrut_slot = telescope
                .iter()
                .position(|(n, _)| n == &scrut_id)
                .ok_or_else(|| {
                    Error::new(
                        inner.span,
                        "du_t3::program!: match scrutinee identifier not in scope",
                    )
                })?;
            let mut out_args: Vec<TokenStream> = life_names(&kind.lifetimes);
            out_args.extend(telescope.iter().map(|(n, _)| quote! { #n }));
            let meta = nested_match_meta(&scrut_id.to_string(), scrut_slot, &atb_names);
            (telescope, scrut_slot, out_args, Vec::new(), meta)
        }
        None => {
            let scrut_lowered =
                rewrite_inline_struct_lits(&inner.scrut, ambient, &kind.recursion, ctx)?;
            let scrut = scrut_lowered.expr;
            let mut scrut_obligs = scrut_lowered.obligs;
            let mut tail_obligs = kind.recursion.instantiate(&scrut);
            tail_obligs.extend(collect_calls(&scrut, ambient));
            scrut_obligs.append(&mut tail_obligs);
            let mut scan = scan_match_arms_and_ty(inner, scrut_ty);
            scan.extend(ret_bound.clone());
            let mut telescope = capture_closure(&scan, ambient);
            let scrut_param = Ident::new("__Scrut", inner.span);
            let mut out_args: Vec<TokenStream> = life_names(&kind.lifetimes);
            out_args.extend(telescope.iter().map(|(n, _)| quote! { #n }));
            let scrut_slot = telescope.len();
            let stripped_ty = strip_scrut_atb_bounds(scrut_parsed);
            telescope.push((scrut_param, stripped_ty));
            out_args.push(scrut.clone());
            let scrut_str = scrut.to_string().replace(['\n', ';'], " ");
            let meta = expr_match_meta(&scrut_str, scrut_slot, &atb_names);
            (telescope, scrut_slot, out_args, scrut_obligs, meta)
        }
    };

    let inner_sig_obligs = collect_sig_obligs(&telescope, ret_bound);
    let inner_kind = FnKind {
        form: Form::Plain,
        lifetimes: kind.lifetimes.clone(),
        telescope: telescope.clone(),
        ret: ret_bound.clone(),
        sig_obligs: inner_sig_obligs,
        user_obligs: Vec::new(),
        recursion: kind.recursion.clone(),
    };
    let empty = TokenStream::new();
    let module_ts = super::emit_match_module(&super::MatchModule {
        module: &module,
        kind: &inner_kind,
        scrut_slot: Some(scrut_slot),
        m: inner,
        scrut_ty,
        match_idx: k,
        uses: &[],
        meta: &match_meta,
        attrs: &empty,
        nesting: super::Nesting::InParent,
    });
    ctx.push_mod(module_ts);

    let out = app(quote! { #module::Call }, &out_args);
    let ev = app(quote! { #module::Eval }, &out_args);
    obligs.push(Oblig {
        pred: quote! { #module::Body: #ev },
    });
    Ok(Lowered {
        expr: out,
        obligs: dedup_obligs(obligs),
    })
}
