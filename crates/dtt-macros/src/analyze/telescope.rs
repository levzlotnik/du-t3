//! PHASE 2 (the zstruct slice) — the telescope classification, the
//! per-site re-spelling of every surface expr, and the p10 emission laws;
//! the construction site of the zstruct plan (full_project §`dtt-macros`:
//! analyze decides EVERYTHING; emit is a pure printer).
//!
//! The classification (dtt_design §zstruct + the p10 rulings, FINDINGS §5):
//!   - every telescope bound is a **coord**: an `AsType` struct param AND a
//!     leading `AsTrait`/`Interface` ATB — `<E: Entity + ?Sized, V: Sense>`
//!     gives `AsType<E, V>` + `type E: crate::Entity; type V: crate::Sense;`
//!     (the members are the record's own ATBs, after the coords);
//!   - surface trait names are user-crate traits — emitted `crate::`-
//!     prefixed (the p10 spelling, pos.rs:615); kernel names route through
//!     `dtt::` (the crate split of the probes' `crate::univ::`);
//!   - `?Sized` is dropped everywhere (p10 law 14: no `?Sized` with
//!     fn-pointer PhantomData carriers — the relaxation is legal surface,
//!     but never emitted);
//!   - GAT bounds must be ATB **mentions** — a bare `Self` argument is
//!     rejected here (p10 law 7: E0277 ×2);
//!   - a coordinate whose name abbreviates its bound's principal trait
//!     carries the de-abbreviated mod-root role-name alias (`E: Entity` →
//!     `pub type Entity<D> = <D as AsTrait>::E;` — pos.rs:676).

use std::collections::HashSet;

use proc_macro2::{Ident, Span};

use crate::convention;
use crate::diagnostics::{Error, ErrorKind};
use crate::plan::zstruct::{
    Coord, FnParam, GatArg, LevelPlan, Member, SiteArg, SiteBound, SiteExpr, SiteExprs,
    ZstructPlan,
};
use crate::syntax::expr::{AsArg, Expr, LevelExpr, LevelKind};
use crate::syntax::telescope::{Bound, BoundRhs};
use crate::syntax::zstruct::{Member as SurfaceMember, TraitBound, ZstructDef};

/// The emission sites one surface type expr prints at — the rows of the
/// re-spelling table (a coord/member ident or `Self::` path becomes a
/// qualified mention here, and stays verbatim elsewhere).
#[derive(Copy, Clone)]
enum Site {
    /// The `AsType` struct-param position — coords are plain params
    /// (`T: dtt::Type<U>`).
    Param,
    /// The ATB-decl position (AsTrait/Interface members) and the blanket's
    /// const/fn types — `Self::` mentions.
    Atb,
    /// The inherent-forwarder position — `<I as Interface>::` projections.
    Inherent,
    /// The mod-root position — `<D as AsTrait>::` projections.
    Proj,
}

/// A spanned analysis error — an emission-law violation.
fn analyze_err(msg: impl Into<String>, span: Span) -> Error {
    Error {
        inner: ErrorKind::Analyze { msg: msg.into() },
        span,
    }
}

