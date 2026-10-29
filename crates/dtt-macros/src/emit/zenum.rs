//! PHASE 4 (the zenum slice) — the plan printer. The probe-07 emission
//! (`tmp/probe-07/pos.rs`'s List/Nat), stamped verbatim in shape, plus the
//! elim/conv machinery the rework's §zenum template mandates at the
//! validated spellings:
//!
//! - formation/intro/the promotion blanket/the InferType policy — the design's
//!   `AsTrait: Gate + TypeCheck<AsType<Self coords>>` and the promotion
//!   blanket's corresponding assumed `TypeCheck` bound (p04), with p06/p07's
//!   per-ctor `InferType` policy;
//! - the elim hooks — p16's List extension (`type Type: Type<Self::OutU>`,
//!   the total-space ATB) + the Prop mirror (`type Prop: Prop` — the p11
//!   no-large-elimination guard, p15:386);
//! - the motives — coords as TRAIT params (p13 fix 2), IH as GAT params
//!   (p16:166-171);
//! - the eliminators + their kernel hooks — `TypeInd`/`PropInd` (p13:585,
//!   p15:403-404); the Type hook is ctor-keyed with `OutU` projected
//!   through the motive (p15's Lambda-keyed deviation 3, transplanted per
//!   ctor), the Prop hook stays TOTAL (p15:417-422);
//! - conv — the ctor-keyed routing impls with the double projection (p13
//!   fix 1) and the recursion clause as a where-clause (the p07 pattern).
//!
//! Every decision was made in `analyze/zenum.rs` and landed in the plan;
//! this file only stamps the templates (full_project §`dtt-macros`).

use std::collections::BTreeSet;

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention::{self, carrier, kernel, members, minted, modules, traits, user};
use crate::emit::shared;
use crate::emit::spans;
use crate::plan::zenum::{InferTypePolicy, ZArg, ZBound, ZCoord, ZCtor, ZLevel, ZenumPlan};
use crate::plan::zstruct::{SiteArg, SiteBound, SiteExpr};

/// The zenum emission — `plan -> TokenStream`, nothing else.
pub(crate) fn emit(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let name = &plan.name;

    let sealed = shared::sealed_mod(span);
    let formation = formation_mod(plan);
    let intro = intro_mod(plan);
    let blanket = promotion_blanket(plan);
    let infer = infer_type_items(plan);
    let elim = elim_mod(plan);
    let conv = conv_mod(plan);

    let formation_m = convention::ident(modules::FORMATION, span);
    let intro_m = convention::ident(modules::INTRO, span);
    let elim_m = convention::ident(modules::ELIM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let as_type = convention::ident(traits::AS_TYPE, span);
    let type_family = convention::ident(traits::TYPE_FAMILY, span);
    let prop_family = convention::ident(traits::PROP_FAMILY, span);
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);
    let prop_motive = convention::ident(traits::PROP_MOTIVE, span);
    let type_ind = convention::ident(traits::TYPE_IND, span);
    let prop_ind = convention::ident(traits::PROP_IND, span);

    // the re-exports: the golden's ctor list is sorted (p07:152
    // `pub use intro::{Cons, Nil};`), the elim list is p15:451's.
    let mut ctor_names: Vec<Ident> = plan.ctors.iter().map(|c| c.name.clone()).collect();
    ctor_names.sort_by_key(|i| i.to_string());

    spans::item(
        span,
        quote_spanned! { span =>
            // Domain modules are PascalCase (the convention: `List`, `Nat`)
            // — the kernel's own `Eq` module carries the same allow
            // (crates/dtt/src/lib.rs); the probes ran under file-level
            // allows.
            #[allow(non_snake_case)]
            pub mod #name {
                #sealed
                #formation
                pub use #formation_m::{#as_trait, #as_type};
                #intro
                pub use #intro_m::{#(#ctor_names),*};
                #blanket
                #infer
                #elim
                pub use #elim_m::{#prop_family, #prop_ind, #prop_motive, #type_family, #type_ind, #type_motive};
                #conv
            }
        },
    )
}

// ── the shared site printers ──

