//! PHASE 4 (the decl zfn slice) — the plan printer. The probe-16 ListBinOp
//! emission (the coord-scheme Pi, spelling 2 — the witness-in-record
//! domain), stamped verbatim in shape:
//!
//! - the root: the phantom `TypeMotive` (open — the Pi has one intro form,
//!   so no motive ceremony), the decl `TypeFamily` over `Domain` points
//!   (open — bodies impl at ctor-keyed points), and `TypeMotiveDomain` —
//!   **`+ Sized` is law 19, MANDATORY** (the ATB bound
//!   `TypeFamily<U, T, Self>` mentions the trait's own `Self`;
//!   tmp/probe-16/err-pos-pass1-specform.txt's rustc-suggested fix);
//! - formation: the `Domain` record (the term-arg telescope as ATBs), the
//!   **RAW** `InU` fold alias (never pre-normalized — rustc reduces it via
//!   the reflexive `LMax` blanket), `AsType` with
//!   `impl Type<InU<..>>` + `InferUniv{Univ = InU<..>}`, `Gate`/sealed,
//!   `AsTrait: Gate + TypeCheck<AsType<Self::U, Self::T>>` with the
//!   `{U, T, M}` ATBs and `Compute<Input:
//!   TypeMotiveDomain<Self::U, Self::T, Self::M>>: {codomain}`;
//! - intro: `Interface` (mirroring AsTrait), `Lambda<I>` with
//!   `InferType{Univ = InU<..>; Type = AsType<..>}` and the `AsTrait`
//!   blanket forwarding `Compute` — **ZERO where-clauses on either** (the
//!   p14 ride is dead under the coord scheme; the rides ledger is empty
//!   for coord-scheme folds, and a non-empty ledger — the law-3 machinery
//!   — attaches exactly its rides);
//! - the root `Apply` alias (β — the E0091-safe spelling).
//!
//! Every decision was made in `analyze/telescope.rs` +
//! `analyze/level_fold.rs` and landed in the plan; this file only stamps
//! the template (full_project §`dtt-macros`).

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention::{self, carrier, kernel, members, minted, modules, traits};
use crate::emit::shared;
use crate::emit::spans;
use crate::plan::decl_zfn::{DeclZfnPlan, PiCoord};
use crate::plan::zstruct::SiteBound;

/// The decl zfn emission — `plan -> TokenStream`, nothing else.
pub(crate) fn emit(plan: &DeclZfnPlan) -> TokenStream {
    let span = plan.span;
    let name = &plan.name;

    let sealed = shared::sealed_mod(span);
    let type_motive = type_motive_trait(span);
    let type_family = type_family_trait(plan);
    let tmd = type_motive_domain_trait(plan);
    let formation = formation_mod(plan);
    let intro = intro_mod(plan);
    let apply = apply_alias(span);

    let formation_m = convention::ident(modules::FORMATION, span);
    let intro_m = convention::ident(modules::INTRO, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let as_type = convention::ident(traits::AS_TYPE, span);
    let interface = convention::ident(traits::INTERFACE, span);
    let lambda = convention::ident(traits::LAMBDA, span);

    // the root imports: exactly the kernel names the root's traits spell
    // unqualified (the golden's style, p16:251's set trimmed to its users).
    let root_use = dtt_use(&[kernel::TYPE, kernel::UNIV], span);

    spans::item(
        span,
        quote_spanned! { span =>
            // Domain modules are PascalCase (the convention: `ListBinOp`) —
            // the probes ran under file-level allows.
            #[allow(non_snake_case)]
            pub mod #name {
                #root_use
                #sealed
                #type_motive
                #type_family
                #tmd
                #formation
                pub use #formation_m::{#as_trait, #as_type};
                #intro
                pub use #intro_m::{#interface, #lambda};
                #apply
            }
        },
    )
}

// ── the small stamps ──

