//! The theorem-statement plan — the desugar IR (T7's slice of the reasoning
//! layer's plan; `plan/proof.rs` — the proof-BODY plan — stays reserved for
//! T9, which owns the emission). Every decision is made here as data:
//! `analyze/statement.rs` (the desugar) resolves the surface into these
//! types and T9's emitter only prints (full_project §`dtt-macros`: the
//! plan layer makes the emitter dumb).
//!
//! The desugar (dtt_design §zfn's `ret_type` comment + dtt_design_rework
//! §Universe Levels, the `: Expr1 = Expr2` row — the exact formulas, not a
//! paraphrase):
//!
//! ```text
//! A = B  ↝  dtt::Eq::AsTrait<
//!              U = dtt::OfTerm<A>,                  // the level of the equated terms' type
//!              T = <A as dtt::InferType>::Type,     // the terms' type (the rework's TypeOf<A>)
//!              X = A,                               // the LHS
//!              Y = B>                               // the RHS
//! ```
//!
//! Both projections are carried by the LHS (`Expr1`): U is the level of the LHS's
//! type (`univ::OfTerm<Expr1>` — the kernel has the alias,
//! dtt: univ/algebra.rs:44), T is the LHS's type (`TypeOf<Expr1>` — the
//! kernel has NO `TypeOf` alias, so the coordinate spells the expansion
//! `<A as dtt::InferType>::Type`). A statement that is already an AsTrait
//! path passes through.
//!
//! The statement's output universe is `LProp` — the Prop tier contributes
//! NO level piece to any fold (p11: Prop-tier Pi formation needs no level
//! params at all; the rework: "its output universe is `LProp`"), so this
//! plan carries no level fold. The telescope's Forall classification (the
//! Prop-tier Pi — the AsProp/PropFamily image of `decl zfn`, full_project
//! §Roadmap) is T9's, per the T8 probe's ruling; the plan carries the
//! telescope's NAMES only (the scope the statement resolved against).

#![allow(dead_code)] // consumed by emit/ from T9 (the Forall + proof-body
                     // emitters); the T7 unit tests read the shapes via
                     // the desugar, like convention.rs's constants pre-T3.

use proc_macro2::{Ident, Span};

use super::zstruct::{SiteBound, SiteExpr};

/// The desugared theorem statement — the Prop the theorem asserts, in the
/// shape T9's emitter consumes directly.
#[derive(Debug)]
pub enum StatementPlan {
    /// `A = B` — the Eq sugar, desugared to the kernel Eq's four
    /// coordinates. The bound head is the desugar's FIXED target —
    /// `dtt::Eq::AsTrait` (convention::kernel::EQ; the variant itself
    /// pins it) — and the coordinates fill its four ATB positions
    /// (convention::eq::{U, T, X, Y}, the kernel Eq's ATB names).
    Eq(EqCoords),
    /// `{Domain}::AsTrait<..>` — already the bound-position spelling of a
    /// Prop; passes through (the kernel `Eq` domain resolves
    /// `dtt::`-rooted — the desugar target's own domain; every other
    /// domain is user-crate-rooted, the decl zfn codomain's rule).
    AsTrait { bound: SiteBound, span: Span },
}

/// The kernel Eq's four ATB coordinates (crates/dtt/src/eq.rs:17-20 — the
/// desugar target's own shape), per the rework's
/// `Eq::AsTrait<U = univ::OfTerm<Expr1>, T = TypeOf<Expr1>, Expr1, Expr2>`
/// — U and T both project off the LHS.
#[derive(Debug)]
pub struct EqCoords {
    /// U — the level of the equated terms' type: `dtt::OfTerm<{x}>`.
    pub u: SiteExpr,
    /// T — the equated terms' type: `<{x} as dtt::InferType>::Type` (the
    /// rework names it `TypeOf<A>`; the kernel has the `OfTerm` alias but
    /// not `TypeOf`, so the coordinate spells the expansion).
    pub t: SiteExpr,
    /// X — the LHS term (the desugar's projection subject).
    pub x: SiteExpr,
    /// Y — the RHS term.
    pub y: SiteExpr,
    /// The statement's surface span (the minting span of the desugared
    /// bound — `A = B`'s extent).
    pub span: Span,
}

/// The theorem plan (T7's slice): the name, the telescope's names, and the
/// desugared statement. The Forall classification of the telescope (the
/// Prop-tier Pi's formation) and the proof-body lowering are T9's.
#[derive(Debug)]
pub struct TheoremPlan {
    pub name: Ident,
    pub span: Span,
    /// The telescope's names, in order (the scope the statement's exprs
    /// resolved against; the T9 emitter threads them into the Forall).
    pub telescope_names: Vec<Ident>,
    pub statement: StatementPlan,
}
