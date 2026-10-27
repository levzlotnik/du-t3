//! PHASE 3 (the zstruct slice) — the plan printer: the probe-10 emission
//! shape (tmp/probe-10/pos.rs's `Schema`), stamped verbatim. Every decision
//! was made in `analyze/telescope.rs` and landed in the plan; this file
//! only stamps the template (full_project §`dtt-macros`).
//!
//! The shape (the golden, item by item):
//!
//! ```text
//! pub mod {Name} {
//!     mod sealed { pub trait Seal {} }       // domain root — law 1
//!     pub mod formation {                    // uses, Gate, AsType<coords> + the
//!         ...                                // Type impl + InferUniv, AsTrait (with
//!     }                                      // the TypeCheck<AsType<..>> supertrait)
//!     pub use formation::{AsTrait, AsType};
//!     pub mod intro {                        // uses, Interface (the ATB mirror),
//!         ...                                // Data<I> + Seal/Gate implants, Data's
//!     }                                      // InferType blanket, the AsTrait blanket
//!     pub use intro::{Data, Interface};      // (projections = forwarding), inherent
//!     pub mod elim {                         // forwarders (consts, fns)
//!         ...
//!     }
//!     pub use elim::TypeFamily;
//!     // mod root: the coord + field + GAT aliases, then the free fns
//! }
//! ```

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention::{self, carrier, kernel, members, minted, modules, traits};
use crate::emit::shared;
use crate::emit::spans;
use crate::plan::zstruct::{FnParam, GatArg, Member, SiteExpr, SiteExprs, ZstructPlan};

/// The zstruct emission — `plan -> TokenStream`, nothing else.
pub(crate) fn emit(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let name = &plan.name;

    let sealed = shared::sealed_mod(span);
    let formation = formation_mod(plan);
    let intro = intro_mod(plan);
    let elim = elim_mod(plan);
    let root = root_items(plan);

    let formation_m = convention::ident(modules::FORMATION, span);
    let intro_m = convention::ident(modules::INTRO, span);
    let elim_m = convention::ident(modules::ELIM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let as_type = convention::ident(traits::AS_TYPE, span);
    let interface = convention::ident(traits::INTERFACE, span);
    let data = convention::ident(traits::DATA, span);
    let type_family = convention::ident(traits::TYPE_FAMILY, span);

    spans::item(
        span,
        quote_spanned! { span =>
            // Domain modules are PascalCase (the convention: `List`,
            // `Eq`, `Schema`) — the kernel's own `Eq` module carries the
            // same allow (crates/dtt/src/lib.rs); the probes ran under
            // file-level allows.
            #[allow(non_snake_case)]
            pub mod #name {
                #sealed
                #formation
                pub use #formation_m::{#as_trait, #as_type};
                #intro
                pub use #intro_m::{#data, #interface};
                #elim
                pub use #elim_m::#type_family;
                #root
            }
        },
    )
}

// ── formation ──

fn formation_mod(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let formation_m = convention::ident(modules::FORMATION, span);
    let body = formation_body(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #formation_m {
                #body
            }
        },
    )
}

