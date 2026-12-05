//! Compute-block lowering: a `{ let ...; tail }` block lowers to a `_block_k`
//! module with a `Capture` telescope, a `ComputeBlock` let telescope, and a
//! `LocalCapture` record.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{
    capture_closure, capture_lifetimes, collect_calls, dedup_obligs, rewrite_scope, scan_body,
    subst_lets, Oblig,
};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::emit::render::{
    assoc_type_decl, decls_with_lifetimes, impl_head, life_names, life_phantoms, phantom_tuple,
    where_ts,
};
use crate::syntax::LifetimeParam;
use crate::emit::zfn::ctx::{FnKind, Lowered, Lowering};
use crate::emit::zfn::meta::{block_meta, meta_const};
use crate::emit::zfn::struct_lit::rewrite_inline_struct_lits;
use crate::syntax::{Body, Let};
use crate::tokens::{app, first_span};

/// Lower a `let` compute block into a `_block_k` module whose result form
/// (`tail`) may be an expression, a `match`, a struct literal, or a nested
/// block.
///
/// Inside `impl ComputeBlock for LocalCapture<Caps...>` the captures are the
/// impl's own generic parameters (spelled bare) and the `let` bindings are the
/// associated types `Self::Name`. The tail is therefore lowered with the
/// captures and the `let` bindings as its ambient scope, and then spelled
/// twice: the result body keeps `Self::Name`, while the `where`-clause
/// obligations substitute each `let` name by its (rewritten) right-hand side
/// (referencing `Self::Name` in an impl's own `where`-clause triggers
/// `E0275`).
pub fn lower_block(
    lets: &[Let],
    tail: &Body,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret: &TokenStream,
    ctx: &mut Lowering,
) -> Result<Lowered, Error> {
    let mut scan = TokenStream::new();
    for l in lets {
        let b = &l.bound;
        let r = &l.rhs;
        scan.extend(quote! { #b #r });
    }
    scan.extend(scan_body(tail));
    scan.extend(ret.clone());

    let caps = capture_closure(&scan, ambient);
    let cap_lifetimes = capture_lifetimes(&scan, &caps, &kind.lifetimes);
    let let_names: Vec<Ident> = lets.iter().map(|l| l.name.clone()).collect();

    let mut inner_ambient: Vec<(Ident, TokenStream)> = caps.clone();
    inner_ambient.extend(lets.iter().map(|l| (l.name.clone(), l.bound.clone())));

    let mut obligs: Vec<Oblig> = Vec::new();
    let mut lets_sub: Vec<Let> = Vec::new();
    let mut inline_obligs: Vec<Oblig> = Vec::new();
    for l in lets {
        let lowered =
            rewrite_inline_struct_lits(&l.rhs, &inner_ambient, &kind.recursion, ctx)?;
        let rhs = lowered.expr;
        let rhs_sub = subst_lets(&rhs, &lets_sub);
        obligs.extend(kind.recursion.instantiate(&rhs_sub));
        obligs.extend(collect_calls(&rhs_sub, ambient));
        lets_sub.push(Let {
            span: l.span,
            name: l.name.clone(),
            bound: l.bound.clone(),
            rhs,
        });
        inline_obligs.extend(lowered.obligs);
    }
    for ob in inline_obligs {
        obligs.push(Oblig {
            pred: subst_lets(&ob.pred, &lets_sub),
        });
    }

    let tail_lowered = super::lower_body(tail, kind, &inner_ambient, ret, ctx)?;
    let tail_body = rewrite_scope(&tail_lowered.expr, &let_names);
    for ob in tail_lowered.obligs {
        obligs.push(Oblig {
            pred: subst_lets(&ob.pred, &lets_sub),
        });
    }
    let obligs = dedup_obligs(obligs);

    let module = ctx.next_block();
    let module_ts = emit_block_module(
        &module,
        &cap_lifetimes,
        &caps,
        &lets_sub,
        &tail_body,
        ret,
        &obligs,
    );
    ctx.push_mod(module_ts);

    let mut cap_names: Vec<TokenStream> = life_names(&cap_lifetimes);
    cap_names.extend(caps.iter().map(|(n, _)| quote! { #n }));
    let local_capture = app(quote! { #module::LocalCapture }, &cap_names);
    let compute_ref = app(quote! { #module::ComputeBlock }, &cap_names);
    let return_ident = Ident::new(names::BLOCK_RETURN, Span::call_site());
    let out = quote! { <#local_capture as #compute_ref>::#return_ident };
    let oblig = Oblig {
        pred: quote! { #local_capture: #compute_ref },
    };
    Ok(Lowered {
        expr: out,
        obligs: vec![oblig],
    })
}

/// Emit one `_block_k` compute-block module; `lets` carries the (rewritten)
/// right-hand sides and `tail` the result form already spelled with
/// `Self::Name` for the `let` bindings.
///
/// Every captured ambient variable rides as a generic parameter — with its own
/// surface bound, bare when unbounded — on `Capture`, `ComputeBlock`, and the
/// impls, so a capture is always named directly (never an opaque `Self::Name`
/// projection), even when it is mentioned inside another capture's bound or
/// is an unbounded / Rust-trait-bounded parameter. Only the `let` bindings are
/// associated types of `ComputeBlock`.
fn emit_block_module(
    module: &Ident,
    lifetimes: &[LifetimeParam],
    caps: &[(Ident, TokenStream)],
    lets: &[Let],
    tail: &TokenStream,
    ret: &TokenStream,
    obligs: &[Oblig],
) -> TokenStream {
    let caps_decl = decls_with_lifetimes(lifetimes, caps);
    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(caps.iter().map(|(n, _)| quote! { #n }));

    let let_names: Vec<Ident> = lets.iter().map(|l| l.name.clone()).collect();
    let block_items: Vec<TokenStream> = lets
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let b = rewrite_scope(&l.bound, &let_names[..i]);
            assoc_type_decl(&l.name, &b, l.span)
        })
        .collect();
    let ret_rw = rewrite_scope(ret, &let_names);

    let capture_def = if caps_decl.is_empty() {
        quote! { Capture }
    } else {
        quote! { Capture<#caps_decl> }
    };
    let capture_ref = app(quote! { Capture }, &cap_names);
    let compute_def = if caps_decl.is_empty() {
        quote! { ComputeBlock }
    } else {
        quote! { ComputeBlock<#caps_decl> }
    };
    let compute_ref = app(quote! { ComputeBlock }, &cap_names);

    let caps_applied = app(quote! { LocalCapture }, &cap_names);
    let local_capture_decl = if caps_decl.is_empty() {
        quote! { pub struct LocalCapture; }
    } else {
        let mut caps_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        caps_phantoms.extend(caps.iter().map(|(n, _)| quote! { #n }));
        let caps_tuple = phantom_tuple(&caps_phantoms);
        quote! { pub struct LocalCapture<#caps_decl>(::core::marker::PhantomData<fn() -> #caps_tuple>); }
    };

    let head = impl_head(&caps_decl);
    let where_clause = where_ts(obligs);
    let compute_items: Vec<TokenStream> = lets
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let n = &l.name;
            let earlier: Vec<Ident> = let_names[..i].to_vec();
            let rhs = rewrite_scope(&l.rhs, &earlier);
            quote_spanned! { l.span => type #n = #rhs; }
        })
        .collect();
    let block_span = lets
        .first()
        .map_or_else(|| first_span(tail).unwrap_or_else(Span::call_site), |l| l.span);
    let tail_span = first_span(tail).unwrap_or(block_span);
    let return_ident = Ident::new(names::BLOCK_RETURN, block_span);
    let tail_item = quote_spanned! { tail_span => type #return_ident = #tail; };
    let return_decl = assoc_type_decl(&return_ident, &ret_rw, block_span);
    let meta = meta_const(block_span, &block_meta(&let_names));

    let module_doc = format!(
        "The compute block {module}: captures, let telescope, and result; callee obligations ride the where-clauses."
    );
    quote_spanned! { block_span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        pub mod #module {
            use super::*;

            #meta

            #[doc = "The context of the block: every captured ambient variable rides as a generic parameter carrying its own bound."]
            pub trait #capture_def {}

            #[doc = "The block telescope: the let-bound values, then the result."]
            pub trait #compute_def: #capture_ref {
                #(#block_items)*

                #[doc = "The block's result."]
                #return_decl
            }

            #[doc = "The local capture record."]
            #local_capture_decl

            #[doc = "The record is a substitution for the captures."]
            #head #capture_ref for #caps_applied {}

            #[doc = "The block: earlier let names are substituted by their right-hand sides in the where-clauses; the bodies keep their Self spellings."]
            #head #compute_ref for #caps_applied #where_clause {
                #(#compute_items)*

                #tail_item
            }
        }
    }
}
