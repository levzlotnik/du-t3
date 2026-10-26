//! `TheoremDef`, `ProofDef` — the reasoning layer's surface. Reserved from day
//! one: the grammar is PINNED here (parse-only); emission is permanently
//! deferred to T9, which holds the final ruling on the body forms.
//!
//! T7 pins the grammar in full and lands the statement DESUGAR
//! (`analyze/statement.rs` → `plan/statement.rs`): the `A = B` statement
//! sugar ↝ the kernel Eq's four coordinates, an AsTrait-path statement
//! passes through, and the body's four forms are complete — induction
//! (a match, the zfn productions shared), a direct witness, the congr!
//! delegation tactic, and the appeals (`by {Theorem}<{args}>` — T7,
//! minted at parse into the `{Theorem}::Apply<{args}>` call-surface
//! expr — and that call-surface form itself, T2's).

use proc_macro2::{Ident, Span};

use super::decl_zfn::Codomain;
use super::expr::Expr;
use super::telescope::Telescope;
use super::zfn::{CongrTactic, Match};

/// `theorem_def ::= "theorem" ident telescope? ":" codomain ";"`
///
/// A statement — a telescope ending in a Prop. The `A = B` statement sugar is
/// the codomain's EqSugar form (→ the kernel Eq's four coordinates at
/// analysis — `U = OfTerm<A>`, `T = TypeOf<A>`, `X = A`, `Y = B`, per
/// dtt_design_rework §Universe Levels; `analyze/statement.rs`).
#[derive(Debug)]
pub struct TheoremDef {
    pub name: Ident,
    pub telescope: Telescope,
    pub statement: Codomain,
    pub span: Span,
}

/// `proof_def ::= "proof" ident "{" proof_body "}" ";"?`
///
/// The proof inhabits the named theorem (the target), restating nothing — the
/// subscription shape is T9's ruling. The trailing `;` is optional (the
/// spec's `};` spelling; the T2 spelling stays legal).
#[derive(Debug)]
pub struct ProofDef {
    pub target: Ident,
    pub body: ProofBody,
    pub span: Span,
}

/// `proof_body ::= match | congr | by_appeal | expr` — the proof composes
/// from the validated pieces: a direct witness (`Eq::Refl<..>`, ctor
/// applications), induction (a Prop-tier match — the zfn productions
/// shared), the congruence delegation (`Eq::congr!(H: A = B, Z =>
/// F<.., Z>: T)`), or an appeal — the `by {Theorem}<{args}>` form (T7,
/// minted at parse into the call-surface expr) or the
/// `{Theorem}::Apply<{args}>` call-surface form itself.
#[derive(Debug)]
pub enum ProofBody {
    Witness(Expr),
    Induction(Match),
    Congruence(CongrTactic),
    Appeal(Expr),
}