/// Print a resolved site expr. `unqual` strips a leading `dtt::` from
/// kernel paths — the modules import exactly the names they spell
/// unqualified (the golden's style; the imports stay warning-clean).
fn expr_tokens(e: &SiteExpr, unqual: bool) -> TokenStream {
    let span = expr_span(e);
    match e {
        SiteExpr::Path { segments, args, .. } => {
            let segs = strip_dtt(segments, unqual);
            let p = shared::path(&segs, span);
            if args.is_empty() {
                p
            } else {
                let args = args.iter().map(|a| expr_tokens(a, unqual)).collect::<Vec<_>>();
                quote_spanned! { span => #p <#(#args),*> }
            }
        }
        SiteExpr::SelfMention { member, .. } => {
            quote_spanned! { span => Self :: #member }
        }
        // the zenum analysis never mints these (no interface, no mod-root
        // projection sites; the trait projection is the statement
        // desugar's coordinate form — T7/T9's, never a zenum site's).
        SiteExpr::InterfaceProj { .. } | SiteExpr::AsTraitProj { .. } | SiteExpr::TraitProj { .. } => {
            quote_spanned! { span => compile_error!("zenum: unresolvable site expr") }
        }
    }
}

fn expr_span(e: &SiteExpr) -> Span {
    match e {
        SiteExpr::Path { span, .. }
        | SiteExpr::SelfMention { span, .. }
        | SiteExpr::InterfaceProj { span, .. }
        | SiteExpr::AsTraitProj { span, .. }
        | SiteExpr::TraitProj { span, .. } => *span,
    }
}

fn strip_dtt(segments: &[Ident], unqual: bool) -> Vec<Ident> {
    if unqual
        && segments.len() >= 2
        && segments[0].to_string() == convention::kernel::CRATE
    {
        segments[1..].to_vec()
    } else {
        segments.to_vec()
    }
}

/// Print a resolved bound (the `+`-chain, args on the last entry).
fn bound_tokens(b: &SiteBound, unqual: bool) -> TokenStream {
    let span = b.span;
    let paths = b
        .chain
        .iter()
        .map(|c| shared::path(&strip_dtt(c, unqual), span))
        .collect::<Vec<_>>();
    let mut out = match paths.split_first() {
        None => TokenStream::new(),
        Some((first, rest)) => {
            if rest.is_empty() {
                first.clone()
            } else {
                quote_spanned! { span => #first #(+ #rest)* }
            }
        }
    };
    if !b.args.is_empty() {
        let args = b
            .args
            .iter()
            .map(|a| match a {
                SiteArg::Pos(e) => expr_tokens(e, unqual),
                SiteArg::Named { name, expr } => {
                    let e = expr_tokens(expr, unqual);
                    quote_spanned! { span => #name = #e }
                }
            })
            .collect::<Vec<_>>();
        out = quote_spanned! { span => #out <#(#args),*> };
    }
    out
}

/// Collect the kernel names a set of bounds spell — the module's `use dtt::
/// {..}` list (the golden's unqualified style).
fn scan_bounds<'a>(
    out: &mut BTreeSet<String>,
    bounds: impl IntoIterator<Item = &'a SiteBound>,
) {
    for b in bounds {
        for c in &b.chain {
            if c.len() >= 2 && c[0].to_string() == convention::kernel::CRATE {
                out.insert(c[1].to_string());
            }
        }
        for a in &b.args {
            match a {
                SiteArg::Pos(e) => scan_expr(e, out),
                SiteArg::Named { expr, .. } => scan_expr(expr, out),
            }
        }
    }
}

fn scan_expr(e: &SiteExpr, out: &mut BTreeSet<String>) {
    if let SiteExpr::Path { segments, args, .. } = e {
        if segments.len() >= 2 && segments[0].to_string() == convention::kernel::CRATE {
            out.insert(segments[1].to_string());
        }
        for a in args {
            scan_expr(a, out);
        }
    }
}

/// `use dtt::{A, B};` from a scanned name set (alphabetical — the golden's
/// import order).
fn dtt_use(names: &BTreeSet<String>, span: Span) -> TokenStream {
    if names.is_empty() {
        return TokenStream::new();
    }
    let dtt = convention::ident(convention::kernel::CRATE, span);
    let idents: Vec<Ident> = names
        .iter()
        .map(|n| Ident::new(n, span))
        .collect();
    quote_spanned! { span => use #dtt::{#(#idents),*}; }
}

// ── the small plan stamps ──

/// The ctor's binding args (the motive-GAT params + the IH sources).
fn bindings(c: &ZCtor) -> impl Iterator<Item = (Ident, Span, &ZBound)> {
    c.args.iter().filter_map(|a| match a {
        ZArg::Binding { name, span, bound } => Some((name.clone(), *span, bound)),
        ZArg::Coord { .. } => None,
    })
}

/// The recursive bindings — each gets an `IH_{name}` GAT param in the
/// motives and a recursion clause on the routing impls.
fn recursive_args(c: &ZCtor) -> Vec<(Ident, Span)> {
    bindings(c)
        .filter(|(_, _, b)| b.recursive)
        .map(|(name, span, _)| (name, span))
        .collect()
}

fn arg_names(c: &ZCtor) -> Vec<Ident> {
    c.args
        .iter()
        .map(|a| match a {
            ZArg::Coord { name, .. } | ZArg::Binding { name, .. } => name.clone(),
        })
        .collect()
}

/// The ctor's carrier: `PhantomData<fn(..)>` — fn-pointer carriers only
/// (emission law 14: no `?Sized` hazards); zero args give `fn()`.
fn carrier_ty(args: &[Ident], span: Span) -> TokenStream {
    if args.is_empty() {
        quote_spanned! { span => fn () }
    } else {
        quote_spanned! { span => fn (#(#args),*) }
    }
}

/// `Ctor<a, b>` — the ctor point at one site: unqualified inside `intro`,
/// `super::`-qualified inside `elim`/`conv` (p16:167-170).
fn ctor_point(c: &ZCtor, span: Span, via_super: bool) -> TokenStream {
    let name = &c.name;
    let args = arg_names(c);
    if via_super {
        let sup = convention::ident(user::SUPER, span);
        if args.is_empty() {
            quote_spanned! { span => #sup :: #name }
        } else {
            quote_spanned! { span => #sup :: #name <#(#args),*> }
        }
    } else if args.is_empty() {
        quote_spanned! { span => #name }
    } else {
        quote_spanned! { span => #name <#(#args),*> }
    }
}

/// `AsType` / `AsType<a, b>` — the type former applied to plain args.
fn as_type_app(args: &[TokenStream], span: Span) -> TokenStream {
    let as_type = convention::ident(traits::AS_TYPE, span);
    if args.is_empty() {
        quote_spanned! { span => #as_type }
    } else {
        quote_spanned! { span => #as_type <#(#args),*> }
    }
}

/// The motive trait's projection head: `TypeMotive` / `TypeMotive<U, T>`.
fn motive_head(sort_motive: &Ident, coords: &[ZCoord], span: Span) -> TokenStream {
    if coords.is_empty() {
        quote_spanned! { span => #sort_motive }
    } else {
        let names: Vec<Ident> = coords.iter().map(|c| c.name.clone()).collect();
        quote_spanned! { span => #sort_motive <#(#names),*> }
    }
}

// ── formation ──

fn formation_mod(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(modules::FORMATION, span);
    let body = formation_body(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #m {
                #body
            }
        },
    )
}

fn formation_body(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let dtt = convention::ident(kernel::CRATE, span);
    let type_t = convention::ident(kernel::TYPE, span);
    let infer_univ = convention::ident(kernel::INFER_UNIV, span);
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);

    // the imports: the golden's unqualified style — the module uses exactly
    // the kernel names its bounds and impls spell unqualified.
    let mut used: BTreeSet<String> = BTreeSet::new();
    used.insert(kernel::INFER_UNIV.to_string()); // the InferUniv impl (both goldens)
    used.insert(kernel::TYPE_CHECK.to_string()); // the AsTrait judgement supertrait
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.param_bound));
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.atb_bound));
    let dtt_use = dtt_use(&used, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
        #dtt_use
    };

    let gate = shared::gate(span);

    // AsType: the coords as bounded params, the fn-pointer carrier.
    let as_type = convention::ident(traits::AS_TYPE, span);
    let param_list = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.param_bound, true);
            quote_spanned! { c.span => #n : #b }
        })
        .collect::<Vec<_>>();
    let coord_names: Vec<Ident> = plan.coords.iter().map(|c| c.name.clone()).collect();
    let generics = if plan.coords.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => <#(#param_list),*> }
    };
    let carrier = carrier_ty(&coord_names, span);
    let as_type_struct = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #as_type #generics (#phantom <#carrier>);
        },
    );

    // the `Type<{level}>` impl and InferUniv — the golden's two spellings:
    // a constant level prints `impl dtt::Type<dtt::Lx> for AsType {}`
    // (p07:334, fully qualified); a parameter level prints
    // `impl<..> Type<{coord}> for AsType<..>` (p07:105, imported).
    let (type_impl, infer_univ_impl) = match &plan.level {
        ZLevel::Const { name, span: lspan } => {
            let lx = convention::ident(name, *lspan);
            let type_impl = spans::item(
                span,
                quote_spanned! { span =>
                    impl #dtt::#type_t <#dtt::#lx> for #as_type {}
                },
            );
            let infer_impl = spans::item(
                span,
                quote_spanned! { span =>
                    impl #infer_univ for #as_type {
                        type #univ_atb = #dtt::#lx;
                    }
                },
            );
            (type_impl, infer_impl)
        }
        ZLevel::Coord { name, .. } => {
            let args: Vec<TokenStream> = coord_names
                .iter()
                .map(|c| quote_spanned! { c.span() => #c })
                .collect();
            let self_ty = as_type_app(&args, span);
            let type_impl = spans::item(
                span,
                quote_spanned! { span =>
                    impl #generics #type_t <#name> for #self_ty {}
                },
            );
            let infer_impl = spans::item(
                span,
                quote_spanned! { span =>
                    impl #generics #infer_univ for #self_ty {
                        type #univ_atb = #name;
                    }
                },
            );
            (type_impl, infer_impl)
        }
    };

    // AsTrait: the seal, the term's exact typing judgement, and the coords
    // as ATBs (the design convention; dtt_design_rework §zenum).
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let gate_i = convention::ident(traits::GATE, span);
    let type_check = convention::ident(kernel::TYPE_CHECK, span);
    let self_args: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { c.span => Self :: #n }
        })
        .collect();
    let self_as_type = as_type_app(&self_args, span);
    let atbs = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.atb_bound, true);
            spans::item(c.span, quote_spanned! { c.span => type #n : #b; })
        })
        .collect::<TokenStream>();
    let as_trait_item = spans::item(
        span,
        quote_spanned! { span =>
            pub trait #as_trait : #gate_i + #type_check <#self_as_type> {
                #atbs
            }
        },
    );

    quote_spanned! { span =>
        #uses #gate #as_trait_item #as_type_struct #type_impl #infer_univ_impl
    }
}

