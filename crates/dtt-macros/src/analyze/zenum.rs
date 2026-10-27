//! PHASE 2 (the zenum slice) — the telescope classification, the ctor
//! telescopes, the recursive-ctor detection, and the InferType policy; the
//! construction site of the zenum plan (full_project §`dtt-macros`: analyze
//! decides EVERYTHING; emit is a pure printer).
//!
//! The rulings encoded (FINDINGS §2, §9):
//!   - the golden's promotion machinery is the **plain form**: `AsTrait:
//!     Gate` (no `TypeCheck` supertrait), the plain promotion blanket
//!     `impl<I: Intro> AsTrait for I`, and the InferType blanket over
//!     `AsTrait` members (`impl<L: AsTrait> InferType for L`) — the doc
//!     form's supertrait + assumed bound was p04's *falsified* prediction; the
//!     probes settled on plain (p02/p06/p07, machine-checked);
//!   - **InferType policy** (law 5): a telescope (coords) ⇒ the domain-wide
//!     blanket (abstract endpoints demand `X: TypeCheck<AsType<..>>`);
//!     a fixed-level telescope-less domain ⇒ per-ctor implants (E0119
//!     otherwise). Two domain-wide blankets in one block are a law-5
//!     emission error (flagged in `analyze::plan_block`);
//!   - recursive-ctor detection: a ctor arg bounding in the enum's own
//!     AsTrait gets `IH_{arg}` GAT params in the motives and recursion
//!     clauses on the routing impls (p13 fix 2 / p16);
//!   - ctor targets (the `Eq::Refl` re-typing / UIP implant) are the Prop
//!     tier's story — rejected in this slice (the Prop tier is the kernel's
//!     `Eq`).

use std::collections::HashSet;

use proc_macro2::{Ident, Span};

use crate::convention;
use crate::diagnostics::{Error, ErrorKind};
use crate::plan::zenum::{InferTypePolicy, ZArg, ZBound, ZCoord, ZCtor, ZLevel, ZenumPlan};
use crate::plan::zstruct::{SiteArg, SiteBound, SiteExpr};
use crate::syntax::expr::{AsArg, AsTraitRef, Expr, LevelExpr, LevelKind};
use crate::syntax::telescope::{Bound, BoundRhs};
use crate::syntax::zenum::{Ctor, CtorArg, ZenumDef};

/// The sites a resolved expr prints at inside the emission (the zenum
/// slice's two-site table): plain at AsType params / implant generics /
/// motive trait params, `Self::` at the AsTrait/Intro ATB decls.
#[derive(Copy, Clone)]
enum ZLevelSite {
    Param,
    Atb,
}

/// A spanned analysis error — an emission-law violation.
fn analyze_err(msg: impl Into<String>, span: Span) -> Error {
    Error {
        inner: ErrorKind::Analyze { msg: msg.into() },
        span,
    }
}

/// The zenum analysis: telescope → coords, ctor args → per-ctor telescopes,
/// recursive-ctor detection, the level, the InferType policy — the plan that
/// decides the entire emission.
pub fn plan_zenum(def: &ZenumDef) -> Result<ZenumPlan, Error> {
    // ── name hygiene: the coords + ctors must be pairwise distinct and
    //    must not collide with the fixed names of the emitted module tree.
    let mut names: HashSet<String> = HashSet::new();
    for b in &def.telescope.bounds {
        check_fixed(&b.ident)?;
        if !names.insert(b.ident.to_string()) {
            return Err(analyze_err(
                format!("duplicate name `{}` in the zenum telescope", b.ident),
                b.ident.span(),
            ));
        }
    }
    for c in &def.ctors {
        check_fixed(&c.name)?;
        if !names.insert(c.name.to_string()) {
            return Err(analyze_err(format!("duplicate ctor name `{}`", c.name), c.span));
        }
    }

    // ── the telescope → coords (Universe | Type<..> | TypeCheck<..> only;
    //    self- and cross-domain membership is the CTOR args' form here).
    let mut coords: Vec<ZCoord> = Vec::new();
    let coord_names: Vec<String> = def
        .telescope
        .bounds
        .iter()
        .map(|b| b.ident.to_string())
        .collect();
    for b in &def.telescope.bounds {
        coords.push(coord_plan(b, &coord_names)?);
    }

    // ── the declared level.
    let level = level_plan(&def.level, &def.telescope.bounds)?;

    // ── the InferType policy (law 5). The probes' ruling was coords ⇒ the
    //    domain-wide blanket (abstract endpoints demand
    //    `X: TypeCheck<AsType<..>>`); **[T4 rustc finding — E0210]** the
    //    crate split orphan-blocks that blanket in the user crate (a
    //    foreign trait over a generic Self has no local type in covered
    //    position; it was legal in the single-file probes only because
    //    `InferType` was local there). Every user-crate zenum uses the
    //    p07 Nat fallback — per-ctor implants (concrete-headed, always
    //    orphan-legal); an abstract member needing the judgement carries
    //    `+ dtt::InferType<Type = ..>` explicitly (rustc's suggested
    //    spelling, probe-06's err-noblanket capture).
    let infer_type = InferTypePolicy::PerCtor;

    // ── the ctors: coord re-instantiations + fresh bindings; recursion
    //    detection on self-domain AsTrait bounds.
    let ctors = def
        .ctors
        .iter()
        .map(|c| ctor_plan(c, def, &coord_names))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ZenumPlan {
        name: def.name.clone(),
        span: def.span,
        coords,
        level,
        ctors,
        infer_type,
    })
}