fn formation_body(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    // The golden's imports (pos.rs:603-604), minus the probe's dead `Type`
    // entry (the file ran under `allow(unused_imports)`; the emission is
    // warning-clean): `use core::marker::PhantomData;` and the two the
    // module actually spells unqualified.
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let infer_univ = convention::ident(kernel::INFER_UNIV, span);
    let type_check = convention::ident(kernel::TYPE_CHECK, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
        use #dtt::{#infer_univ, #type_check};
    };

    let gate = shared::gate(span);

    // AsType: the coords as bounded params, the fn-pointer carrier.
    let as_type = convention::ident(traits::AS_TYPE, span);
    let params = coord_params(plan);
    let generics = if plan.coords.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => <#params> }
    };
    let coord_names: Vec<&Ident> = plan.coords.iter().map(|c| &c.name).collect();
    let carrier_ty = if plan.coords.is_empty() {
        quote_spanned! { span => fn () }
    } else {
        quote_spanned! { span => fn () -> (#(#coord_names),*) }
    };
    let as_type_struct = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #as_type #generics (#phantom <#carrier_ty>);
        },
    );

    // The level, the AsType `Type<{level}>` impl and its InferUniv.
    let type_trait = convention::ident(kernel::TYPE, span);
    let level = shared::site_expr(&plan.level.as_type);
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let self_ty = if plan.coords.is_empty() {
        quote_spanned! { span => #as_type }
    } else {
        quote_spanned! { span => #as_type <#(#coord_names),*> }
    };
    let type_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl #generics #dtt::#type_trait <#level> for #self_ty {}
        },
    );
    let infer_univ_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl #generics #infer_univ for #self_ty {
                type #univ_atb = #level;
            }
        },
    );

    let as_trait = as_trait_item(plan);

    quote_spanned! { span => #uses #gate #as_type_struct #type_impl #infer_univ_impl #as_trait }
}

/// The `AsTrait` trait: `Gate + TypeCheck<AsType<Self coords>>` carrying the
/// coords and members as ATBs (bounds re-spelled with `Self::` mentions).
fn as_trait_item(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let gate = convention::ident(traits::GATE, span);
    let type_check = convention::ident(kernel::TYPE_CHECK, span);
    let as_type = convention::ident(traits::AS_TYPE, span);

    // The supertrait's carrier args: `AsType<Self::E, Self::V>`.
    let self_args: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            shared::site_expr(&SiteExpr::SelfMention {
                member: c.name.clone(),
                span: c.span,
            })
        })
        .collect();
    let supers = if plan.coords.is_empty() {
        quote_spanned! { span => #gate + #type_check <#as_type> }
    } else {
        quote_spanned! { span => #gate + #type_check <#as_type <#(#self_args),*>> }
    };

    let atbs = atb_decls(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub trait #as_trait : #supers {
                #atbs
            }
        },
    )
}