// ── intro ──

fn intro_mod(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(modules::INTRO, span);
    let body = intro_body(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #m {
                #body
            }
        },
    )
}

fn intro_body(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);

    // the imports: the kernel names the module spells unqualified — the
    // coords' two bound spellings and the ctor bindings' implant bounds.
    // A telescope-less domain whose bounds are all membership bounds
    // (p07's Nat) imports nothing but the carrier.
    let mut used: BTreeSet<String> = BTreeSet::new();
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.param_bound));
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.atb_bound));
    for c in &plan.ctors {
        scan_bounds(&mut used, bindings(c).map(|(_, _, b)| &b.implant));
    }
    let dtt_use = dtt_use(&used, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
        #dtt_use
    };

    // the intro-local seal (emission law 1: `sealed` at the domain root is
    // the AsTrait gate's; the Intro trait carries its own).
    let sealed = convention::ident(members::SEALED, span);
    let seal_intro = convention::ident(traits::SEAL_INTRO, span);
    let sealed_mod = spans::item(
        span,
        quote_spanned! { span =>
            mod #sealed {
                pub trait #seal_intro {}
            }
        },
    );

    // Intro: the formation Gate + the intro-local seal, the coords as ATBs.
    let intro_t = convention::ident(traits::INTRO, span);
    let formation_m = convention::ident(modules::FORMATION, span);
    let gate = convention::ident(traits::GATE, span);
    let atbs = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.atb_bound, true);
            spans::item(c.span, quote_spanned! { c.span => type #n : #b; })
        })
        .collect::<TokenStream>();
    let intro_trait = spans::item(
        span,
        quote_spanned! { span =>
            pub trait #intro_t : super::#formation_m::#gate + #sealed::#seal_intro {
                #atbs
            }
        },
    );

    // the ctors: the golden's layout — every carrier struct first, then
    // each ctor's implant group (p07:125-150).
    let structs = plan
        .ctors
        .iter()
        .map(|c| ctor_struct(plan, c))
        .collect::<TokenStream>();
    let mut implants = TokenStream::new();
    for c in &plan.ctors {
        implants.extend(ctor_implants(plan, c));
    }

    quote_spanned! { span =>
        #uses #sealed_mod #intro_trait #structs #implants
    }
}

