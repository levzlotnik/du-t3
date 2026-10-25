//! `TheoremDef`, `ProofDef` — the reasoning layer's surface. Reserved from day
//! one: the grammar is PINNED here (parse-only); emission is permanently
//! deferred to T9, which holds the final ruling on the body forms.

use proc_macro2::{Ident, Span};

use super::decl_zfn::Codomain;
use super::expr::Expr;
use super::telescope::Telescope;
use super::zfn::{CongrTactic, Match};

/// `theorem_def ::= "theorem" ident telescope? ":" codomain ";"`
///
/// A statement — a telescope ending in a Prop. The `A = B` statement sugar is
/// the codomain's EqSugar form (→ `Eq::AsTrait<X = .., Y = ..>` at analysis).
#[derive(Debug)]
pub struct TheoremDef {
    pub name: Ident,
    pub telescope: Telescope,
    pub statement: Codomain,
    pub span: Span,
}

/// `proof_def ::= "proof" ident "{" proof_body "}"`
///
/// The proof inhabits the named theorem (the target), restating nothing — the
/// subscription shape is T9's ruling.
#[derive(Debug)]
pub struct ProofDef {
    pub target: Ident,
    pub body: ProofBody,
    pub span: Span,
}

/// `proof_body ::= match | congr | expr` — the proof composes from the
/// validated pieces: a direct witness (`Eq::Refl<..>`), induction (a
/// Prop-tier match), the congruence delegation, or an appeal (`Apply` of
/// another theorem — the syntactic call-surface form).
#[derive(Debug)]
pub enum ProofBody {
    Witness(Expr),
    Induction(Match),
    Congruence(CongrTactic),
    Appeal(Expr),
}
