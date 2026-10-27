//! The convention staples + the plan printers (PHASE 3's shared pieces).
//! Every printer here is a pure function of the plan IR — no decisions
//! (those live in analyze/plan); the staples stamp the convention's fixed
//! names through `convention.rs` only.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention;
use crate::plan::decl_zfn::{LevelTree, LevelBound};
use crate::plan::zstruct::{SiteArg, SiteBound, SiteExpr};

/// `use dtt::{A, B};` — the golden's unqualified import style (the module
/// imports exactly the kernel names it spells unqualified; p16:251's set).
pub fn dtt_use(names: &[&str], span: Span) -> TokenStream {
    let dtt = convention::ident(convention::kernel::CRATE, span);
    let idents: Vec<Ident> = names.iter().map(|n| convention::ident(n, span)).collect();
    quote_spanned! { span => use #dtt::{#(#idents),*}; }
}

/// Print a resolved bound — the `+`-chain of paths with the args attaching
/// to the last entry, the kernel `dtt::` heads stripped (the module's
/// `use dtt::{..}` covers them; the golden's imported style).
pub fn bound_tokens(b: &SiteBound) -> TokenStream {
    let span = b.span;
    let paths = b
        .chain
        .iter()
        .map(|c| {
            let segments: Vec<Ident> = if c.len() >= 2
                && c[0].to_string() == convention::kernel::CRATE
            {
                c[1..].to_vec()
            } else {
                c.clone()
            };
            path(&segments, span)
        })
        .collect::<Vec<_>>();
    let head = match paths.split_first() {
        None => TokenStream::new(),
        Some((first, rest)) => {
            if rest.is_empty() {
                first.clone()
            } else {
                quote_spanned! { span => #first #(+ #rest)* }
            }
        }
    };
    if b.args.is_empty() {
        head
    } else {
        let args = b.args.iter().map(|a| site_arg(a));
        quote_spanned! { span => #head <#(#args),*> }
    }
}

/// The fn-pointer carrier's type — `PhantomData<fn() -> (A, B, ..)>` /
/// `PhantomData<fn()>` (emission law 14 — no `?Sized` hazards; the
/// golden's tuple spelling, p16:361/370/390/442/454).
pub fn carrier_ty(args: &[Ident], span: Span) -> TokenStream {
    if args.is_empty() {
        quote_spanned! { span => fn () }
    } else {
        quote_spanned! { span => fn () -> (#(#args),*) }
    }
}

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
            | SiteExpr::AsTraitProj { span, .. }
            | SiteExpr::TraitProj { span, .. } => *span,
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
        SiteExpr::TraitProj { of, path: tr, member, .. } => {
            // the desugar-minted coordinate form: `<{of} as {tr}>::{member}`
            // (the `A = B` sugar's T coordinate — `<A as dtt::InferType>::Type`).
            let t = path(&tr, span);
            let o = site_expr(of);
            quote_spanned! { span => <#o as #t> :: #member }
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

/// Print one resolved bound argument (positional or coord-named).
pub(crate) fn site_arg(a: &SiteArg) -> TokenStream {
    match a {
        SiteArg::Pos(e) => site_expr(e),
        SiteArg::Named { name, expr } => {
            let span = expr.span();
            let e = site_expr(expr);
            quote_spanned! { span => #name = #e }
        }
    }
}

// ── T5: the level-fold printers (the raw tree + the bounds ledger) ──

/// Print the RAW fold tree — the `InU` alias body. Never pre-normalized
/// (p16: rustc reduces it; the reflexive `LMax` blanket is load-bearing).
/// The kernel heads (`dtt::Max`, `dtt::Succ`, `dtt::OfType`, `dtt::Lx`) are
/// fully qualified — the golden's alias-body spelling (p16:293's
/// `crate::univ::Max<..>`, `crate::univ::OfType<..>`).
pub fn level_tree(tree: &LevelTree) -> TokenStream {
    let span = tree.span();
    let dtt = convention::ident(convention::kernel::CRATE, span);
    match tree {
        LevelTree::Param { name, .. } => quote_spanned! { span => #name },
        LevelTree::Const { name, span: cspan } => {
            let lx = convention::ident(name, *cspan);
            quote_spanned! { *cspan => #dtt :: #lx }
        }
        LevelTree::OfType { inner, .. } => {
            let of_type = convention::ident(convention::kernel::OF_TYPE, span);
            let inner = site_expr(inner);
            quote_spanned! { span => #dtt :: #of_type < #inner > }
        }
        LevelTree::Max(a, b) => {
            let max = convention::ident(convention::kernel::MAX, span);
            let a = level_tree(a);
            let b = level_tree(b);
            quote_spanned! { span => #dtt :: #max < #a , #b > }
        }
        LevelTree::Succ(of) => {
            let succ = convention::ident(convention::kernel::SUCC, span);
            let of = level_tree(of);
            quote_spanned! { span => #dtt :: #succ < #of > }
        }
    }
}

/// Print one bounds-ledger obligation — a where-clause predicate (emission
/// law 3): `{rhs}: dtt::LMax<{lhs}>` / `{of}: dtt::LSucc`.
pub fn bound(r: &LevelBound) -> TokenStream {
    let span = match r {
        LevelBound::LMax { span, .. } | LevelBound::LSucc { span, .. } => *span,
    };
    let dtt = convention::ident(convention::kernel::CRATE, span);
    match r {
        LevelBound::LMax { lhs, rhs, .. } => {
            let lmax = convention::ident(convention::kernel::LMAX, span);
            let lhs = level_tree(lhs);
            let rhs = level_tree(rhs);
            quote_spanned! { span => #rhs : #dtt :: #lmax < #lhs > }
        }
        LevelBound::LSucc { of, .. } => {
            let lsucc = convention::ident(convention::kernel::LSUCC, span);
            let of = level_tree(of);
            quote_spanned! { span => #of : #dtt :: #lsucc }
        }
    }
}