// ── the telescope ──

/// One telescope bound → a plan coord (the AsType param + the ATB decl,
/// resolved for their two sites).
fn coord_plan(b: &Bound, coord_names: &[String]) -> Result<ZCoord, Error> {
    let span = b.span;
    let (param_bound, atb_bound) = match &b.rhs {
        BoundRhs::Universe { .. } => (
            kernel_bound(convention::kernel::UNIV, span),
            kernel_bound(convention::kernel::UNIV, span),
        ),
        BoundRhs::Type(level) => {
            let param = SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE, span)],
                args: vec![SiteArg::Pos(resolve_level(level, coord_names, ZLevelSite::Param)?)],
                span,
            };
            let atb = SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE, span)],
                args: vec![SiteArg::Pos(resolve_level(level, coord_names, ZLevelSite::Atb)?)],
                span,
            };
            (param, atb)
        }
        BoundRhs::TypeCheck(ty) => (
            type_check_bound(ty, coord_names, ZLevelSite::Param, span)?,
            type_check_bound(ty, coord_names, ZLevelSite::Atb, span)?,
        ),
        BoundRhs::AsTrait(r) => {
            return Err(analyze_err(
                format!(
                    "membership bounds (`{}::AsTrait`) are not supported in a zenum telescope — \
                     the telescope is coordinates (`Universe`/`Type`/`TypeCheck`); recursion \
                     belongs to the ctor args",
                    r.domain
                ),
                r.span,
            ));
        }
        BoundRhs::EqSugar(..) => {
            return Err(analyze_err(
                "Eq-sugar telescope bounds are the Prop tier's story (the kernel's `Eq`); \
                 not supported in the zenum slice",
                span,
            ));
        }
        BoundRhs::Trait(t) => {
            return Err(analyze_err(
                format!(
                    "user-trait bounds (`{}`) are the zstruct telescope's coordinate form; \
                     a zenum telescope is `Universe`/`Type`/`TypeCheck` coordinates",
                    t.traits[0]
                ),
                span,
            ));
        }
    };
    Ok(ZCoord {
        name: b.ident.clone(),
        span,
        param_bound,
        atb_bound,
    })
}

// ── the level ──

fn level_plan(level: &LevelExpr, bounds: &[Bound]) -> Result<ZLevel, Error> {
    match level {
        LevelExpr::Const { level, span } => match level.kind {
            LevelKind::L0 => Ok(ZLevel::Const {
                name: convention::kernel::L0,
                span: *span,
            }),
            LevelKind::L1 => Ok(ZLevel::Const {
                name: convention::kernel::L1,
                span: *span,
            }),
            LevelKind::L2 => Ok(ZLevel::Const {
                name: convention::kernel::L2,
                span: *span,
            }),
            LevelKind::LProp => Err(analyze_err(
                "Prop-tier zenums are the kernel's story (the hand-written `dtt::Eq`; FINDINGS \
                 §2: the PropCheck supertrait demands a member-wide InferProp source) — the \
                 zenum slice emits the Type tier only",
                *span,
            )),
        },
        LevelExpr::Param(id) => {
            let bound = bounds
                .iter()
                .find(|b| b.ident.to_string() == id.to_string())
                .ok_or_else(|| {
                    analyze_err(
                        format!("the level parameter `{id}` is not a coordinate of the telescope"),
                        id.span(),
                    )
                })?;
            match &bound.rhs {
                BoundRhs::Universe { .. } => Ok(ZLevel::Coord {
                    name: id.clone(),
                    span: id.span(),
                }),
                other => Err(analyze_err(
                    format!(
                        "the level parameter `{id}` must be a `Universe` coordinate of the \
                         telescope (a {kind} coordinate names a type or term, not a level)",
                        kind = kind_of(other)
                    ),
                    id.span(),
                )),
            }
        }
    }
}

