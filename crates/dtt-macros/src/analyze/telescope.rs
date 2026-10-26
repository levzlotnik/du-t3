//! PHASE 2 (the zstruct slice) — the telescope classification, the
//! per-site re-spelling of every surface expr, and the p10 emission laws;
//! the construction site of the zstruct plan (full_project §`dtt-macros`:
//! analyze decides EVERYTHING; emit is a pure printer).
//!
//! T5 extends the file with the **decl zfn slice** (`plan_decl_zfn`, below):
//! the coord-scheme Pi classification — `Universe`/`Type<..>` binders are
//! coordinates (p16 §7e ruling 1: they ride `AsTrait`/`Interface` as ATBs
//! and `AsType`/`Domain` as params, exactly like `List<U, T>`), the
//! `D::AsTrait<..>`/`TypeCheck<..>` binders are the `Domain` record's term
//! args, the codomain desugars per-site, and the level fold
//! (`analyze/level_fold.rs`) is computed over the parsed pieces.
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

use crate::analyze::level_fold;
use crate::convention;
use crate::diagnostics::{Error, ErrorKind};
use crate::plan::decl_zfn::{site_key, DeclZfnPlan, LevelTree, PiCodomain, PiCoord, PiField};
use crate::plan::zstruct::{
    Coord, FnParam, GatArg, LevelPlan, Member, SiteArg, SiteBound, SiteExpr, SiteExprs,
    ZstructPlan,
};
use crate::syntax::decl_zfn::{Codomain, DeclZfnDef};
use crate::syntax::expr::{AsArg, AsTraitRef, Expr, LevelExpr, LevelKind};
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

// ══════════════════════════════════════════════════════════════════════════
// T5 — the decl zfn slice: the coord-scheme Pi (probe-16's ListBinOp)
// ══════════════════════════════════════════════════════════════════════════

/// The two re-spelling sites of the Pi's telescope: plain at the param
/// positions (`AsType`/`Domain`/`TypeFamily`/`TypeMotiveDomain` params, the
/// `InU` alias, the record's ATB bounds — the coords are trait params
/// there) and `Self::` at the AsTrait/Interface ATB decls.
#[derive(Copy, Clone)]
enum PiSite {
    Param,
    Atb,
}