/// `use dtt::{A, B};` — the golden's unqualified style (the module imports
/// exactly the kernel names it spells unqualified).
fn dtt_use(names: &[&str], span: Span) -> TokenStream {
    let dtt = convention::ident(kernel::CRATE, span);
    let idents: Vec<Ident> = names.iter().map(|n| convention::ident(n, span)).collect();
    quote_spanned! { span => use #dtt::{#(#idents),*}; }
}

/// `<U: Univ, T: Type<U>>` — the coords as trait/struct params.
fn coord_params(coords: &[PiCoord], bound_of: impl Fn(&PiCoord) -> &SiteBound) -> TokenStream {
    if coords.is_empty() {
        return TokenStream::new();
    }
    let span = coords[0].span;
    let params = coords.iter().map(|c| {
        let n = &c.name;
        let b = bound_tokens(bound_of(c));
        quote_spanned! { c.span => #n : #b }
    });
    quote_spanned! { span => <#(#params),*> }
}

/// Print a resolved bound — the `+`-chain with the args attaching to the
/// last entry, the kernel paths unqualified (the module's `use dtt::{..}`
/// covers them; the golden's imported style).
fn bound_tokens(b: &SiteBound) -> TokenStream {
    let span = b.span;
    let paths = b
        .chain
        .iter()
        .map(|c| shared::path(&strip_dtt(c), span))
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
        let args = b.args.iter().map(|a| shared::site_arg(a));
        quote_spanned! { span => #head <#(#args),*> }
    }
}

/// Drop the leading `dtt::` from a kernel path (the module imports the
/// kernel names it spells unqualified).
fn strip_dtt(segments: &[Ident]) -> Vec<Ident> {
    if segments.len() >= 2 && segments[0].to_string() == kernel::CRATE {
        segments[1..].to_vec()
    } else {
        segments.to_vec()
    }
}

/// The plain coord mentions — `U, T` (the Domain/TMD/TypeFamily param
/// sites; the InU/AsType/Domain applications).
fn coord_names(coords: &[PiCoord]) -> Vec<Ident> {
    coords.iter().map(|c| c.name.clone()).collect()
}

/// `Self::U, Self::T, Self::M` — the coord ATB mentions plus the minted `M`
/// (the Compute GAT's `TypeMotiveDomain<..>` bound).
fn self_mentions(coords: &[PiCoord], span: Span) -> Vec<TokenStream> {
    let mut out: Vec<TokenStream> = coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { c.span => Self :: #n }
        })
        .collect();
    let m = convention::ident(minted::M, span);
    out.push(quote_spanned! { span => Self :: #m });
    out
}

/// `super::TypeMotiveDomain<Self::U, Self::T, Self::M>` — the Compute GAT's
/// Input bound (p16:306/321).
fn tmd_input_bound(coords: &[PiCoord], span: Span) -> TokenStream {
    let sup = convention::ident(convention::user::SUPER, span);
    let tmd = convention::ident(traits::TYPE_MOTIVE_DOMAIN, span);
    let args = self_mentions(coords, span);
    quote_spanned! { span => #sup :: #tmd <#(#args),*> }
}

/// `{name}<{plain args}>` — an alias/former applied to the coords.
fn applied(name: &Ident, coords: &[PiCoord], span: Span) -> TokenStream {
    let args = coord_names(coords);
    if args.is_empty() {
        quote_spanned! { span => #name }
    } else {
        quote_spanned! { span => #name <#(#args),*> }
    }
}

/// The rides ledger as a where-clause — `where {ride}, {ride}`. Empty for
/// the coord-scheme folds (the golden's zero where-clauses); the law-3
/// machinery for the param-vs-param shapes.
fn rides_where(plan: &DeclZfnPlan, span: Span) -> TokenStream {
    if plan.fold.rides.is_empty() {
        TokenStream::new()
    } else {
        let rides = plan.fold.rides.iter().map(|r| shared::ride(r));
        quote_spanned! { span => where #(#rides),* }
    }
}

/// `InU<{args}>` at a qualified site — `super::formation::InU<..>` /
/// `super::formation::AsType<..>`, the args projected off `I`.
fn formation_app(
    what: &Ident,
    projs: &[TokenStream],
    span: Span,
) -> TokenStream {
    let sup = convention::ident(convention::user::SUPER, span);
    let formation_m = convention::ident(modules::FORMATION, span);
    if projs.is_empty() {
        quote_spanned! { span => #sup :: #formation_m :: #what }
    } else {
        quote_spanned! { span => #sup :: #formation_m :: #what <#(#projs),*> }
    }
}

// ── the root items ──

/// `pub trait TypeMotive {}` — the phantom key, OPEN (bodies mint their
/// own; the Pi has one intro form → no motive ceremony, the zstruct
/// no-Motive ruling inherited).
fn type_motive_trait(span: Span) -> TokenStream {
    let t = convention::ident(traits::TYPE_MOTIVE, span);
    spans::item(span, quote_spanned! { span => pub trait #t {} })
}

/// `pub trait TypeFamily<U, T, Input: Domain<U, T>> { type Out: {codomain}; }`
/// — the decl family over Domain points (open — bodies impl at ctor-keyed
/// points; the arm RHS lives there, T6).
fn type_family_trait(plan: &DeclZfnPlan) -> TokenStream {
    let span = plan.span;
    let family = convention::ident(traits::TYPE_FAMILY, span);
    let out = convention::ident("Out", span);
    let input = convention::ident(minted::INPUT, span);
    // ONE generics list: the coords, then the Domain point param.
    let mut params: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.param_bound);
            quote_spanned! { c.span => #n : #b }
        })
        .collect();
    let domain = formation_domain_app(&plan.coords, span);
    params.push(quote_spanned! { span => #input : #domain });
    let codomain = bound_tokens(&plan.codomain.plain);
    spans::item(
        plan.codomain.span,
        quote_spanned! { span =>
            pub trait #family <#(#params),*> {
                type #out : #codomain;
            }
        },
    )
}

/// `formation::Domain<{coords}>` — the record's qualified mention.
fn formation_domain_app(coords: &[PiCoord], span: Span) -> TokenStream {
    let formation_m = convention::ident(modules::FORMATION, span);
    let domain = convention::ident(traits::DOMAIN, span);
    let names = coord_names(coords);
    if names.is_empty() {
        quote_spanned! { span => #formation_m :: #domain }
    } else {
        quote_spanned! { span => #formation_m :: #domain <#(#names),*> }
    }
}

/// `pub trait TypeMotiveDomain<U, T, M: TypeMotive>: Domain<U, T> + Sized
/// { type TypeInd: TypeFamily<U, T, Self>; }` — the witnessed domain
/// (spelling 2: the ATB carries the per-point eliminator membership; ATB
/// bounds are IMPLIED, law 18 — the Interface's Compute value, the double
/// projection over this ATB, is total by construction). **The `+ Sized` is
/// law 19 — mandatory** (the ATB bound's trait args mention the trait's
/// own `Self`).
fn type_motive_domain_trait(plan: &DeclZfnPlan) -> TokenStream {
    let span = plan.span;
    let tmd = convention::ident(traits::TYPE_MOTIVE_DOMAIN, span);
    let type_ind = convention::ident(traits::TYPE_IND, span);
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);
    let family = convention::ident(traits::TYPE_FAMILY, span);
    let m = convention::ident(minted::M, span);
    let sized = convention::ident("Sized", span);

    let mut params: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.param_bound);
            quote_spanned! { c.span => #n : #b }
        })
        .collect();
    params.push(quote_spanned! { span => #m : #type_motive });
    let domain = formation_domain_app(&plan.coords, span);

    let mut family_args = coord_names(&plan.coords);
    family_args.push(convention::ident("Self", span));
    spans::item(
        span,
        quote_spanned! { span =>
            pub trait #tmd <#(#params),*> : #domain + #sized {
                type #type_ind : #family <#(#family_args),*>;
            }
        },
    )
}

// ── formation ──

fn formation_mod(plan: &DeclZfnPlan) -> TokenStream {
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

fn formation_body(plan: &DeclZfnPlan) -> TokenStream {
    let span = plan.span;
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
    };
    // InferUniv (its impl), Type (the Domain/AsType params and the Type
    // impl), TypeCheck (the AsTrait supertrait), Univ (the params).
    let dtt_imports = dtt_use(
        &[kernel::INFER_UNIV, kernel::TYPE, kernel::TYPE_CHECK, kernel::UNIV],
        span,
    );

    // the term telescope — the record: the coords as trait params, the term
    // args as ATBs (the golden's layout, p16:284-287).
    let domain = convention::ident(traits::DOMAIN, span);
    let domain_params = coord_params(&plan.coords, |c| &c.param_bound);
    let field_atbs = plan
        .fields
        .iter()
        .map(|f| {
            let n = &f.name;
            let b = bound_tokens(&f.bound);
            spans::item(f.span, quote_spanned! { f.span => type #n : #b; })
        })
        .collect::<TokenStream>();
    let domain_trait = spans::item(
        span,
        quote_spanned! { span =>
            pub trait #domain #domain_params {
                #field_atbs
            }
        },
    );

    // the RAW macro-syntactic fold — NEVER normalized by the macro; rustc
    // reduces it (the reflexive `LMax` blanket is load-bearing, FINDINGS
    // §1). Fully-qualified kernel heads — the golden's alias-body spelling
    // (p16:293's `crate::univ::Max<..>`, `crate::univ::OfType<..>`).
    let in_u = convention::ident(minted::IN_U, span);
    let tree = shared::level_tree(&plan.fold.tree);
    let in_u_alias = spans::item(
        span,
        quote_spanned! { span =>
            pub type #in_u #domain_params = #tree;
        },
    );

    // AsType: the coords as bounded params, the fn-pointer carrier
    // (emission law 14 — no `?Sized` hazards).
    let as_type = convention::ident(traits::AS_TYPE, span);
    let coords = coord_names(&plan.coords);
    let carrier_ty = if coords.is_empty() {
        quote_spanned! { span => fn () }
    } else {
        quote_spanned! { span => fn () -> (#(#coords),*) }
    };
    let as_type_struct = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #as_type #domain_params (#phantom <#carrier_ty>);
        },
    );

    // InferUniv + the Type impl — both at the RAW fold, both carrying the
    // rides ledger (empty for the coord-scheme folds — zero where-clauses).
    let infer_univ = convention::ident(kernel::INFER_UNIV, span);
    let type_t = convention::ident(kernel::TYPE, span);
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let in_u_app = applied(&in_u, &plan.coords, span);
    let as_type_app = applied(&as_type, &plan.coords, span);
    let rides = rides_where(plan, span);
    let infer_univ_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl #domain_params #infer_univ for #as_type_app
            #rides
            {
                type #univ_atb = #in_u_app;
            }
        },
    );
    let type_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl #domain_params #type_t < #in_u_app > for #as_type_app
            #rides
            {}
        },
    );

    // Gate + AsTrait: the coords as ATBs (`Self::`-mentions) + the minted
    // `M`, the TypeCheck supertrait, and `Compute` (the elimination GAT).
    let gate = shared::gate(span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let gate_i = convention::ident(traits::GATE, span);
    let type_check = convention::ident(kernel::TYPE_CHECK, span);
    let compute = convention::ident(traits::COMPUTE, span);
    let input = convention::ident(minted::INPUT, span);
    let m = convention::ident(minted::M, span);
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);
    let sup = convention::ident(convention::user::SUPER, span);

    let mut atbs: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.atb_bound);
            spans::item(c.span, quote_spanned! { c.span => type #n : #b; })
        })
        .collect();
    atbs.push(spans::item(
        span,
        quote_spanned! { span => type #m : #sup :: #type_motive; },
    ));
    let atbs = atbs.into_iter().collect::<TokenStream>();

    // the TypeCheck supertrait's argument: `AsType<Self::U, Self::T>`.
    let coord_selves: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            quote_spanned! { c.span => Self :: #n }
        })
        .collect();
    let as_type_self = if coord_selves.is_empty() {
        quote_spanned! { span => #as_type }
    } else {
        quote_spanned! { span => #as_type <#(#coord_selves),*> }
    };
    let input_bound = tmd_input_bound(&plan.coords, span);
    let codomain = bound_tokens(&plan.codomain.atb);
    let compute_gat = spans::item(
        plan.codomain.span,
        quote_spanned! { span =>
            type #compute < #input : #input_bound > : #codomain;
        },
    );
    let as_trait_item = spans::item(
        span,
        quote_spanned! { span =>
            pub trait #as_trait : #gate_i + #type_check < #as_type_self > {
                #atbs
                #compute_gat
            }
        },
    );

    quote_spanned! { span =>
        #uses
        #dtt_imports
        #domain_trait
        #in_u_alias
        #as_type_struct
        #infer_univ_impl
        #type_impl
        #gate
        #as_trait_item
    }
}

// ── intro ──

fn intro_mod(plan: &DeclZfnPlan) -> TokenStream {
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

fn intro_body(plan: &DeclZfnPlan) -> TokenStream {
    let span = plan.span;
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
    };
    // InferType (the blanket), Type/Univ (the Interface ATB bounds).
    let dtt_imports = dtt_use(&[kernel::INFER_TYPE, kernel::TYPE, kernel::UNIV], span);

    let sup = convention::ident(convention::user::SUPER, span);
    let formation_m = convention::ident(modules::FORMATION, span);
    let sealed = convention::ident(members::SEALED, span);
    let seal = convention::ident(members::SEAL, span);
    let gate = convention::ident(traits::GATE, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let as_type = convention::ident(traits::AS_TYPE, span);
    let in_u = convention::ident(minted::IN_U, span);
    let interface = convention::ident(traits::INTERFACE, span);
    let lambda = convention::ident(traits::LAMBDA, span);
    let lambda_i = convention::ident(minted::IFACE_PARAM, span);
    let infer_type = convention::ident(kernel::INFER_TYPE, span);
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let type_atb = convention::ident(kernel::TYPE_ATB, span);
    let compute = convention::ident(traits::COMPUTE, span);
    let input = convention::ident(minted::INPUT, span);
    let m = convention::ident(minted::M, span);
    let type_motive = convention::ident(traits::TYPE_MOTIVE, span);

    // Interface — mirroring AsTrait: the coord ATBs + the minted `M` +
    // Compute (no gate, no TypeCheck — open membership is the door).
    let mut iface_atbs: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let b = bound_tokens(&c.atb_bound);
            spans::item(c.span, quote_spanned! { c.span => type #n : #b; })
        })
        .collect();
    iface_atbs.push(spans::item(
        span,
        quote_spanned! { span => type #m : #sup :: #type_motive; },
    ));
    let iface_atbs = iface_atbs.into_iter().collect::<TokenStream>();
    let input_bound = tmd_input_bound(&plan.coords, span);
    let codomain = bound_tokens(&plan.codomain.atb);
    let interface_trait = spans::item(
        span,
        quote_spanned! { span =>
            pub trait #interface {
                #iface_atbs
                type #compute < #input : #input_bound > : #codomain;
            }
        },
    );

    // Lambda — CLOSED, never argument-indexed (p16:324); the fn-pointer
    // carrier (law 14).
    let lambda_ty = quote_spanned! { span => #lambda < #lambda_i > };
    let lambda_struct = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #lambda < #lambda_i : #interface > (#phantom < fn (#lambda_i) >);
        },
    );

    // the Interface projections: `<I as Interface>::{coord}` — the fold and
    // the blanket ride through them.
    let proj = |name: &Ident| {
        let nspan = name.span();
        quote_spanned! { nspan => < #lambda_i as #interface > :: #name }
    };
    let coord_projs: Vec<TokenStream> = plan.coords.iter().map(|c| proj(&c.name)).collect();

    // the four implants — Seal, Gate, InferType, the AsTrait blanket.
    // ZERO where-clauses beyond the ledger (empty for coord-scheme folds:
    // no Succ node in the coord fold, the p14 LSucc ride is DEAD).
    let rides = rides_where(plan, span);
    let seal_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl < #lambda_i : #interface > #sup :: #sealed :: #seal for #lambda_ty {}
        },
    );
    let gate_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl < #lambda_i : #interface > #sup :: #formation_m :: #gate for #lambda_ty {}
        },
    );
    let in_u_app = formation_app(&in_u, &coord_projs, span);
    let as_type_app = formation_app(&as_type, &coord_projs, span);
    let infer_type_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl < #lambda_i : #interface > #infer_type for #lambda_ty
            #rides
            {
                type #univ_atb = #in_u_app;
                type #type_atb = #as_type_app;
            }
        },
    );

    // the blanket: forwards U/T/M + Compute — the sole AsTrait member
    // (Λ), zero rides.
    let m_proj = proj(&m);
    let mut blanket_atbs: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            let n = &c.name;
            let p = proj(&c.name);
            spans::item(c.span, quote_spanned! { c.span => type #n = #p; })
        })
        .collect();
    blanket_atbs.push(spans::item(
        m.span(),
        quote_spanned! { m.span() => type #m = #m_proj; },
    ));
    let blanket_atbs = blanket_atbs.into_iter().collect::<TokenStream>();
    let compute_input_bound = tmd_input_bound(&plan.coords, span);
    let compute_forward = spans::item(
        span,
        quote_spanned! { span =>
            type #compute < #input : #compute_input_bound > =
                < #lambda_i as #interface > :: #compute < #input >;
        },
    );
    let blanket_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl < #lambda_i : #interface > #sup :: #formation_m :: #as_trait for #lambda_ty
            #rides
            {
                #blanket_atbs
                #compute_forward
            }
        },
    );

    quote_spanned! { span =>
        #uses
        #dtt_imports
        #interface_trait
        #lambda_struct
        #seal_impl
        #gate_impl
        #infer_type_impl
        #blanket_impl
    }
}

/// `pub type Apply<F, Input> = <F as AsTrait>::Compute<Input>;` — β (the
/// E0091-safe spelling, p16:342).
fn apply_alias(span: Span) -> TokenStream {
    let apply = convention::ident(minted::APPLY, span);
    let f = convention::ident(minted::APPLY_F, span);
    let input = convention::ident(minted::INPUT, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let compute = convention::ident(traits::COMPUTE, span);
    spans::item(
        span,
        quote_spanned! { span =>
            pub type #apply < #f , #input > = < #f as #as_trait > :: #compute < #input >;
        },
    )
}