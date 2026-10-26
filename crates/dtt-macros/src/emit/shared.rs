//! The convention staples + the plan printers (PHASE 3's shared pieces).
//! Every printer here is a pure function of the plan IR — no decisions
//! (those live in analyze/plan); the staples stamp the convention's fixed
//! names through `convention.rs` only.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention;
use crate::plan::zstruct::{SiteArg, SiteBound, SiteExpr};

/// `mod sealed { pub trait Seal {} }` — the domain-root seal (emission law
/// 1: `sealed` at the domain root, all implants inside the module).
pub fn sealed_mod(span: Span) -> TokenStream {
    let sealed = convention::ident(convention::members::SEALED, span);
    let seal = convention::ident(convention::members::SEAL, span);
    quote_spanned! { span =>
        mod #sealed {
            pub trait #seal {}
        }
    }
}

/// `pub trait Gate: super::sealed::Seal {}` — the pub+sealed gate.
pub fn gate(span: Span) -> TokenStream {
    let gate = convention::ident(convention::traits::GATE, span);
    let sealed = convention::ident(convention::members::SEALED, span);
    let seal = convention::ident(convention::members::SEAL, span);
    quote_spanned! { span => pub trait #gate : super::#sealed::#seal {} }
}

/// A path from segments — `dtt::Type`, `crate::Entity`, `String`.
pub fn path(segments: &[Ident], span: Span) -> TokenStream {
    match segments.split_first() {
        None => TokenStream::new(),
        Some((first, rest)) => quote_spanned! { span => #first #(:: #rest)* },
    }
}

impl SiteExpr {
    /// The surface node this expr lowers — the minting span.
    fn span(&self) -> Span {
        match self {
            SiteExpr::Path { span, .. }
            | SiteExpr::SelfMention { span, .. }
            | SiteExpr::InterfaceProj { span, .. }
            | SiteExpr::AsTraitProj { span, .. } => *span,
        }
    }
}

/// Print a resolved site expr (plan/zstruct.rs) — the analysis's per-site
/// spelling decision, stamped at its own surface span.
pub fn site_expr(e: &SiteExpr) -> TokenStream {
    let span = e.span();
    match e {
        SiteExpr::Path { segments, args, .. } => {
            let p = path(segments, span);
            if args.is_empty() {
                p
            } else {
                let args = args.iter().map(site_expr).collect::<Vec<_>>();
                quote_spanned! { span => #p <#(#args),*> }
            }
        }
        SiteExpr::SelfMention { member, .. } => {
            quote_spanned! { span => Self :: #member }
        }
        SiteExpr::InterfaceProj { member, .. } => {
            let i = convention::ident(convention::minted::IFACE_PARAM, span);
            let interface = convention::ident(convention::traits::INTERFACE, span);
            quote_spanned! { span => <#i as #interface> :: #member }
        }
        SiteExpr::AsTraitProj { member, via_super, .. } => {
            let as_trait = convention::ident(convention::traits::AS_TRAIT, span);
            if *via_super {
                let p = convention::ident(convention::minted::POINT_PARAM, span);
                quote_spanned! { span => <#p as super::#as_trait> :: #member }
            } else {
                let d = convention::ident(convention::minted::PROJ_PARAM, span);
                quote_spanned! { span => <#d as #as_trait> :: #member }
            }
        }
    }
}

/// Print a resolved site bound: the `+`-chain of paths, the args attaching
/// to the last entry (the surface BNF's shape), stamped at the bound's
/// surface span.
pub fn site_bound(b: &SiteBound) -> TokenStream {
    let span = b.span;
    let first = path(&b.chain[0], span);
    let rest = &b.chain[1..];
    let mut out = if rest.is_empty() {
        first
    } else {
        let paths = rest.iter().map(|c| path(c, span)).collect::<Vec<_>>();
        quote_spanned! { span => #first #(+ #paths)* }
    };
    if !b.args.is_empty() {
        let args = b.args.iter().map(site_arg).collect::<Vec<_>>();
        out = quote_spanned! { span => #out <#(#args),*> };
    }
    out
}

fn site_arg(a: &SiteArg) -> TokenStream {
    match a {
        SiteArg::Pos(e) => site_expr(e),
        SiteArg::Named { name, expr } => {
            let span = expr.span();
            let e = site_expr(expr);
            quote_spanned! { span => #name = #e }
        }
    }
}