/// The pass-1 tag of a decl zfn telescope bound (borrowed from the surface).
enum PiTag<'a> {
    /// `U: Univ` — a level coordinate.
    Univ,
    /// `T: Type<U>` — a type coordinate at the level expr (the COORD rule's
    /// subject).
    Type(&'a LevelExpr),
    /// `L1: List::AsTrait<..>` — a term arg (a `Domain` record field).
    Member(&'a AsTraitRef),
    /// `H: TypeCheck<Expr>` — a term arg bound by the typing judgement.
    Judgement(&'a Expr),
}

/// The classified coord-scheme telescope — shared by the decl zfn slice
/// (T5) and the restated zfn telescope (T6): the coords, the `Domain`
/// record's fields, and the level-fold pieces (decl zfn only).
pub(crate) struct PiTelescope {
    /// The coordinate telescope (`U: Universe`, `T: Type<U>`).
    pub coords: Vec<PiCoord>,
    /// The term-arg telescope (the `Domain` record's fields).
    pub fields: Vec<PiField>,
    /// The level-fold pieces, in telescope order (the decl zfn's `InU`
    /// alias body — unused by the zfn slice).
    pub pieces: Vec<LevelTree>,
    /// Every telescope name, in order (the coord-resolution table).
    pub coord_names: Vec<String>,
}

/// The shared coord-scheme telescope classification (p16 §7e ruling 1):
/// name hygiene (pairwise-distinct, no fixed-name collisions), then the
/// `Universe`/`Type<W>` binders → coords and the `D::AsTrait<..>`/
/// `TypeCheck<..>` binders → record fields, with the per-site bound
/// resolution and the level-fold pieces in telescope order.
pub(crate) fn classify_pi_telescope(
    telescope: &crate::syntax::telescope::Telescope,
) -> Result<PiTelescope, Error> {
    // ── name hygiene: coords + fields pairwise distinct, no fixed-name
    //    collisions with the emitted module tree.
    let mut names: HashSet<String> = HashSet::new();
    for b in &telescope.bounds {
        check_pi_fixed(&b.ident)?;
        if !names.insert(b.ident.to_string()) {
            return Err(analyze_err(
                format!("duplicate name `{}` in the telescope", b.ident),
                b.ident.span(),
            ));
        }
    }

    // ── pass 1: tag the telescope (coords vs term args). ──
    let mut tagged: Vec<(&Bound, PiTag)> = Vec::new();
    for b in &telescope.bounds {
        let tag = match &b.rhs {
            BoundRhs::Universe { .. } => PiTag::Univ,
            BoundRhs::Type(level) => PiTag::Type(level),
            BoundRhs::AsTrait(r) => PiTag::Member(r),
            BoundRhs::TypeCheck(ty) => PiTag::Judgement(ty),
            BoundRhs::EqSugar(..) => {
                return Err(analyze_err(
                    "hypothesis telescope bounds (`H: A = B` — the Eq sugar) are the Prop \
                     tier's term-arg form; this slice emits the Type tier (the \
                     Prop-tier Pi is T7/T9's)",
                    b.span,
                ));
            }
            BoundRhs::Trait(t) => {
                return Err(analyze_err(
                    format!(
                        "user-trait bounds (`{}`) are the zstruct telescope's coordinate \
                         form; this telescope is `Universe`/`Type<..>` coordinates \
                         plus `D::AsTrait<..>`/`TypeCheck<..>` term args",
                        t.traits[0]
                    ),
                    b.span,
                ));
            }
        };
        tagged.push((b, tag));
    }
    let univ_coords: Vec<String> = tagged
        .iter()
        .filter(|(_, t)| matches!(t, PiTag::Univ))
        .map(|(b, _)| b.ident.to_string())
        .collect();
    let coord_names: Vec<String> = tagged.iter().map(|(b, _)| b.ident.to_string()).collect();

    // ── pass 2: resolve — the coords, the record fields, the level pieces. ──
    let mut coords: Vec<PiCoord> = Vec::new();
    let mut fields: Vec<PiField> = Vec::new();
    let mut pieces: Vec<LevelTree> = Vec::new();
    for (b, tag) in &tagged {
        let span = b.span;
        match tag {
            PiTag::Univ => {
                coords.push(PiCoord {
                    name: b.ident.clone(),
                    span,
                    param_bound: kernel_bound(convention::kernel::UNIV, span),
                    atb_bound: kernel_bound(convention::kernel::UNIV, span),
                });
                // the parse rule: `x: Univ` → contributes x.
                pieces.push(LevelTree::Param {
                    name: b.ident.clone(),
                    span: b.ident.span(),
                });
            }
            PiTag::Type(level) => {
                let param = SiteBound {
                    chain: vec![kernel_path(convention::kernel::TYPE, span)],
                    args: vec![SiteArg::Pos(pi_level_site(level, &univ_coords, PiSite::Param)?)],
                    span,
                };
                let atb = SiteBound {
                    chain: vec![kernel_path(convention::kernel::TYPE, span)],
                    args: vec![SiteArg::Pos(pi_level_site(level, &univ_coords, PiSite::Atb)?)],
                    span,
                };
                coords.push(PiCoord {
                    name: b.ident.clone(),
                    span,
                    param_bound: param,
                    atb_bound: atb,
                });
                // the COORD rule: `x: Type<W>` → contributes W (the old
                // bound-binder `Succ<W>` rule is DEAD — p16 ruling 1).
                pieces.push(pi_level_leaf(level, &univ_coords)?);
            }
            PiTag::Member(r) => {
                fields.push(PiField {
                    name: b.ident.clone(),
                    span,
                    bound: pi_as_trait_bound(r, &coord_names, PiSite::Param)?,
                });
                // the parse rule: `x: D::AsTrait<..>` → OfType<D::AsType<..>>.
                pieces.push(LevelTree::OfType {
                    inner: pi_as_type_expr(r, &coord_names)?,
                    span: r.span,
                });
            }
            PiTag::Judgement(ty) => {
                fields.push(PiField {
                    name: b.ident.clone(),
                    span,
                    bound: SiteBound {
                        chain: vec![kernel_path(convention::kernel::TYPE_CHECK, span)],
                        args: vec![SiteArg::Pos(pi_resolve_expr(ty, &coord_names, PiSite::Param)?)],
                        span,
                    },
                });
                // the parse rule: `x: TypeCheck<Expr>` → OfType<Expr>.
                pieces.push(LevelTree::OfType {
                    inner: pi_resolve_expr(ty, &coord_names, PiSite::Param)?,
                    span: ty.span(),
                });
            }
        }
    }

    Ok(PiTelescope {
        coords,
        fields,
        pieces,
        coord_names,
    })
}

/// The decl zfn analysis: telescope → coords + record fields, the codomain
/// per-site, the level fold + its rides ledger — the plan that decides the
/// entire probe-16 ListBinOp emission.
pub fn plan_decl_zfn(def: &DeclZfnDef) -> Result<DeclZfnPlan, Error> {
    // ── the shared coord-scheme classification (name hygiene, coords,
    //    fields, the fold pieces) — T6's restated zfn telescope shares it.
    let tel = classify_pi_telescope(&def.telescope)?;
    let coords = tel.coords;
    let fields = tel.fields;
    let coord_names = tel.coord_names;

    // ── the codomain — per-site resolved; the return piece joins the fold. ──
    let mut pieces = tel.pieces;
    let codomain = match &def.codomain {
        Codomain::AsTrait(r) => {
            pieces.push(LevelTree::OfType {
                inner: pi_as_type_expr(r, &coord_names)?,
                span: r.span,
            });
            PiCodomain {
                plain: pi_as_trait_bound(r, &coord_names, PiSite::Param)?,
                atb: pi_as_trait_bound(r, &coord_names, PiSite::Atb)?,
                span: r.span,
            }
        }
        Codomain::EqSugar(lhs, rhs) => {
            // The DESUGAR (the spec's site): `A = B` ↝
            // `dtt::Eq::AsTrait<X = A, Y = B>` — the kernel's Eq domain,
            // with the value coordinates spelled from the sugar's sides.
            // The Prop-tier Pi itself (the impredicative Forall, p11) is a
            // later slice — report the desugared spelling with the refusal.
            let x = pi_resolve_expr(lhs, &coord_names, PiSite::Param)?;
            let y = pi_resolve_expr(rhs, &coord_names, PiSite::Param)?;
            return Err(analyze_err(
                format!(
                    "the Eq-sugar codomain desugars to `dtt::Eq::AsTrait<X = {}, Y = {}>` — \
                     the Prop-tier Pi (the impredicative Forall; no level contribution) is a \
                     later slice (T7/T9); the decl zfn slice emits the Type tier",
                    site_key(&x),
                    site_key(&y),
                ),
                lhs.span(),
            ));
        }
    };

    // ── the level fold: dedup, the raw tree, the rides ledger. ──
    if pieces.is_empty() {
        return Err(analyze_err(
            "the level fold is empty — a Type-tier Pi must contribute at least one level \
             piece (a `Universe` coordinate, a `Type<W>` coordinate, or a member level)",
            def.span,
        ));
    }
    let fold = level_fold::fold(pieces);

    // ── emission law 4: every InU alias parameter must appear in the alias
    //    body (E0091) — the coord scheme expects each type coordinate to be
    //    carried by some OfType piece.
    let mut mentioned: Vec<String> = Vec::new();
    fold.tree.mentions(&mut mentioned);
    for c in &coords {
        if !mentioned.contains(&c.name.to_string()) {
            return Err(analyze_err(
                format!(
                    "emission law 4: the coordinate `{}` does not appear in the level fold — \
                     every `InU` alias parameter must appear in the alias body (E0091); the \
                     coord scheme expects each type coordinate to be carried by some \
                     `OfType<D::AsType<..>>` piece",
                    c.name
                ),
                c.span,
            ));
        }
    }

    Ok(DeclZfnPlan {
        name: def.name.clone(),
        span: def.span,
        coords,
        fields,
        codomain,
        fold,
    })
}

// ── the decl zfn site table ──

/// Resolve one surface expr at a Pi site: a telescope coordinate becomes
/// the site's mention (plain at params, `Self::` at the AsTrait/Interface
/// ATB decls); anything else passes verbatim (rustc judges those).
/// `Self::` mentions are rejected — the decl's surface has no interface for
/// them to project (that is the subscription's form, T6).
fn pi_resolve_expr(e: &Expr, coord_names: &[String], site: PiSite) -> Result<SiteExpr, Error> {
    match e {
        Expr::Ident(id) => {
            if coord_names.contains(&id.to_string()) {
                Ok(match site {
                    PiSite::Param => SiteExpr::Path {
                        segments: vec![id.clone()],
                        args: Vec::new(),
                        span: id.span(),
                    },
                    PiSite::Atb => SiteExpr::SelfMention {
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
            "`Self::` mentions are the subscription's form (a zfn body's Interface); the \
             decl zfn names its telescope coordinates directly",
            *span,
        )),
        Expr::Qualified { path, args, span } | Expr::Apply { path, args, span } => {
            let args = args
                .iter()
                .map(|a| pi_resolve_expr(a, coord_names, site))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(SiteExpr::Path {
                segments: path.segments.clone(),
                args,
                span: *span,
            })
        }
    }
}

/// A level expr at a Pi site: constants print as kernel paths (`dtt::Lx`);
/// parameters must name a `Universe` coordinate (plain at Param,
/// `Self::`-mentioned at the ATB decls).
fn pi_level_site(
    level: &LevelExpr,
    univ_coords: &[String],
    site: PiSite,
) -> Result<SiteExpr, Error> {
    match level {
        LevelExpr::Const { level, span } => {
            let name = pi_level_const_name(&level.kind, *span)?;
            Ok(kernel_level_site(name, *span))
        }
        LevelExpr::Param(id) => {
            if !univ_coords.contains(&id.to_string()) {
                return Err(analyze_err(
                    format!(
                        "the level parameter `{id}` must be a `Universe` coordinate of the \
                         telescope (the coord scheme: `Type<W>`'s W is a level, named by a \
                         `Universe` binder)"
                    ),
                    id.span(),
                ));
            }
            Ok(match site {
                PiSite::Param => SiteExpr::Path {
                    segments: vec![id.clone()],
                    args: Vec::new(),
                    span: id.span(),
                },
                PiSite::Atb => SiteExpr::SelfMention {
                    member: id.clone(),
                    span: id.span(),
                },
            })
        }
    }
}

/// The COORD-rule contribution of `x: Type<W>`: the level leaf `W` (a
/// `Universe` coordinate parameter or a kernel constant).
fn pi_level_leaf(level: &LevelExpr, univ_coords: &[String]) -> Result<LevelTree, Error> {
    match level {
        LevelExpr::Const { level, span } => Ok(LevelTree::Const {
            name: pi_level_const_name(&level.kind, *span)?,
            span: *span,
        }),
        LevelExpr::Param(id) => {
            if !univ_coords.contains(&id.to_string()) {
                return Err(analyze_err(
                    format!(
                        "the level parameter `{id}` must be a `Universe` coordinate of the \
                         telescope (the coord scheme: `Type<W>`'s W is a level, named by a \
                         `Universe` binder)"
                    ),
                    id.span(),
                ));
            }
            Ok(LevelTree::Param {
                name: id.clone(),
                span: id.span(),
            })
        }
    }
}

/// The kernel level-constant name (the Type tier; `LProp` is the kernel's
/// Eq story).
fn pi_level_const_name(kind: &LevelKind, span: Span) -> Result<&'static str, Error> {
    match kind {
        LevelKind::L0 => Ok(convention::kernel::L0),
        LevelKind::L1 => Ok(convention::kernel::L1),
        LevelKind::L2 => Ok(convention::kernel::L2),
        LevelKind::LProp => Err(analyze_err(
            "Prop-tier levels are the kernel's story (`dtt::Eq`); the decl zfn slice emits \
             the Type tier",
            span,
        )),
    }
}

/// `D::AsTrait<..>` as a bound at a Pi site — crate-rooted (the emitted
/// module is rooted at the user crate; the convention places the domains at
/// its root), the args re-spelled per the site.
fn pi_as_trait_bound(
    r: &AsTraitRef,
    coord_names: &[String],
    site: PiSite,
) -> Result<SiteBound, Error> {
    let span = r.span;
    let args = r
        .args
        .iter()
        .map(|a| match a {
            AsArg::Expr(e) => {
                Ok(SiteArg::Pos(pi_resolve_expr(e, coord_names, site)?))
            }
            AsArg::Coord(c) => Ok(SiteArg::Named {
                name: c.ident.clone(),
                expr: pi_resolve_expr(&c.expr, coord_names, site)?,
            }),
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(SiteBound {
        chain: vec![vec![
            convention::ident(convention::user::CRATE, span),
            r.domain.clone(),
            convention::ident(convention::traits::AS_TRAIT, span),
        ]],
        args,
        span,
    })
}

/// The domain of a `D::AsTrait<..>` field bound (the membership's owner) —
/// `pi_as_trait_bound`'s `crate::{Domain}::AsTrait` chain, second segment.
/// `None` for every other bound shape (a `TypeCheck` judgement).
pub(crate) fn pi_bound_domain(b: &SiteBound) -> Option<&Ident> {
    let chain = b.chain.first()?;
    if chain.len() == 3
        && chain[0].to_string() == convention::user::CRATE
        && chain[2].to_string() == convention::traits::AS_TRAIT
    {
        Some(&chain[1])
    } else {
        None
    }
}

/// `D::AsType<Val1, ..>` — the term-position spelling of an `AsTrait` ref,
/// for the level fold's `OfType` piece (some_thoughts.md's verbatim rule:
/// the coord names drop, the VALUES keep their order).
fn pi_as_type_expr(r: &AsTraitRef, coord_names: &[String]) -> Result<SiteExpr, Error> {
    let span = r.span;
    let args = r
        .args
        .iter()
        .map(|a| {
            let e = match a {
                AsArg::Expr(e) => e,
                AsArg::Coord(c) => &c.expr,
            };
            pi_resolve_expr(e, coord_names, PiSite::Param)
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(SiteExpr::Path {
        segments: vec![
            convention::ident(convention::user::CRATE, span),
            r.domain.clone(),
            convention::ident(convention::traits::AS_TYPE, span),
        ],
        args,
        span,
    })
}

// ── the fixed-name guard (the Pi's module tree) ──

/// A surface name that would collide with a fixed name of the Pi's emission
/// — the module tree's items, the minted ATB/param names, and the kernel
/// traits the emission imports unqualified — is rejected. (Shared with the
/// zfn slice's pattern bindings — T6.)
pub(crate) fn check_pi_fixed(id: &Ident) -> Result<(), Error> {
    const FIXED: &[&str] = &[
        // the module tree
        convention::modules::FORMATION,
        convention::modules::INTRO,
        convention::modules::ELIM,
        convention::modules::CONV,
        convention::members::SEALED,
        convention::members::SEAL,
        // the emitted traits / carriers / aliases
        convention::traits::GATE,
        convention::traits::AS_TRAIT,
        convention::traits::AS_TYPE,
        convention::traits::DOMAIN,
        convention::traits::INTERFACE,
        convention::traits::LAMBDA,
        convention::traits::COMPUTE,
        convention::traits::TYPE_MOTIVE,
        convention::traits::TYPE_FAMILY,
        convention::traits::TYPE_MOTIVE_DOMAIN,
        convention::minted::IN_U,
        convention::minted::APPLY,
        // the minted params / ATBs
        convention::minted::M,
        convention::minted::INPUT,
        convention::minted::APPLY_F,
        convention::minted::IFACE_PARAM,
        // the kernel traits the emission imports unqualified
        convention::kernel::UNIV,
        convention::kernel::TYPE,
        convention::kernel::TYPE_CHECK,
        convention::kernel::INFER_UNIV,
        convention::kernel::INFER_TYPE,
        convention::kernel::MAX,
        convention::kernel::OF_TYPE,
        convention::kernel::LMAX,
        convention::kernel::LSUCC,
        convention::kernel::SUCC,
        convention::kernel::EQ,
        // NOTE: the level constants (`L0`/`L1`/`L2`) are NOT guarded here —
        // unlike the zenum slice, this emission never imports them
        // unqualified (a `Const` fold leaf prints `dtt::Lx`, fully
        // qualified), so the golden's own `L1`/`L2` term-arg names are
        // legal surface (p16:279's telescope).
        "dtt",
        "crate",
        "super",
        "Self",
    ];
    let name = id.to_string();
    if FIXED.contains(&name.as_str()) {
        Err(analyze_err(
            format!(
                "`{name}` is a fixed name of the decl zfn emission's module tree; rename \
                 the surface name"
            ),
            id.span(),
        ))
    } else {
        Ok(())
    }
}