/// The ATB decls — coords first, then members, in surface order. Printed
/// verbatim by BOTH `AsTrait` and `Interface` (the golden's two bodies are
/// identical).
fn atb_decls(plan: &ZstructPlan) -> TokenStream {
    let mut out = TokenStream::new();
    for c in &plan.coords {
        let n = &c.name;
        let b = shared::site_bound(&c.atb_bound);
        out.extend(spans::item(
            c.span,
            quote_spanned! { c.span => type #n : #b; },
        ));
    }
    for m in &plan.members {
        out.extend(member_atb_decl(m));
    }
    out
}

fn member_atb_decl(m: &Member) -> TokenStream {
    let span = member_span(m);
    match m {
        Member::Field { name, bound, .. } => {
            let b = shared::site_bound(bound);
            spans::item(span, quote_spanned! { span => type #name : #b; })
        }
        Member::Const { name, ty, .. } => {
            let t = shared::site_expr(&ty.atb);
            spans::item(span, quote_spanned! { span => const #name : #t; })
        }
        Member::Fn { name, params, ret, .. } => {
            let ps = fn_params(&params, Which::Atb);
            let r = shared::site_expr(&ret.atb);
            spans::item(span, quote_spanned! { span => fn #name (#ps) -> #r; })
        }
        Member::Gat { name, args, bound, .. } => {
            let a = gat_arg_decls(&args);
            let b = shared::site_bound(bound);
            spans::item(span, quote_spanned! { span => type #name <#a> : #b; })
        }
    }
}

// ── intro ──

fn intro_mod(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let intro_m = convention::ident(modules::INTRO, span);
    let body = intro_body(plan);
    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #intro_m {
                #body
            }
        },
    )
}

fn intro_body(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    // The golden's imports (pos.rs:627-629).
    let core = convention::ident(carrier::CORE, span);
    let marker = convention::ident(carrier::MARKER, span);
    let phantom = convention::ident(carrier::PHANTOM_DATA, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let infer_type = convention::ident(kernel::INFER_TYPE, span);
    let formation_m = convention::ident(modules::FORMATION, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let as_type = convention::ident(traits::AS_TYPE, span);
    let interface = convention::ident(traits::INTERFACE, span);
    let data = convention::ident(traits::DATA, span);
    let i = convention::ident(minted::IFACE_PARAM, span);
    let uses = quote_spanned! { span =>
        use #core::#marker::#phantom;
        use #dtt::#infer_type;
        use super::#formation_m::{#as_trait, #as_type};
    };

    // Interface — the ATB mirror (the downstream impl target).
    let atbs = atb_decls(plan);
    let interface_trait = spans::item(
        span,
        quote_spanned! { span =>
            pub trait #interface {
                #atbs
            }
        },
    );

    // The carrier + its Seal/Gate implants (mandatory when AsTrait carries
    // Gate — p10 neg3: E0277 without them).
    let data_struct = spans::item(
        span,
        quote_spanned! { span =>
            pub struct #data <#i : #interface> (#phantom < fn (#i) >);
        },
    );
    let sealed = convention::ident(members::SEALED, span);
    let seal = convention::ident(members::SEAL, span);
    let gate = convention::ident(traits::GATE, span);
    let seal_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl <#i : #interface> super::#sealed::#seal for #data <#i> {}
        },
    );
    let gate_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl <#i : #interface> super::#formation_m::#gate for #data <#i> {}
        },
    );

    // Data's own InferType blanket (p10's blanket-form question, no extra bound): the index is
    // recovered from the instance.
    let univ_atb = convention::ident(kernel::UNIV_ATB, span);
    let type_atb = convention::ident(kernel::TYPE_ATB, span);
    let level_data = shared::site_expr(&plan.level.data_univ);
    let iface_args: Vec<TokenStream> = plan
        .coords
        .iter()
        .map(|c| {
            shared::site_expr(&SiteExpr::InterfaceProj {
                member: c.name.clone(),
                span: c.span,
            })
        })
        .collect();
    let index = if plan.coords.is_empty() {
        quote_spanned! { span => #as_type }
    } else {
        quote_spanned! { span => #as_type <#(#iface_args),*> }
    };
    let infer_type_impl = spans::item(
        span,
        quote_spanned! { span =>
            impl <#i : #interface> #infer_type for #data <#i> {
                type #univ_atb = #level_data;
                type #type_atb = #index;
            }
        },
    );

    // The promotion blanket — projections are forwarding to the Interface.
    let blanket = blanket_impl(plan);

    // Inherent forwarders — the value-level surface (consts, fns).
    let inherent = inherent_impl(plan);

    quote_spanned! { span =>
        #uses #interface_trait #data_struct #seal_impl #gate_impl #infer_type_impl #blanket #inherent
    }
}

/// `impl<I: Interface> AsTrait for Data<I>` — the ATB forwards, the const
/// forwarding (typed by the blanket's own `Self::` ATB — p10's const
/// ruling), the fn and GAT transport.
fn blanket_impl(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let i = convention::ident(minted::IFACE_PARAM, span);
    let interface = convention::ident(traits::INTERFACE, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let data = convention::ident(traits::DATA, span);

    let mut items = TokenStream::new();
    let forward = |member: &Ident, m_span: Span| {
        shared::site_expr(&SiteExpr::InterfaceProj {
            member: member.clone(),
            span: m_span,
        })
    };
    for c in &plan.coords {
        let n = &c.name;
        let f = forward(&c.name, c.span);
        items.extend(spans::item(
            c.span,
            quote_spanned! { c.span => type #n = #f; },
        ));
    }
    for m in &plan.members {
        let m_span = member_span(m);
        let items = &mut items;
        match m {
            Member::Field { name, .. } => {
                let f = forward(name, m_span);
                items.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span => type #name = #f; },
                ));
            }
            Member::Const { name, ty, .. } => {
                let t = shared::site_expr(&ty.atb);
                let f = forward(name, m_span);
                items.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span => const #name : #t = #f; },
                ));
            }
            Member::Fn { name, params, ret, .. } => {
                let ps = fn_params(params, Which::Atb);
                let names: Vec<&Ident> = params.iter().map(|p| &p.name).collect();
                let r = shared::site_expr(&ret.atb);
                let f = forward(name, m_span);
                items.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span =>
                        fn #name (#ps) -> #r { #f (#(#names),*) }
                    },
                ));
            }
            Member::Gat { name, args, .. } => {
                let a = gat_arg_decls(args);
                let arg_names: Vec<&Ident> = args.iter().map(|g| &g.name).collect();
                let f = forward(name, m_span);
                items.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span =>
                        type #name <#a> = #f <#(#arg_names),*>;
                    },
                ));
            }
        }
    }

    spans::item(
        span,
        quote_spanned! { span =>
            impl <#i : #interface> #as_trait for #data <#i> {
                #items
            }
        },
    )
}