// ── the ctors ──

fn ctor_plan(c: &Ctor, def: &ZenumDef, coord_names: &[String]) -> Result<ZCtor, Error> {
    if let Some(target) = &c.target {
        return Err(analyze_err(
            format!(
                "ctor targets (`{}: {}::AsTrait<..>` — the Eq::Refl re-typing that plants the \
                 UIP implant) are the Prop tier's story; not supported in the zenum slice",
                c.name, target.domain
            ),
            target.span,
        ));
    }

    // the leading plain args re-instantiate the coords, in telescope order;
    // everything after is a fresh binding.
    let mut args: Vec<ZArg> = Vec::new();
    let mut seen_coords = 0usize;
    for a in &c.args {
        match a {
            CtorArg::Expr(e) => {
                let Expr::Ident(id) = e else {
                    return Err(analyze_err(
                        "a ctor arg must re-instantiate a telescope coordinate or bind a \
                         fresh pattern (`Name: Bound`)",
                        e.span(),
                    ));
                };
                if seen_coords == coord_names.len() {
                    return Err(analyze_err(
                        format!(
                            "the coordinate re-instantiations of ctor `{}` must come before \
                             its fresh bindings",
                            c.name
                        ),
                        id.span(),
                    ));
                }
                if id.to_string() != coord_names[seen_coords] {
                    return Err(analyze_err(
                        format!(
                            "ctor `{}` must re-instantiate the telescope coordinates {} in \
                             order; found `{}`",
                            c.name,
                            coord_names.join(", "),
                            id
                        ),
                        id.span(),
                    ));
                }
                seen_coords += 1;
                args.push(ZArg::Coord { name: id.clone() });
            }
            CtorArg::Binding(b) => {
                check_fixed(&b.ident)?;
                if coord_names.contains(&b.ident.to_string()) {
                    return Err(analyze_err(
                        format!(
                            "`{}` is a telescope coordinate; a fresh binding in ctor `{}` \
                             needs a distinct name",
                            b.ident, c.name
                        ),
                        b.span,
                    ));
                }
                let bound = binding_bound(b, def, coord_names)?;
                args.push(ZArg::Binding {
                    name: b.ident.clone(),
                    span: b.span,
                    bound,
                });
            }
        }
    }
    if seen_coords != coord_names.len() {
        return Err(analyze_err(
            format!(
                "ctor `{}` re-instantiates {seen_coords} of {} coordinates — it must \
                 re-instantiate all of them, in order ({})",
                c.name,
                coord_names.len(),
                coord_names.join(", "),
            ),
            c.span,
        ));
    }

    // distinct binding names within the ctor.
    let mut seen: HashSet<String> = HashSet::new();
    for a in &args {
        if let ZArg::Binding { name, span, .. } = a {
            if !seen.insert(name.to_string()) {
                return Err(analyze_err(
                    format!("duplicate binding name `{}` in ctor `{}`", name, c.name),
                    *span,
                ));
            }
        }
    }

    Ok(ZCtor {
        name: c.name.clone(),
        span: c.span,
        args,
    })
}