/// The pass-1 tag of a telescope bound (borrowed from the surface; pass 2
/// resolves it into the plan's site spellings).
enum TaggedBound<'a> {
    Univ,
    Type(&'a LevelExpr),
    TypeCheck(&'a Expr),
    Trait(&'a TraitBound),
}

/// The zstruct analysis: telescope → coords, members → ATBs, every expr
/// resolved per site, the p10 laws checked — the plan that decides the
/// entire emission.
pub fn plan_zstruct(def: &ZstructDef) -> Result<ZstructPlan, Error> {
    // ── pass 1: tag the telescope (the coords) ──
    let mut tagged: Vec<(&Bound, TaggedBound)> = Vec::new();
    for b in &def.telescope.bounds {
        let tag = match &b.rhs {
            BoundRhs::Universe { .. } => TaggedBound::Univ,
            BoundRhs::Type(level) => TaggedBound::Type(level),
            BoundRhs::TypeCheck(ty) => TaggedBound::TypeCheck(ty),
            BoundRhs::Trait(bound) => TaggedBound::Trait(bound),
            BoundRhs::AsTrait(r) => {
                return Err(analyze_err(
                    format!(
                        "cross-domain telescope bounds (`{}::AsTrait`) are not yet supported in the zstruct slice",
                        r.domain
                    ),
                    r.span,
                ));
            }
            BoundRhs::EqSugar(..) => {
                return Err(analyze_err(
                    "Eq-sugar telescope bounds are not yet supported in the zstruct slice (the Prop tier)",
                    b.span,
                ));
            }
        };
        tagged.push((b, tag));
    }

    // ── name hygiene: the coords + members must be pairwise distinct and
    //    must not collide with the fixed names of the emitted module tree
    //    (an ATB or alias minted from a colliding surface name would
    //    shadow the convention's items — E0428/E0659 downstream).
    let mut names: HashSet<String> = HashSet::new();
    for (b, _) in &tagged {
        check_fixed(&b.ident)?;
        if !names.insert(b.ident.to_string()) {
            return Err(analyze_err(
                format!("duplicate name `{}` in the zstruct telescope", b.ident),
                b.ident.span(),
            ));
        }
    }
    for m in &def.members {
        let (name, span) = member_name(m);
        check_fixed(name)?;
        if !names.insert(name.to_string()) {
            return Err(analyze_err(format!("duplicate member name `{}`", name), span));
        }
    }

    // ── the declared level (the AsType `Type<{level}>` / Data's Univ /
    //    the elim hook's InU) ──
    let level = level_plan(&def.level, &tagged)?;

    // ── pass 2: resolve every bound and expr per site ──
    let coords = tagged
        .iter()
        .map(|(b, tag)| coord_plan(b, tag, &names))
        .collect::<Result<Vec<_>, _>>()?;
    let members = def
        .members
        .iter()
        .map(|m| member_plan(m, &names))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(ZstructPlan {
        name: def.name.clone(),
        span: def.span,
        coords,
        members,
        level,
    })
}

fn member_name(m: &SurfaceMember) -> (&Ident, Span) {
    match m {
        SurfaceMember::TypeField { name, span, .. }
        | SurfaceMember::ConstField { name, span, .. }
        | SurfaceMember::FnMember { name, span, .. }
        | SurfaceMember::GatMember { name, span, .. } => (name, *span),
    }
}

/// A surface name that would collide with a fixed name of the emission
/// (`formation`, `Data`, the minted params `I`/`D`/`P`, …) is rejected —
/// the emitted module tree owns those.
fn check_fixed(id: &Ident) -> Result<(), Error> {
    const FIXED: &[&str] = &[
        convention::modules::FORMATION,
        convention::modules::INTRO,
        convention::modules::ELIM,
        convention::members::SEALED,
        convention::members::SEAL,
        convention::traits::GATE,
        convention::traits::AS_TRAIT,
        convention::traits::AS_TYPE,
        convention::traits::INTERFACE,
        convention::traits::DATA,
        convention::traits::TYPE_FAMILY,
        convention::minted::IFACE_PARAM,
        convention::minted::PROJ_PARAM,
        convention::minted::POINT_PARAM,
    ];
    let name = id.to_string();
    if FIXED.contains(&name.as_str()) {
        Err(analyze_err(
            format!(
                "`{name}` is a fixed name of the zstruct emission's module tree; rename the surface name"
            ),
            id.span(),
        ))
    } else {
        Ok(())
    }
}

// ── the level ──

/// The declared level, resolved for its three sites: a constant prints
/// `dtt::Lx` at every site (the p10 `crate::univ::L0` spelling, routed
/// through the foundation crate); a parameter must name a `Universe`
/// coordinate and projects it per site (plain at the AsType impl, through
/// the Interface at Data's blanket, through the AsTrait at the elim hook).
fn level_plan(level: &LevelExpr, tagged: &[(&Bound, TaggedBound)]) -> Result<LevelPlan, Error> {
    match level {
        LevelExpr::Const { level, span } => {
            let name = level_const_name(&level.kind, *span)?;
            Ok(LevelPlan {
                as_type: kernel_level_site(name, *span),
                data_univ: kernel_level_site(name, *span),
                elim_inu: kernel_level_site(name, *span),
            })
        }
        LevelExpr::Param(id) => {
            let s = id.to_string();
            let is_univ_coord = tagged
                .iter()
                .any(|(b, tag)| matches!(tag, TaggedBound::Univ) && b.ident.to_string() == s);
            if !is_univ_coord {
                return Err(analyze_err(
                    format!(
                        "the level parameter `{s}` must be a `Universe` coordinate of the telescope"
                    ),
                    id.span(),
                ));
            }
            Ok(LevelPlan {
                as_type: mention(id.clone(), Site::Param),
                data_univ: mention(id.clone(), Site::Inherent),
                elim_inu: SiteExpr::AsTraitProj {
                    member: id.clone(),
                    via_super: true,
                    span: id.span(),
                },
            })
        }
    }
}

/// The kernel level-constant name for a level kind (the Type tier;
/// `LProp` heads are a later slice — the Prop-tier zstruct).
fn level_const_name(kind: &LevelKind, span: Span) -> Result<&'static str, Error> {
    match kind {
        LevelKind::L0 => Ok(convention::kernel::L0),
        LevelKind::L1 => Ok(convention::kernel::L1),
        LevelKind::L2 => Ok(convention::kernel::L2),
        LevelKind::LProp => Err(analyze_err(
            "Prop-tier zstructs are a later slice (the rework's NonZeroNatural); the zstruct slice emits the Type tier only",
            span,
        )),
    }
}

/// `dtt::Lx` as a site expr.
fn kernel_level_site(name: &str, span: Span) -> SiteExpr {
    SiteExpr::Path {
        segments: vec![
            convention::ident(convention::kernel::CRATE, span),
            convention::ident(name, span),
        ],
        args: Vec::new(),
        span,
    }
}

// ── the coords ──

/// One telescope bound → a plan coord: the AsType param spelling and the
/// ATB-decl spelling of its bound, plus the role-name alias decision.
fn coord_plan(
    b: &Bound,
    tag: &TaggedBound,
    names: &HashSet<String>,
) -> Result<Coord, Error> {
    let span = b.span;
    let (param_bound, atb_bound, alias) = match tag {
        TaggedBound::Univ => {
            let param = kernel_bound(convention::kernel::UNIV, span);
            let atb = kernel_bound(convention::kernel::UNIV, span);
            (param, atb, None)
        }
        TaggedBound::Type(level) => {
            let param = SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE, span)],
                args: vec![SiteArg::Pos(level_site(level, names, Site::Param)?)],
                span,
            };
            let atb = SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE, span)],
                args: vec![SiteArg::Pos(level_site(level, names, Site::Atb)?)],
                span,
            };
            (param, atb, None)
        }
        TaggedBound::TypeCheck(ty) => {
            let param = SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE_CHECK, span)],
                args: vec![SiteArg::Pos(resolve_expr(ty, names, Site::Param))],
                span,
            };
            let atb = SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE_CHECK, span)],
                args: vec![SiteArg::Pos(resolve_expr(ty, names, Site::Atb))],
                span,
            };
            (param, atb, None)
        }
        TaggedBound::Trait(bound) => {
            let param = resolve_bound(bound, names, Site::Param);
            let atb = resolve_bound(bound, names, Site::Atb);
            let alias = role_alias(&b.ident, bound);
            (param, atb, alias)
        }
    };
    Ok(Coord {
        name: b.ident.clone(),
        span,
        param_bound,
        atb_bound,
        alias,
    })
}