/// `impl<I: Interface> Data<I>` — the inherent forwarders (consts first,
/// then fns, in member order).
fn inherent_impl(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let i = convention::ident(minted::IFACE_PARAM, span);
    let interface = convention::ident(traits::INTERFACE, span);
    let data = convention::ident(traits::DATA, span);

    let mut items = TokenStream::new();
    for m in &plan.members {
        let m_span = member_span(m);
        let proj = |member: &Ident| {
            shared::site_expr(&SiteExpr::InterfaceProj {
                member: member.clone(),
                span: m_span,
            })
        };
        match m {
            Member::Const { name, ty, .. } => {
                let t = shared::site_expr(&ty.inherent);
                let f = proj(name);
                items.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span => pub const #name : #t = #f; },
                ));
            }
            Member::Fn { name, params, ret, .. } => {
                let ps = fn_params(params, Which::Inherent);
                let names: Vec<&Ident> = params.iter().map(|p| &p.name).collect();
                let r = shared::site_expr(&ret.inherent);
                let f = proj(name);
                items.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span =>
                        pub fn #name (#ps) -> #r { #f (#(#names),*) }
                    },
                ));
            }
            _ => {}
        }
    }

    spans::item(
        span,
        quote_spanned! { span =>
            impl <#i : #interface> #data <#i> {
                #items
            }
        },
    )
}

// ── elim ──

fn elim_mod(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let elim_m = convention::ident(modules::ELIM, span);
    let type_family = convention::ident(traits::TYPE_FAMILY, span);
    let p = convention::ident(minted::POINT_PARAM, span);
    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let dtt = convention::ident(kernel::CRATE, span);
    let kernel_family = convention::ident(kernel::TYPE_FAMILY, span);
    let in_u = convention::ident(kernel::IN_U, span);
    let level = shared::site_expr(&plan.level.elim_inu);

    spans::item(
        span,
        quote_spanned! { span =>
            pub mod #elim_m {
                pub trait #type_family <#p : super::#as_trait>
                    : #dtt::#kernel_family <#in_u = #level>
                {}
            }
        },
    )
}

// ── the mod root: projection aliases + the free fns ──