/// One ctor binding's bound — resolved for the implant and the GAT site,
/// with the recursion detection (a self-domain AsTrait bound).
fn binding_bound(
    b: &crate::syntax::telescope::PatBinding,
    def: &ZenumDef,
    coord_names: &[String],
) -> Result<ZBound, Error> {
    let span = b.span;
    match &b.rhs {
        BoundRhs::TypeCheck(ty) => Ok(ZBound {
            implant: type_check_bound(ty, coord_names, ZLevelSite::Param, span)?,
            gat: type_check_bound(ty, coord_names, ZLevelSite::Param, span)?,
            recursive: false,
        }),
        BoundRhs::AsTrait(r) => {
            let recursive = r.domain.to_string() == def.name.to_string();
            let args = as_trait_args(r, coord_names, span)?;
            // the implant site: `crate::{Domain}::AsTrait<..>` — the
            // p02/p07 golden's self-domain spelling (the emitted module is
            // rooted at the user crate); cross-domain membership is
            // crate-rooted at both sites.
            let implant = SiteBound {
                chain: vec![vec![
                    convention::ident(convention::user::CRATE, span),
                    r.domain.clone(),
                    convention::ident(convention::traits::AS_TRAIT, span),
                ]],
                args: args.clone(),
                span,
            };
            // the motive-GAT/conv site: self-domain membership spells
            // `super::AsTrait<..>` (p16:168 — elim and conv are children of
            // the domain module).
            let gat = SiteBound {
                chain: if recursive {
                    vec![vec![
                        convention::ident(convention::user::SUPER, span),
                        convention::ident(convention::traits::AS_TRAIT, span),
                    ]]
                } else {
                    vec![vec![
                        convention::ident(convention::user::CRATE, span),
                        r.domain.clone(),
                        convention::ident(convention::traits::AS_TRAIT, span),
                    ]]
                },
                args,
                span,
            };
            Ok(ZBound { implant, gat, recursive })
        }
        other => Err(analyze_err(
            format!(
                "unsupported ctor-arg bound {:?} — the zenum slice binds ctor args by \
                 `TypeCheck<..>` or `{{Domain}}::AsTrait<..>`",
                kind_of(other)
            ),
            span,
        )),
    }
}

fn kind_of(rhs: &BoundRhs) -> &'static str {
    match rhs {
        BoundRhs::Universe { .. } => "Universe",
        BoundRhs::Type(_) => "Type<..>",
        BoundRhs::TypeCheck(_) => "TypeCheck<..>",
        BoundRhs::AsTrait(_) => "AsTrait<..>",
        BoundRhs::EqSugar(..) => "eq-sugar",
        BoundRhs::Trait(_) => "user-trait",
    }
}

/// `dtt::TypeCheck<{ty}>` at one site.
fn type_check_bound(
    ty: &Expr,
    coord_names: &[String],
    site: ZLevelSite,
    span: Span,
) -> Result<SiteBound, Error> {
    Ok(SiteBound {
        chain: vec![kernel_path(convention::kernel::TYPE_CHECK, span)],
        args: vec![SiteArg::Pos(resolve_expr(ty, coord_names, site)?)],
        span,
    })
}