/// The p10 role-name alias: a coordinate whose name abbreviates its bound's
/// principal trait (`E: Entity`) carries the de-abbreviated mod-root
/// projection (`pub type Entity<D> = <D as AsTrait>::E;` — pos.rs:676, the
/// doc's public projection name for the coordinate, dtt_design §zstruct's
/// acceptance). Coordinates whose names are not abbreviations of their
/// bounds (p10's `V: Sense`) carry no dedicated alias — the golden's set.
fn role_alias(coord: &Ident, bound: &TraitBound) -> Option<Ident> {
    let c = coord.to_string();
    let principal = &bound.traits[0];
    let p = principal.to_string();
    if p.len() > c.len() && p.starts_with(&c) {
        Some(principal.clone())
    } else {
        None
    }
}

// ── the members ──

fn member_plan(m: &SurfaceMember, names: &HashSet<String>) -> Result<Member, Error> {
    match m {
        SurfaceMember::TypeField { name, bound, span } => Ok(Member::Field {
            name: name.clone(),
            bound: resolve_bound(bound, names, Site::Atb),
            span: *span,
        }),
        SurfaceMember::ConstField { name, ty, span } => Ok(Member::Const {
            name: name.clone(),
            ty: resolve_sites(ty, names),
            span: *span,
        }),
        SurfaceMember::FnMember {
            name,
            params,
            ret,
            span,
        } => {
            let params = params
                .iter()
                .map(|p| FnParam {
                    name: p.ident.clone(),
                    ty: resolve_sites(&p.ty, names),
                    span: p.span,
                })
                .collect();
            Ok(Member::Fn {
                name: name.clone(),
                params,
                ret: resolve_sites(ret, names),
                span: *span,
            })
        }
        SurfaceMember::GatMember {
            name,
            args,
            bound,
            span,
        } => {
            // p10 law 7: GAT bounds are ATB mentions — a bare `Self`
            // argument detonates E0277 twice (the Interface-Self ≠
            // Data-Self transport + a Sized failure; FINDINGS §5). Reject
            // it at the surface, where the fix is visible.
            for arg in &bound.args {
                let e = match arg {
                    AsArg::Expr(e) => e,
                    AsArg::Coord(c) => &c.expr,
                };
                if let Expr::Ident(id) = e {
                    if id.to_string() == "Self" {
                        return Err(analyze_err(
                            "GAT bounds must be ATB mentions (`RetType<Self::V>`), never bare `Self` — p10: E0277 twice",
                            e.span(),
                        ));
                    }
                }
            }
            let args = args
                .iter()
                .map(|a| GatArg {
                    name: a.ident.clone(),
                    bound: resolve_bound(&a.bound, names, Site::Atb),
                    span: a.span,
                })
                .collect();
            Ok(Member::Gat {
                name: name.clone(),
                args,
                bound: resolve_bound(bound, names, Site::Atb),
                span: *span,
            })
        }
    }
}

