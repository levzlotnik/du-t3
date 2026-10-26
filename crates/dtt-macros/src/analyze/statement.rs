//! PHASE 2 (the theorem/proof slice, T7) — the statement desugar: the
//! construction site of the statement plan (full_project §`dtt-macros`:
//! analyze decides EVERYTHING; T9's emitter only prints).
//!
//! Emission stays deferred: a well-formed theorem still reports itself as
//! not yet emitted (one spanned `compile_error!` per node). What this pass
//! adds is the DESUGAR — the `A = B` statement sugar lowering to the kernel
//! Eq's four coordinates, landing typed in `plan/statement.rs` — and, with
//! it, the statement position's own spanned analysis errors (unknown names,
//! `Self::` mentions, duplicate telescope names), which now surface ahead
//! of the generic not-yet report.
//!
//! The ruling encoded (dtt_design_rework §Universe Levels, the
//! `: Expr1 = Expr2` row — the exact formulas):
//!
//! ```text
//! A = B  ↝  dtt::Eq::AsTrait<U = dtt::OfTerm<A>, T = <A as dtt::InferType>::Type, X = A, Y = B>
//! ```
//!
//!   - `U = OfTerm<A>` — the level of the equated terms' type (the kernel
//!     alias, dtt: univ/algebra.rs:44);
//!   - `T = TypeOf<A>` — the terms' type; the kernel has no `TypeOf` alias,
//!     so the coordinate spells the expansion `<A as dtt::InferType>::Type`;
//!   - `X = A`, `Y = B` — the sides;
//!   - the statement's output universe is `LProp` — NO level piece joins any
//!     fold (p11: Prop-tier Pi formation needs no level params at all), so
//!     the theorem plan carries no level fold.
//!
//! A statement that is already an AsTrait path passes through. The
//! telescope's Forall classification (the Prop-tier Pi — the AsProp/
//! PropFamily image of `decl zfn`, full_project §Roadmap) is T9's, per the
//! T8 probe's ruling; the statement resolves against the telescope's NAMES
//! alone, and the proof bodies stay parse-only (T9 owns their lowering).

use proc_macro2::{Ident, Span};

use crate::convention;
use crate::diagnostics::{Error, ErrorKind};
use crate::plan::statement::{EqCoords, StatementPlan, TheoremPlan};
use crate::plan::zstruct::{SiteArg, SiteBound, SiteExpr};
use crate::syntax::decl_zfn::Codomain;
use crate::syntax::expr::{AsArg, Expr};
use crate::syntax::proof::TheoremDef;

/// A spanned analysis error — an emission-law violation.
fn analyze_err(msg: impl Into<String>, span: Span) -> Error {
    Error {
        inner: ErrorKind::Analyze { msg: msg.into() },
        span,
    }
}