/// The ctor's carrier struct — the golden's two shapes: a coordinated
/// domain's carriers are bound-free (`Cons<U, T, Head, Tail>`, p07:126 —
/// the implants carry the bounds); a telescope-less domain's carriers carry
/// their args' bounds (`Succ<N: Nat::AsTrait>`, p07:344). The fn-pointer
/// carrier either way (law 14).
fn ctor_struct(plan: &ZenumPlan, c: &ZCtor) -> TokenStream {
    let span = c.span;
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let name = &c.name;
    let args = arg_names(c);
    let carrier = carrier_ty(&args, span);
    let params = if plan.coords.is_empty() {
        // the telescope-less shape: each arg carries its bound.
        let pieces = c
            .args
            .iter()
            .map(|a| match a {
                ZArg::Coord { .. } => unreachable!("no coords on a telescope-less zenum"),
                ZArg::Binding { name, span, bound } => {
                    let b = bound_tokens(&bound.implant, true);
                    quote_spanned! { *span => #name : #b }
                }
            })
            .collect::<Vec<_>>();
        if pieces.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { span => <#(#pieces),*> }
        }
    } else {
        // the coordinated shape: bound-free params.
        if args.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { span => <#(#args),*> }
        }
    };
    spans::item(
        span,
        quote_spanned! { span =>
            pub struct #name #params (#phantom <#carrier>);
        },
    )
}

fn ctor_implants(plan: &ZenumPlan, c: &ZCtor) -> TokenStream {
    let span = c.span;
    let sealed = convention::ident(members::SEALED, span);
    let seal = convention::ident(members::SEAL, span);
    let gate = convention::ident(traits::GATE, span);
    let seal_intro = convention::ident(traits::SEAL_INTRO, span);
    let intro_t = convention::ident(traits::INTRO, span);
    let formation_m = convention::ident(modules::FORMATION, span);

    // the implant generics: the coords (bounded) then the bindings.
    let mut gens: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|co| {
            let n = &co.name;
            let b = bound_tokens(&co.param_bound, true);
            quote_spanned! { co.span => #n : #b }
        })
        .collect();
    for (bn, bspan, b) in bindings(c) {
        let bt = bound_tokens(&b.implant, true);
        gens.push(quote_spanned! { bspan => #bn : #bt });
    }
    let generics = if gens.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => <#(#gens),*> }
    };
    let self_ty = ctor_point(c, span, false);

    let seal_impl = spans::item(
        span,
        quote_spanned! { span => impl #generics super::#sealed::#seal for #self_ty {} },
    );
    let gate_impl = spans::item(
        span,
        quote_spanned! { span => impl #generics super::#formation_m::#gate for #self_ty {} },
    );
    let seal_intro_impl = spans::item(
        span,
        quote_spanned! { span => impl #generics #sealed::#seal_intro for #self_ty {} },
    );
    let forwards = plan
        .coords
        .iter()
        .map(|co| {
            let n = &co.name;
            spans::item(co.span, quote_spanned! { co.span => type #n = #n; })
        })
        .collect::<TokenStream>();
    let intro_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl #generics #intro_t for #self_ty {
                #forwards
            }
        },
    );

    quote_spanned! { span =>
        #seal_impl #gate_impl #seal_intro_impl #intro_impl
    }
}

// ── the mod root: the promotion blanket + the InferType policy ──

/// `impl<I: intro::Intro> AsTrait for I` — the promotion blanket, carrying
/// the `TypeCheck<AsType<..>>` bound required by AsTrait's judgement
/// supertrait (p04). Per-ctor InferType impls discharge it at intro points;
/// abstract AsTrait terms receive the judgement from the supertrait itself.
fn promotion_blanket(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let i = convention::ident(minted::INTRO_PARAM, span);
    let intro_m = convention::ident(modules::INTRO, span);
    let intro_t = convention::ident(traits::INTRO, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let type_check = convention::ident(kernel::TYPE_CHECK, span);
    let generics = quote_spanned! { span => <#i : #intro_m :: #intro_t> };
    let coord_args: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { c.span => <#i as #intro_m :: #intro_t> :: #n }
        })
        .collect();
    let intro_as_type = as_type_app(&coord_args, span);
    let forwards = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            spans::item(
                c.span,
                quote_spanned! { c.span => type #n = <#i as #intro_m :: #intro_t> :: #n; },
            )
        })
        .collect::<TokenStream>();
    spans::item(
        span,
        quote_spanned! { span =>
            impl #generics #as_trait for #i
            where
                #i: #dtt::#type_check<#intro_as_type>,
            {
                #forwards
            }
        },
    )
}

fn infer_type_items(plan: &ZenumPlan) -> TokenStream {
    match plan.infer_type {
        // [T4 rustc finding — E0210] unreachable in the user crate: the
        // blanket is orphan-blocked post-split (foreign trait over a
        // generic Self); `analyze` plans PerCtor for every user-crate
        // zenum. Kept for the driver era (a domain emitted where
        // `InferType` is local) — the p06-validated spelling, verbatim.
        InferTypePolicy::DomainBlanket => domain_blanket(plan),
        InferTypePolicy::PerCtor => per_ctor_implants(plan),
    }
}

/// `impl<L: AsTrait> dtt::InferType for L { .. }` — the historical p06
/// promotion blanket over AsTrait members, retained for the driver era.
/// Abstract endpoints now obtain the same judgement from AsTrait's
/// TypeCheck supertrait. **Not emittable in the user crate** (E0210, the
/// T4 finding — see `plan::zenum::InferTypePolicy`).
#[allow(dead_code)]
fn domain_blanket(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let l = convention::ident(minted::BLANKET_PARAM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let infer_type = convention::ident(kernel::INFER_TYPE, span);
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let type_atb = convention::ident(kernel::TYPE_ATB, span);

    // `type Univ = <L as AsTrait>::{coord}` (the level parameter) or the
    // constant — the level is carried by the blanket through the projection.
    let univ = match &plan.level {
        ZLevel::Const { name, span: lspan } => {
            let lx = convention::ident(name, *lspan);
            quote_spanned! { *lspan => #dtt::#lx }
        }
        ZLevel::Coord { name, span: lspan } => {
            let _ = lspan;
            quote_spanned! { name.span() => <#l as #as_trait> :: #name }
        }
    };
    // `type Type = AsType<..>` — every coordinate projected off the blanket.
    let coord_args: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { c.span => <#l as #as_trait> :: #n }
        })
        .collect();
    let ty = as_type_app(&coord_args, span);

    spans::item(
        span,
        quote_spanned! { span =>
            impl<#l : #as_trait> #dtt::#infer_type for #l {
                type #univ_atb = #univ;
                type #type_atb = #ty;
            }
        },
    )
}

/// per-ctor `impl dtt::InferType for Ctor<..>` — the p07 Nat fallback
/// (concrete-headed; always orphan-legal). **The post-split policy for
/// EVERY user-crate zenum** (E0210, the T4 finding): the p06 blanket is
/// orphan-blocked in the user crate, so a coordinated domain's members
/// take their typing judgements per ctor too; the [T4 finding] comment
/// comes along for the coordinated case.
fn per_ctor_implants(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let dtt = convention::ident(kernel::CRATE, span);
    let infer_type = convention::ident(kernel::INFER_TYPE, span);
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let type_atb = convention::ident(kernel::TYPE_ATB, span);
    let univ = match &plan.level {
        ZLevel::Const { name, span: lspan } => {
            let lx = convention::ident(name, *lspan);
            quote_spanned! { *lspan => #dtt::#lx }
        }
        ZLevel::Coord { name, .. } => quote_spanned! { name.span() => #name },
    };
    let coord_args: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { c.span => #n }
        })
        .collect();
    let ty = as_type_app(&coord_args, span);

    // a coordinated domain's implant generics spell kernel names at the
    // domain root — the root import the golden carried (p07:88's
    // `use crate::univ::{Type, TypeCheck, Univ};`, live here).
    let mut used: BTreeSet<String> = BTreeSet::new();
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.param_bound));
    for c in &plan.ctors {
        scan_bounds(&mut used, bindings(c).map(|(_, _, b)| &b.implant));
    }
    let root_use = dtt_use(&used, span);

    let mut out = TokenStream::new();
    out.extend(root_use);
    for c in &plan.ctors {
        let c_span = c.span;
        // the implant generics: the coords (bounded) then the bindings.
        let mut gens: Vec<TokenStream> = plan
            .coords
            .iter()
            .map(|co| {
                let n = &co.name;
                let b = bound_tokens(&co.param_bound, true);
                quote_spanned! { co.span => #n : #b }
            })
            .collect();
        for (bn, bspan, b) in bindings(c) {
            let bt = bound_tokens(&b.implant, true);
            gens.push(quote_spanned! { bspan => #bn : #bt });
        }
        let generics = if gens.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { c_span => <#(#gens),*> }
        };
        let self_ty = ctor_point(c, c_span, false);
        out.extend(spans::item(
            c_span,
            quote_spanned! { c_span =>
                impl #generics #dtt::#infer_type for #self_ty {
                    type #univ_atb = #univ;
                    type #type_atb = #ty;
                }
            },
        ));
    }
    out
}

// ── elim ──

fn elim_mod(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(modules::ELIM, span);
    let body = elim_body(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #m {
                #body
            }
        },
    )
}

fn elim_body(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);

    // the imports: the fiber ATBs (`Type<Self::OutU>` / `Prop`) + the
    // motive params + the GAT arg bounds.
    let mut used: BTreeSet<String> = BTreeSet::new();
    used.insert(kernel::TYPE.to_string());
    used.insert(kernel::PROP.to_string());
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.param_bound));
    for c in &plan.ctors {
        scan_bounds(&mut used, bindings(c).map(|(_, _, b)| &b.gat));
    }
    let dtt_use = dtt_use(&used, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
        #dtt_use
    };

    let type_hooks = type_hook_items(plan);
    let prop_hooks = prop_hook_items(plan);
    let type_motive = motive_trait(plan, Sort::Type);
    let prop_motive = motive_trait(plan, Sort::Prop);
    let type_ind_struct = ind_struct(plan, Sort::Type);
    let prop_ind_struct = ind_struct(plan, Sort::Prop);
    let prop_ind_total = prop_ind_total_hook(plan);
    let type_ind_hooks = type_ind_hook_items(plan);

    quote_spanned! { span =>
        #uses
        #type_hooks
        #prop_hooks
        #type_motive
        #prop_motive
        #type_ind_struct
        #prop_ind_struct
        #prop_ind_total
        #type_ind_hooks
    }
}

/// The two-sort machinery: Type-side names vs Prop-side names.
#[derive(Copy, Clone, PartialEq)]
enum Sort {
    Type,
    Prop,
}

impl Sort {
    fn family(self, span: Span) -> Ident {
        convention::ident(
            match self {
                Sort::Type => traits::TYPE_FAMILY,
                Sort::Prop => traits::PROP_FAMILY,
            },
            span,
        )
    }
    fn motive(self, span: Span) -> Ident {
        convention::ident(
            match self {
                Sort::Type => traits::TYPE_MOTIVE,
                Sort::Prop => traits::PROP_MOTIVE,
            },
            span,
        )
    }
    fn ind(self, span: Span) -> Ident {
        convention::ident(
            match self {
                Sort::Type => traits::TYPE_IND,
                Sort::Prop => traits::PROP_IND,
            },
            span,
        )
    }
    /// the fiber ATB: `Type` (the TypeFamily hook's total space) / `Prop`.
    fn fiber(self, span: Span) -> Ident {
        convention::ident(
            match self {
                Sort::Type => kernel::TYPE_ATB,
                Sort::Prop => kernel::PROP_ATB,
            },
            span,
        )
    }
}

/// The Type hook: `TypeFamily<P: super::AsTrait>: dtt::TypeFamily<InU = ..>`
/// + the total-space ATB `type Type: Type<Self::OutU>;` (the p16 extension).
fn type_hook_items(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let p = convention::ident(minted::POINT_PARAM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let kernel_family = convention::ident(kernel::TYPE_FAMILY, span);
    let in_u = convention::ident(kernel::IN_U, span);
    let out_u = convention::ident(kernel::OUT_U, span);
    let type_t = convention::ident(kernel::TYPE, span);
    let fiber = convention::ident(kernel::TYPE_ATB, span);
    let family = convention::ident(traits::TYPE_FAMILY, span);
    let inu = hook_inu(plan, span);
    spans::item(
        span,
        quote_spanned! { span =>
            pub trait #family <#p : super::#as_trait>
                : #dtt::#kernel_family <#in_u = #inu>
            {
                type #fiber : #type_t <Self :: #out_u>;
            }
        },
    )
}

/// The Prop hook: the p11 no-large-elimination guard — the output ATB is
/// `type Prop: Prop;` (p15:386's spelling).
fn prop_hook_items(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let p = convention::ident(minted::POINT_PARAM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let kernel_family = convention::ident(kernel::PROP_FAMILY, span);
    let in_u = convention::ident(kernel::IN_U, span);
    let prop_atb = convention::ident(kernel::PROP_ATB, span);
    let prop_t = convention::ident(kernel::PROP, span);
    let family = convention::ident(traits::PROP_FAMILY, span);
    let inu = hook_inu(plan, span);
    spans::item(
        span,
        quote_spanned! { span =>
            pub trait #family <#p : super::#as_trait>
                : #dtt::#kernel_family <#in_u = #inu>
            {
                type #prop_atb : #prop_t;
            }
        },
    )
}

/// The hook's `InU` binding: the scrutinee's level — `<P as
/// super::AsTrait>::{coord}` (p07:169) or the fixed constant (p07:378).
fn hook_inu(plan: &ZenumPlan, span: Span) -> TokenStream {
    let p = convention::ident(minted::POINT_PARAM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let sup = convention::ident(user::SUPER, span);
    match &plan.level {
        ZLevel::Const { name, span: lspan } => {
            let dtt = convention::ident(kernel::CRATE, *lspan);
            let lx = convention::ident(name, *lspan);
            quote_spanned! { *lspan => #dtt::#lx }
        }
        ZLevel::Coord { name, span: lspan } => {
            let _ = lspan;
            quote_spanned! { name.span() => <#p as #sup :: #as_trait> :: #name }
        }
    }
}

/// `{Sort}Motive` — coords as TRAIT params (p13 fix 2), one GAT per ctor
/// with the ctor's binding args as GAT params and an `IH_{arg}` GAT param
/// per recursive arg (p16:166-171).
fn motive_trait(plan: &ZenumPlan, sort: Sort) -> TokenStream {
    let span = plan.span;
    let motive_t = sort.motive(span);
    let family = sort.family(span);
    let params = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.param_bound, true);
            quote_spanned! { c.span => #n : #b }
        })
        .collect::<Vec<_>>();
    let generics = if params.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => <#(#params),*> }
    };

    let mut gats = TokenStream::new();
    for c in &plan.ctors {
        // the GAT args: the ctor's bindings + the IH params.
        let mut gat_args: Vec<TokenStream> = bindings(c)
            .map(|(name, bspan, b)| {
                let bt = bound_tokens(&b.gat, true);
                quote_spanned! { bspan => #name : #bt }
            })
            .collect();
        for (name, bspan) in recursive_args(c) {
            let ih = convention::minted::ih(&name.to_string(), bspan);
            let arg = name.clone();
            gat_args.push(quote_spanned! { bspan => #ih : #family <#arg> });
        }
        let gat_list = if gat_args.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { c.span => <#(#gat_args),*> }
        };
        let point = ctor_point(c, c.span, true);
        let ctor_name = &c.name;
        gats.extend(spans::item(
            c.span,
            quote_spanned! { c.span => type #ctor_name #gat_list : #family <#point>; },
        ));
    }

    spans::item(
        span,
        quote_spanned! { span =>
            // the `IH_{arg}` params are the convention's fixed rule
            // (minted::IH — p13:582/p16:168); the lint disagrees with the
            // probes' spelling — the golden wins.
            #[allow(non_camel_case_types)]
            pub trait #motive_t #generics {
                #gats
            }
        },
    )
}

/// `{Sort}Ind` — the eliminator terms (p13:585's bounded spelling when the
/// motive has no params; p13:728's bare carrier when it does).
fn ind_struct(plan: &ZenumPlan, sort: Sort) -> TokenStream {
    let span = plan.span;
    let ind = sort.ind(span);
    let m = convention::ident(minted::MOTIVE_PARAM, span);
    let p = convention::ident(minted::POINT_PARAM, span);
    let motive_t = sort.motive(span);
    let sup = convention::ident(user::SUPER, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let generics = if plan.coords.is_empty() {
        quote_spanned! { span => <#m : #motive_t, #p : #sup :: #as_trait> }
    } else {
        quote_spanned! { span => <#m, #p> }
    };
    spans::item(
        span,
        quote_spanned! { span =>
            pub struct #ind #generics (#phantom <fn (#m, #p)>);
        },
    )
}

/// PropInd's kernel hook stays TOTAL (PropFamily has no output ATB — the
/// guard; p15:417-422): `impl<M, P: super::AsTrait> dtt::PropFamily for
/// PropInd<M, P> { type InU = ..; }`. The motive param carries the
/// PropMotive bound exactly when the Ind struct does (the telescope-less
/// Nat form's bounded struct — p15:404; a coordinated domain's bare
/// struct cannot take it there: the bound's trait params would sit in
/// unconstrained position, E0207).
fn prop_ind_total_hook(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(minted::MOTIVE_PARAM, span);
    let p = convention::ident(minted::POINT_PARAM, span);
    let sup = convention::ident(user::SUPER, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let kernel_family = convention::ident(kernel::PROP_FAMILY, span);
    let in_u = convention::ident(kernel::IN_U, span);
    let prop_ind = convention::ident(traits::PROP_IND, span);
    let prop_motive = convention::ident(traits::PROP_MOTIVE, span);
    let inu = hook_inu(plan, span);
    let generics = if plan.coords.is_empty() {
        quote_spanned! { span => <#m : #prop_motive, #p : #sup :: #as_trait> }
    } else {
        quote_spanned! { span => <#m, #p : #sup :: #as_trait> }
    };
    spans::item(
        span,
        quote_spanned! { span =>
            impl #generics #dtt::#kernel_family for #prop_ind <#m, #p> {
                type #in_u = #inu;
            }
        },
    )
}

/// TypeInd's kernel hooks are CTOR-KEYED: the fiber level (OutU) is
/// motive-dependent, so each key projects it through the motive's GAT
/// (p15's Lambda-keyed deviation 3, one key per ctor); the recursive keys
/// carry the recursion clause (the p16 TMD-impl cascade).
fn type_ind_hook_items(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(minted::MOTIVE_PARAM, span);
    let sup = convention::ident(user::SUPER, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let kernel_family = convention::ident(kernel::TYPE_FAMILY, span);
    let in_u = convention::ident(kernel::IN_U, span);
    let out_u = convention::ident(kernel::OUT_U, span);
    let type_ind = convention::ident(traits::TYPE_IND, span);
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);

    let motive_head = motive_head(&type_motive, &plan.coords, span);

    let mut out = TokenStream::new();
    for c in &plan.ctors {
        let c_span = c.span;
        // the generics: M + the coords + the ctor's bindings (the GAT
        // instantiation's own bounds).
        let mut gens: Vec<TokenStream> = Vec::new();
        if plan.coords.is_empty() {
            gens.push(quote_spanned! { span => #m : #type_motive });
        } else {
            gens.push(quote_spanned! { span => #m : #motive_head });
        }
        for co in &plan.coords {
            let n = &co.name;
            let b = bound_tokens(&co.param_bound, true);
            gens.push(quote_spanned! { co.span => #n : #b });
        }
        for (bn, bspan, b) in bindings(c) {
            let bt = bound_tokens(&b.gat, true);
            gens.push(quote_spanned! { bspan => #bn : #bt });
        }
        let generics = quote_spanned! { c_span => <#(#gens),*> };

        // the recursion clauses (one per recursive arg — p13:598's shape).
        let clauses = recursion_clauses(c, span, Sort::Type);
        let where_clause = if clauses.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { c_span => where #clauses }
        };

        // InU takes the ctor point's level; OutU projects through the
        // motive GAT instantiated with the Ind at each recursive arg.
        let inu = match &plan.level {
            ZLevel::Const { name, span: lspan } => {
                let lx = convention::ident(name, *lspan);
                let dttc = convention::ident(kernel::CRATE, *lspan);
                quote_spanned! { *lspan => #dttc::#lx }
            }
            ZLevel::Coord { name, span: lspan } => {
                let _ = lspan;
                let point = ctor_point(c, c_span, true);
                quote_spanned! { name.span() => <#point as #sup :: #as_trait> :: #name }
            }
        };
        let ctor_name = &c.name;
        let point = ctor_point(c, c_span, true);
        let self_ty = quote_spanned! { c_span => #type_ind <#m, #point> };
        let mut gat_args: Vec<TokenStream> = bindings(c)
            .map(|(name, bspan, _)| quote_spanned! { bspan => #name })
            .collect();
        for (rarg, rspan) in recursive_args(c) {
            gat_args.push(quote_spanned! { rspan => #type_ind <#m, #rarg> });
        }
        let gat = if gat_args.is_empty() {
            quote_spanned! { c_span => <#m as #motive_head> :: #ctor_name }
        } else {
            quote_spanned! { c_span => <#m as #motive_head> :: #ctor_name <#(#gat_args),*> }
        };
        let outu = quote_spanned! { c_span => <#gat as #dtt::#kernel_family> :: #out_u };

        out.extend(spans::item(
            c_span,
            quote_spanned! { c_span =>
                impl #generics #dtt::#kernel_family for #self_ty
                #where_clause
                {
                    type #in_u = #inu;
                    type #out_u = #outu;
                }
            },
        ));
    }
    out
}

/// The recursion clauses: `where {Sort}Ind<M, {arg}>: {Sort}Family<{arg}>`
/// per recursive ctor arg (the spec's clause; p13:598/p07:479).
fn recursion_clauses(c: &ZCtor, span: Span, sort: Sort) -> TokenStream {
    let m = convention::ident(minted::MOTIVE_PARAM, span);
    let ind = sort.ind(span);
    let family = sort.family(span);
    let clauses: Vec<TokenStream> = recursive_args(c)
        .into_iter()
        .map(|(arg, aspan)| {
            let _ = aspan;
            quote_spanned! { arg.span() => #ind <#m, #arg> : #family <#arg> }
        })
        .collect();
    if clauses.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => #(#clauses),* }
    }
}

// ── conv ──

fn conv_mod(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(modules::CONV, span);
    let body = conv_body(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #m {
                #body
            }
        },
    )
}

fn conv_body(plan: &ZenumPlan) -> TokenStream {
    let span = plan.span;
    let elim_m = convention::ident(modules::ELIM, span);
    let type_family = convention::ident(traits::TYPE_FAMILY, span);
    let type_ind = convention::ident(traits::TYPE_IND, span);
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);
    let prop_family = convention::ident(traits::PROP_FAMILY, span);
    let prop_ind = convention::ident(traits::PROP_IND, span);
    let prop_motive = convention::ident(traits::PROP_MOTIVE, span);
    let sup = convention::ident(user::SUPER, span);
    let use_elim = quote_spanned! { span =>
        use #sup :: #elim_m::{#prop_family, #prop_ind, #prop_motive, #type_family, #type_ind, #type_motive};
    };

    // the imports: the kernel names the routing generics spell unqualified.
    let mut used: BTreeSet<String> = BTreeSet::new();
    scan_bounds(&mut used, plan.coords.iter().map(|c| &c.param_bound));
    for c in &plan.ctors {
        scan_bounds(&mut used, bindings(c).map(|(_, _, b)| &b.gat));
    }
    let dtt_use = dtt_use(&used, span);

    let type_routing = routing_impls(plan, Sort::Type);
    let prop_routing = routing_impls(plan, Sort::Prop);

    quote_spanned! { span =>
        #use_elim
        #dtt_use
        #type_routing
        #prop_routing
    }
}

/// The ctor-keyed routing impls — the double projection (p13 fix 1:
/// `type {fiber} = <<M as Motive>::Ctor<..> as Family<Ctor<..>>>::{fiber}`)
/// with the recursion clause as a where-clause (the p07 pattern).
fn routing_impls(plan: &ZenumPlan, sort: Sort) -> TokenStream {
    let span = plan.span;
    let m = convention::ident(minted::MOTIVE_PARAM, span);
    let family = sort.family(span);
    let ind = sort.ind(span);
    let motive_t = sort.motive(span);
    let fiber = sort.fiber(span);
    let motive_head = motive_head(&motive_t, &plan.coords, span);

    let mut out = TokenStream::new();
    for c in &plan.ctors {
        let c_span = c.span;
        // the generics: M + the coords + the ctor's bindings.
        let mut gens: Vec<TokenStream> = Vec::new();
        if plan.coords.is_empty() {
            gens.push(quote_spanned! { span => #m : #motive_t });
        } else {
            gens.push(quote_spanned! { span => #m : #motive_head });
        }
        for co in &plan.coords {
            let n = &co.name;
            let b = bound_tokens(&co.param_bound, true);
            gens.push(quote_spanned! { co.span => #n : #b });
        }
        for (bn, bspan, b) in bindings(c) {
            let bt = bound_tokens(&b.gat, true);
            gens.push(quote_spanned! { bspan => #bn : #bt });
        }
        let generics = quote_spanned! { c_span => <#(#gens),*> };

        let clauses = recursion_clauses(c, span, sort);
        let where_clause = if clauses.is_empty() {
            TokenStream::new()
        } else {
            quote_spanned! { c_span => where #clauses }
        };

        let point = ctor_point(c, c_span, true);
        let trait_ref = quote_spanned! { c_span => #family <#point> };
        let self_ty = quote_spanned! { c_span => #ind <#m, #point> };

        // the motive GAT, instantiated with the Ind at each recursive arg.
        let ctor_name = &c.name;
        let mut gat_args: Vec<TokenStream> = bindings(c)
            .map(|(name, bspan, _)| quote_spanned! { bspan => #name })
            .collect();
        for (rarg, rspan) in recursive_args(c) {
            gat_args.push(quote_spanned! { rspan => #ind <#m, #rarg> });
        }
        let gat = if gat_args.is_empty() {
            quote_spanned! { c_span => <#m as #motive_head> :: #ctor_name }
        } else {
            quote_spanned! { c_span => <#m as #motive_head> :: #ctor_name <#(#gat_args),*> }
        };
        // the double projection — the fixed conv routing (p13 fix 1).
        let value = quote_spanned! { c_span => <#gat as #family <#point>> :: #fiber };

        out.extend(spans::item(
            c_span,
            quote_spanned! { c_span =>
                impl #generics #trait_ref for #self_ty
                #where_clause
                {
                    type #fiber = #value;
                }
            },
        ));
    }
    out
}