/// The golden's root tail (pos.rs:675-680): every type-level projection as
/// an alias first — the coords' aliases (minted uniformly from the coord
/// idents, the 2026-10-26 author ruling), then the field and GAT aliases
/// in member order — then the fn members as free fns. Consts get no
/// mod-root item (value-level, not type-projectable).
fn root_items(plan: &ZstructPlan) -> TokenStream {
    let span = plan.span;
    let d = convention::ident(minted::PROJ_PARAM, span);

    let mut aliases = TokenStream::new();
    let proj = |member: &Ident, m_span: Span| {
        shared::site_expr(&SiteExpr::AsTraitProj {
            member: member.clone(),
            via_super: false,
            span: m_span,
        })
    };
    for c in &plan.coords {
        let alias = &c.alias;
        let target = proj(&c.name, c.span);
        aliases.extend(spans::item(
            c.span,
            quote_spanned! { c.span => pub type #alias <#d> = #target; },
        ));
    }
    for m in &plan.members {
        let m_span = member_span(m);
        match m {
            Member::Field { name, .. } => {
                let target = proj(name, m_span);
                aliases.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span => pub type #name <#d> = #target; },
                ));
            }
            Member::Gat { name, args, .. } => {
                let a = gat_arg_decls(args);
                let arg_names: Vec<&Ident> = args.iter().map(|g| &g.name).collect();
                let target = proj(name, m_span);
                aliases.extend(spans::item(
                    m_span,
                    quote_spanned! { m_span =>
                        pub type #name <#d, #a> = #target <#(#arg_names),*>;
                    },
                ));
            }
            _ => {}
        }
    }

    let as_trait = convention::ident(traits::AS_TRAIT, span);
    let mut fns = TokenStream::new();
    for m in &plan.members {
        if let Member::Fn { name, params, ret, .. } = m {
            let m_span = member_span(m);
            let ps = fn_params(params, Which::Proj);
            let names: Vec<&Ident> = params.iter().map(|p| &p.name).collect();
            let r = shared::site_expr(&ret.proj);
            let target = proj(name, m_span);
            fns.extend(spans::item(
                m_span,
                quote_spanned! { m_span =>
                    pub fn #name <#d : #as_trait> (#ps) -> #r {
                        #target (#(#names),*)
                    }
                },
            ));
        }
    }

    quote_spanned! { span => #aliases #fns }
}

// ── the small stamps ──

/// Which site a fn signature prints at.
#[derive(Copy, Clone)]
enum Which {
    Atb,
    Inherent,
    Proj,
}

fn site_of(s: &SiteExprs, w: Which) -> &SiteExpr {
    match w {
        Which::Atb => &s.atb,
        Which::Inherent => &s.inherent,
        Which::Proj => &s.proj,
    }
}

/// `x: T, y: U` — a fn signature's params at one site.
fn fn_params(params: &[FnParam], w: Which) -> TokenStream {
    let span = params.first().map(|p| p.span).unwrap_or(Span::call_site());
    let pieces = params
        .iter()
        .map(|p| {
            let name = &p.name;
            let t = shared::site_expr(site_of(&p.ty, w));
            quote_spanned! { p.span => #name : #t }
        })
        .collect::<Vec<_>>();
    if pieces.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => #(#pieces),* }
    }
}

/// `X: XBound, Y: YBound` — a GAT's argument decls (printed identically in
/// the trait decls, the blanket, and the alias).
fn gat_arg_decls(args: &[GatArg]) -> TokenStream {
    let span = args.first().map(|a| a.span).unwrap_or(Span::call_site());
    let pieces = args
        .iter()
        .map(|a| {
            let name = &a.name;
            let b = shared::site_bound(&a.bound);
            quote_spanned! { a.span => #name : #b }
        })
        .collect::<Vec<_>>();
    if pieces.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => #(#pieces),* }
    }
}

/// The coords' `name: bound` pairs — the AsType struct params and the
/// generics of its two impls.
fn coord_params(plan: &ZstructPlan) -> TokenStream {
    let span = plan.coords.first().map(|c| c.span).unwrap_or(plan.span);
    let pieces = plan
        .coords
        .iter()
        .map(|c| {
            let name = &c.name;
            let b = shared::site_bound(&c.param_bound);
            quote_spanned! { c.span => #name : #b }
        })
        .collect::<Vec<_>>();
    if pieces.is_empty() {
        TokenStream::new()
    } else {
        quote_spanned! { span => #(#pieces),* }
    }
}

fn member_span(m: &Member) -> Span {
    match m {
        Member::Field { span, .. }
        | Member::Const { span, .. }
        | Member::Fn { span, .. }
        | Member::Gat { span, .. } => *span,
    }
}
