//! Struct-literal lowering: whole-body and inline `Dom::AsTrait { ... }`
//! literals lower to anonymous `_struct_k` carrier modules implementing the
//! domain's `Interface`.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

use crate::analyze::{
    capture_closure, capture_lifetimes, collect_calls, dedup_obligs, recognize_inline_struct_lit,
    scan_struct_lit, Oblig,
};
use crate::diagnostics::Error;
use crate::emit::render::{
    decls_with_lifetimes, impl_head, life_names, life_phantoms, phantom_tuple, where_ts,
};
use crate::emit::zfn::ctx::{Lowered, Lowering, Recursion};
use crate::syntax::LifetimeParam;
use crate::emit::zfn::meta::{meta_const, struct_lit_meta};
use crate::parse::parse_lit_items;
use crate::syntax::{LitItem, StructLit};
use crate::tokens::{app, path_ts, rewrite_groups, GroupMode, Step};

/// Lower a struct literal into an anonymous `_struct_k` carrier module and
/// evaluate to `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`. Inline
/// struct literals nested in the literal's `type` / `const` values are minted
/// as further sibling carriers (runtime `fn` bodies are never entered).
pub fn lower_struct_lit(
    sl: &StructLit,
    ambient: &[(Ident, TokenStream)],
    recursion: &Recursion,
    ctx: &mut Lowering,
) -> Result<Lowered, Error> {
    let module = ctx.next_struct();

    let scan = scan_struct_lit(sl);
    let caps = capture_closure(&scan, ambient);
    let cap_lifetimes = capture_lifetimes(&scan, &caps, &recursion.lifetimes);

    let mut rhs_obligs: Vec<Oblig> = Vec::new();
    let mut items: Vec<LitItem> = Vec::new();
    for item in &sl.items {
        match item {
            LitItem::Type { name, rhs } => {
                let lowered = rewrite_inline_struct_lits(rhs, ambient, recursion, ctx)?;
                let rhs = lowered.expr;
                rhs_obligs.extend(lowered.obligs);
                rhs_obligs.extend(recursion.instantiate(&rhs));
                rhs_obligs.extend(collect_calls(&rhs, ambient));
                items.push(LitItem::Type {
                    name: name.clone(),
                    rhs,
                });
            }
            LitItem::Const { name, ty, rhs } => {
                let lowered = rewrite_inline_struct_lits(rhs, ambient, recursion, ctx)?;
                let rhs = lowered.expr;
                rhs_obligs.extend(lowered.obligs);
                rhs_obligs.extend(recursion.instantiate(&rhs));
                rhs_obligs.extend(collect_calls(&rhs, ambient));
                items.push(LitItem::Const {
                    name: name.clone(),
                    ty: ty.clone(),
                    rhs,
                });
            }
            LitItem::Fn { body, .. } => {
                rhs_obligs.extend(recursion.instantiate(body));
                rhs_obligs.extend(collect_calls(body, ambient));
                items.push(item.clone());
            }
        }
    }
    let rhs_obligs = dedup_obligs(rhs_obligs);
    let sl = StructLit {
        span: sl.span,
        dom: sl.dom.clone(),
        targs: sl.targs.clone(),
        items,
    };

    let mut cap_names: Vec<TokenStream> = life_names(&cap_lifetimes);
    cap_names.extend(caps.iter().map(|(n, _)| quote! { #n }));
    let dom = path_ts(&sl.dom);
    let carrier = app(quote! { #module::Carrier }, &cap_names);
    let mut data_args: Vec<TokenStream> = sl.targs.clone();
    data_args.push(carrier.clone());
    let data = app(quote! { #dom::Data }, &data_args);

    let iface = app(quote! { #dom::Interface }, &sl.targs);
    let iface_oblig = Oblig {
        pred: quote! { #carrier: #iface },
    };

    let module_ts = emit_struct_module(&module, &sl, &cap_lifetimes, &caps, &rhs_obligs);
    ctx.push_mod(module_ts);
    let mut obligs = rhs_obligs;
    obligs.push(iface_oblig);
    Ok(Lowered {
        expr: data,
        obligs: dedup_obligs(obligs),
    })
}

/// Emit one `_struct_k` carrier module.
fn emit_struct_module(
    module: &Ident,
    sl: &StructLit,
    lifetimes: &[LifetimeParam],
    caps: &[(Ident, TokenStream)],
    rhs_obligs: &[Oblig],
) -> TokenStream {
    let dom = path_ts(&sl.dom);
    let dom_str = sl
        .dom
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join("::");
    let decl = decls_with_lifetimes(lifetimes, caps);
    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(caps.iter().map(|(n, _)| quote! { #n }));
    let carrier = app(quote! { Carrier }, &cap_names);
    let carrier_decl = if decl.is_empty() {
        quote! { pub struct Carrier; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(caps.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct Carrier<#decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };
    let head = impl_head(&decl);
    let iface = app(quote! { #dom::Interface }, &sl.targs);
    let where_clause = where_ts(rhs_obligs);
    let items: Vec<TokenStream> = sl
        .items
        .iter()
        .map(|i| match i {
            LitItem::Type { name, rhs } => quote_spanned! { name.span() => type #name = #rhs; },
            LitItem::Const { name, ty, rhs } => {
                quote_spanned! { name.span() => const #name: #ty = #rhs; }
            }
            LitItem::Fn { name, sig, body } => {
                quote_spanned! { name.span() => fn #name #sig { #body } }
            }
        })
        .collect();
    let module_doc = format!(
        "The struct literal: the carrier implements the {dom_str} interface with the literal's items."
    );
    let meta = meta_const(sl.span, &struct_lit_meta(&dom_str));
    quote_spanned! { sl.span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        pub mod #module {
            use super::*;

            #meta

            #[doc = "The carrier of the literal's items."]
            #carrier_decl

            #[doc = "The literal's items; callee obligations ride the where-clauses."]
            #head #iface for #carrier #where_clause {
                #(#items)*
            }
        }
    }
}

/// Rewrite every inline struct literal `Dom::AsTrait [<TArgs>]? { ... }` inside
/// expression `ts` into `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`,
/// minting the carrier modules and returning their `Carrier: Interface`
/// obligations. Brace groups that are not struct literals (notably `fn` bodies
/// of an already-parsed struct literal) are never entered.
pub fn rewrite_inline_struct_lits(
    ts: &TokenStream,
    ambient: &[(Ident, TokenStream)],
    recursion: &Recursion,
    ctx: &mut Lowering,
) -> Result<Lowered, Error> {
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
            lower_struct_lit(&sl, ambient, recursion, ctx)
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
        None => Ok(Lowered {
            expr: out,
            obligs,
        }),
    }
}