/// The args of an `AsTrait<..>` bound — coords resolve to plain mentions at
/// both sites (the motive's coords are trait params; the implants' are
/// generics).
fn as_trait_args(r: &AsTraitRef, coord_names: &[String], span: Span) -> Result<Vec<SiteArg>, Error> {
    r.args
        .iter()
        .map(|a| match a {
            AsArg::Expr(e) => Ok(SiteArg::Pos(resolve_expr(e, coord_names, ZLevelSite::Param)?)),
            AsArg::Coord(c) => Ok(SiteArg::Named {
                name: c.ident.clone(),
                expr: resolve_expr(&c.expr, coord_names, ZLevelSite::Param)?,
            }),
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|mut e: Error| {
            e.span = span;
            e
        })
}

/// Resolve one surface expr at a site: coordinates become the site's
/// mention; anything else passes verbatim (rustc judges those). `Self::`
/// mentions are rejected — the zenum surface has no interface for them to
/// project (that is the zstruct's/Pi's form).
fn resolve_expr(e: &Expr, coord_names: &[String], site: ZLevelSite) -> Result<SiteExpr, Error> {
    match e {
        Expr::Ident(id) => {
            if coord_names.contains(&id.to_string()) {
                Ok(match site {
                    ZLevelSite::Param => SiteExpr::Path {
                        segments: vec![id.clone()],
                        args: Vec::new(),
                        span: id.span(),
                    },
                    ZLevelSite::Atb => SiteExpr::SelfMention {
                        member: id.clone(),
                        span: id.span(),
                    },
                })
            } else {
                Ok(SiteExpr::Path {
                    segments: vec![id.clone()],
                    args: Vec::new(),
                    span: id.span(),
                })
            }
        }
        Expr::SelfPath { span, .. } => Err(analyze_err(
            "`Self::` mentions are the zstruct/Pi interface form; a zenum's coordinates are \
             named directly",
            *span,
        )),
        Expr::Qualified { path, args, span } | Expr::Apply { path, args, span } => {
            let args = args
                .iter()
                .map(|a| resolve_expr(a, coord_names, site))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(SiteExpr::Path {
                segments: path.segments.clone(),
                args,
                span: *span,
            })
        }
    }
}

/// A level expr at a site: constants print as kernel paths (`dtt::Lx`);
/// parameters must name a coordinate (plain at Param, `Self::` at Atb).
fn resolve_level(
    level: &LevelExpr,
    coord_names: &[String],
    site: ZLevelSite,
) -> Result<SiteExpr, Error> {
    match level {
        LevelExpr::Const { level, span } => match level.kind {
            LevelKind::L0 => Ok(kernel_level_site(convention::kernel::L0, *span)),
            LevelKind::L1 => Ok(kernel_level_site(convention::kernel::L1, *span)),
            LevelKind::L2 => Ok(kernel_level_site(convention::kernel::L2, *span)),
            LevelKind::LProp => Err(analyze_err(
                "Prop-tier levels are the kernel's story (`dtt::Eq`); the zenum slice emits \
                 the Type tier only",
                *span,
            )),
        },
        LevelExpr::Param(id) => {
            if coord_names.contains(&id.to_string()) {
                Ok(match site {
                    ZLevelSite::Param => SiteExpr::Path {
                        segments: vec![id.clone()],
                        args: Vec::new(),
                        span: id.span(),
                    },
                    ZLevelSite::Atb => SiteExpr::SelfMention {
                        member: id.clone(),
                        span: id.span(),
                    },
                })
            } else {
                Err(analyze_err(
                    format!("the level parameter `{id}` is not a coordinate of the telescope"),
                    id.span(),
                ))
            }
        }
    }
}

// ── the fixed-name guard ──

/// A surface name that would collide with a fixed name of the emission —
/// the module tree's items, the minted params, the kernel traits the
/// emission imports unqualified, and the level constants (they parse as
/// level constants and can never name a coordinate) — is rejected.
fn check_fixed(id: &Ident) -> Result<(), Error> {
    const FIXED: &[&str] = &[
        // the module tree
        convention::modules::FORMATION,
        convention::modules::INTRO,
        convention::modules::ELIM,
        convention::modules::CONV,
        convention::members::SEALED,
        convention::members::SEAL,
        // the emitted traits / carriers
        convention::traits::GATE,
        convention::traits::AS_TRAIT,
        convention::traits::AS_TYPE,
        convention::traits::INTRO,
        convention::traits::SEAL_INTRO,
        convention::traits::TYPE_FAMILY,
        convention::traits::PROP_FAMILY,
        convention::traits::TYPE_MOTIVE,
        convention::traits::PROP_MOTIVE,
        convention::traits::TYPE_IND,
        convention::traits::PROP_IND,
        // the minted params
        convention::minted::INTRO_PARAM,
        convention::minted::BLANKET_PARAM,
        convention::minted::POINT_PARAM,
        convention::minted::MOTIVE_PARAM,
        // the kernel traits the emission imports unqualified
        convention::kernel::UNIV,
        convention::kernel::TYPE,
        convention::kernel::TYPE_CHECK,
        convention::kernel::INFER_UNIV,
        convention::kernel::INFER_TYPE,
        convention::kernel::PROP_ATB,
        // the level constants (they lex as level constants, never as names)
        convention::kernel::L0,
        convention::kernel::L1,
        convention::kernel::L2,
        "LProp",
        "dtt",
        "crate",
        "super",
        "Self",
    ];
    let name = id.to_string();
    if FIXED.contains(&name.as_str()) {
        Err(analyze_err(
            format!(
                "`{name}` is a fixed name of the zenum emission's module tree; rename the \
                 surface name"
            ),
            id.span(),
        ))
    } else {
        Ok(())
    }
}

// ── the small stamps ──

/// A kernel path segment pair: `dtt::{name}`.
fn kernel_path(name: &str, span: Span) -> Vec<Ident> {
    vec![
        convention::ident(convention::kernel::CRATE, span),
        convention::ident(name, span),
    ]
}

/// A kernel-trait bound with no args: `dtt::Univ`.
fn kernel_bound(name: &str, span: Span) -> SiteBound {
    SiteBound {
        chain: vec![kernel_path(name, span)],
        args: Vec::new(),
        span,
    }
}

/// `dtt::Lx` as a site expr.
fn kernel_level_site(name: &str, span: Span) -> SiteExpr {
    SiteExpr::Path {
        segments: kernel_path(name, span),
        args: Vec::new(),
        span,
    }
}