/// The theorem analysis: telescope name hygiene + the statement desugar —
/// the plan T9's emitter consumes. The telescope is NOT classified here
/// (the Forall's coords-vs-fields split and the fixed-name guard of its
/// module tree are T9's, after the T8 probe's ruling); only the names are
/// collected, as the statement's scope table.
pub fn plan_theorem(def: &TheoremDef) -> Result<TheoremPlan, Error> {
    // ── the telescope: pairwise-distinct names, in order (the scope). ──
    let mut telescope_names: Vec<Ident> = Vec::new();
    for b in &def.telescope.bounds {
        let name = b.ident.to_string();
        if telescope_names.iter().any(|n| n.to_string() == name) {
            return Err(analyze_err(
                format!("duplicate name `{}` in the telescope", b.ident),
                b.ident.span(),
            ));
        }
        telescope_names.push(b.ident.clone());
    }
    let scope: Vec<String> = telescope_names.iter().map(|n| n.to_string()).collect();

    // ── the statement desugar / pass-through. ──
    let statement = match &def.statement {
        Codomain::EqSugar(lhs, rhs) => {
            let x = resolve(lhs, &scope)?;
            let y = resolve(rhs, &scope)?;
            // U — the level of the equated terms' type: `dtt::OfTerm<A>`
            // (the kernel alias; dtt_design_rework: `univ::OfTerm<Expr1>`).
            let span = lhs.span();
            let u = SiteExpr::Path {
                segments: vec![
                    convention::ident(convention::kernel::CRATE, span),
                    convention::ident(convention::kernel::OF_TERM, span),
                ],
                args: vec![x.clone()],
                span,
            };
            // T — the equated terms' type: `<A as dtt::InferType>::Type`
            // (the rework's `TypeOf<A>`; the kernel spells the expansion).
            let t = SiteExpr::TraitProj {
                of: Box::new(x.clone()),
                path: vec![
                    convention::ident(convention::kernel::CRATE, span),
                    convention::ident(convention::kernel::INFER_TYPE, span),
                ],
                member: convention::ident(convention::kernel::TYPE_ATB, span),
                span,
            };
            let span = lhs.span().join(rhs.span()).unwrap_or(lhs.span());
            StatementPlan::Eq(EqCoords { u, t, x, y, span })
        }
        Codomain::AsTrait(r) => {
            let span = r.span;
            let args = r
                .args
                .iter()
                .map(|a| match a {
                    AsArg::Expr(e) => Ok(SiteArg::Pos(resolve(e, &scope)?)),
                    AsArg::Coord(c) => Ok(SiteArg::Named {
                        name: c.ident.clone(),
                        expr: resolve(&c.expr, &scope)?,
                    }),
                })
                .collect::<Result<Vec<_>, Error>>()?;
            // The kernel Eq domain is `dtt::`-rooted — the desugar target's
            // own domain (the same spelling the T5 EqSugar refusal reports;
            // convention::kernel::EQ, a reserved name — `check_pi_fixed`
            // bars it as a telescope param). Every other domain is
            // user-crate-rooted (the decl zfn codomain's rule: the
            // convention places the emitted domains at the user crate's
            // root).
            let root = if r.domain.to_string() == convention::kernel::EQ {
                convention::kernel::CRATE
            } else {
                convention::user::CRATE
            };
            let bound = SiteBound {
                chain: vec![vec![
                    convention::ident(root, span),
                    r.domain.clone(),
                    convention::ident(convention::traits::AS_TRAIT, span),
                ]],
                args,
                span,
            };
            StatementPlan::AsTrait { bound, span }
        }
    };

    Ok(TheoremPlan {
        name: def.name.clone(),
        span: def.span,
        telescope_names,
        statement,
    })
}

/// Resolve one surface expr of the statement against the telescope names
/// (the plain param-site spelling): a telescope name prints as itself; a
/// qualified path passes verbatim (the emission imports the domains —
/// rustc judges those); a bare unknown ident is REJECTED — the statement
/// is the theorem's meaning, and a bare ident names a telescope
/// coordinate (the zfn arm-RHS discipline, `analyze/match.rs`'s scope
/// error); `Self::` mentions are the subscription's form (the theorem
/// surface has no interface).
fn resolve(e: &Expr, scope: &[String]) -> Result<SiteExpr, Error> {
    match e {
        Expr::Ident(id) => {
            if scope.contains(&id.to_string()) {
                Ok(SiteExpr::Path {
                    segments: vec![id.clone()],
                    args: Vec::new(),
                    span: id.span(),
                })
            } else {
                let names = if scope.is_empty() {
                    "the telescope is empty".to_string()
                } else {
                    format!("the in-scope names are: {}", scope.join(", "))
                };
                Err(analyze_err(
                    format!(
                        "`{id}` is not in scope here — {names} (the theorem's telescope; a \
                         bare ident names a telescope coordinate, everything else is a \
                         qualified path)",
                    ),
                    id.span(),
                ))
            }
        }
        Expr::SelfPath { span, .. } => Err(analyze_err(
            "`Self::` mentions are the subscription's form (a zfn body's Interface); the \
             theorem names its telescope coordinates directly",
            *span,
        )),
        Expr::Qualified { path, args, span } | Expr::Apply { path, args, span } => {
            let args = args
                .iter()
                .map(|a| resolve(a, scope))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(SiteExpr::Path {
                segments: path.segments.clone(),
                args,
                span: *span,
            })
        }
    }
}