/// Resolve one surface type expr for the three member sites it prints at
/// (the const/fn types of the decls+blanket, the inherent forwarders, and
/// the mod-root free fns).
fn resolve_sites(e: &Expr, names: &HashSet<String>) -> SiteExprs {
    SiteExprs {
        atb: resolve_expr(e, names, Site::Atb),
        inherent: resolve_expr(e, names, Site::Inherent),
        proj: resolve_expr(e, names, Site::Proj),
    }
}

// ── the re-spelling table ──

/// A level expr at a site: constants print as kernel paths (`dtt::L0`);
/// parameters must name a coordinate (plain at Param, `Self::`-mentioned
/// in ATB position — `type T: dtt::Type<Self::U>;`).
fn level_site(
    level: &LevelExpr,
    names: &HashSet<String>,
    site: Site,
) -> Result<SiteExpr, Error> {
    match level {
        LevelExpr::Const { level, span } => {
            let name = level_const_name(&level.kind, *span)?;
            Ok(kernel_level_site(name, *span))
        }
        LevelExpr::Param(id) => {
            if names.contains(&id.to_string()) {
                Ok(mention(id.clone(), site))
            } else {
                Err(analyze_err(
                    format!(
                        "the level parameter `{}` is not a coordinate of the telescope",
                        id
                    ),
                    id.span(),
                ))
            }
        }
    }
}

/// Resolve a surface expr for one site. A coord/member ident or a `Self::`
/// path becomes the site's qualified mention; everything else (a bare
/// non-coordinate ident such as `String`, a qualified path) passes
/// verbatim — rustc judges those.
fn resolve_expr(e: &Expr, names: &HashSet<String>, site: Site) -> SiteExpr {
    match e {
        Expr::Ident(id) => {
            if names.contains(&id.to_string()) {
                mention(id.clone(), site)
            } else {
                SiteExpr::Path {
                    segments: vec![id.clone()],
                    args: Vec::new(),
                    span: id.span(),
                }
            }
        }
        Expr::SelfPath { member, .. } => mention(member.clone(), site),
        Expr::Qualified { path, args, span } | Expr::Apply { path, args, span } => SiteExpr::Path {
            segments: path.segments.clone(),
            args: args
                .iter()
                .map(|a| resolve_expr(a, names, site))
                .collect(),
            span: *span,
        },
    }
}

/// The site's mention of a coordinate/member — the analysis's core
/// decision: how a surface name prints at this position (plain param /
/// `Self::` / `<I as Interface>::` / `<D as AsTrait>::`).
fn mention(member: Ident, site: Site) -> SiteExpr {
    let span = member.span();
    match site {
        Site::Param => SiteExpr::Path {
            segments: vec![member],
            args: Vec::new(),
            span,
        },
        Site::Atb => SiteExpr::SelfMention { member, span },
        Site::Inherent => SiteExpr::InterfaceProj { member, span },
        Site::Proj => SiteExpr::AsTraitProj {
            member,
            via_super: false,
            span,
        },
    }
}

// ── bounds ──

/// Resolve a surface trait bound for one site. Trait names are user-crate
/// traits — `crate::`-prefixed (the p10 spelling, pos.rs:615) — and the
/// args re-spell per the site. The `?Sized` relaxation is dropped (p10 law
/// 14: never read, never emitted).
fn resolve_bound(bound: &TraitBound, names: &HashSet<String>, site: Site) -> SiteBound {
    let user_crate = convention::ident(convention::user::CRATE, bound.span);
    SiteBound {
        chain: bound
            .traits
            .iter()
            .map(|t| vec![user_crate.clone(), t.clone()])
            .collect(),
        args: bound
            .args
            .iter()
            .map(|a| match a {
                AsArg::Expr(e) => SiteArg::Pos(resolve_expr(e, names, site)),
                AsArg::Coord(c) => SiteArg::Named {
                    name: c.ident.clone(),
                    expr: resolve_expr(&c.expr, names, site),
                },
            })
            .collect(),
        span: bound.span,
    }
}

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
