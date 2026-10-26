//! `Telescope`, `Bound`, `BoundRhs`, `PatBinding` — the shared bound
//! productions (dtt_design §Grammar).

use proc_macro2::{Ident, Span};

use super::expr::{AsTraitRef, Expr, LevelExpr};
use super::zstruct::TraitBound;

/// `telescope ::= bound ("," bound)*` — possibly empty (a node head may omit
/// the `<…>`; an empty telescope is the empty vector).
#[derive(Debug)]
pub struct Telescope {
    pub bounds: Vec<Bound>,
    pub span: Span,
}

/// `bound ::= ident ":" bound_rhs`.
#[derive(Debug)]
pub struct Bound {
    pub ident: Ident,
    pub rhs: BoundRhs,
    pub span: Span,
}

/// `bound_rhs ::= "Universe" | "Type" "<" level_expr ">" | "TypeCheck" "<" expr ">"
///              | ident "::" "AsTrait" "<" as_args ">" | expr "=" expr
///              | trait_bound`
///
/// (The kernel spelling `Univ` is also accepted for `Universe` — the surface
/// examples in dtt_design.md and some_thoughts.md use both. The
/// `trait_bound` form is the zstruct telescope's coordinate bound — `E:
/// Entity + ?Sized`, `C: Container<V>` — per dtt_design §zstruct's BNF.)
#[derive(Debug)]
pub enum BoundRhs {
    /// `U: Universe` — a universe coordinate.
    Universe { span: Span },
    /// `T: Type<U>` — a type coordinate at the level expr.
    Type(LevelExpr),
    /// `Head: TypeCheck<T>` — the typing judgement as a bound.
    TypeCheck(Expr),
    /// `L1: List::AsTrait<U = U, T = T>` — membership in our own type.
    AsTrait(AsTraitRef),
    /// `H_Eq: L1 = L2` — hypothesis sugar (desugars to `Eq::AsTrait<X = ..,
    /// Y = ..>` at analysis; the desugar is T5's, the parse is ours).
    EqSugar(Expr, Expr),
    /// `E: Entity + ?Sized` — a plain user-trait bound (the zstruct
    /// telescope's coordinates; also usable wherever a bound parses).
    Trait(TraitBound),
}

/// `pat_binding ::= ident ":" bound_rhs` — a fresh binding in ctor/arm
/// argument position (`Head: TypeCheck<T>`, `Tail: List::AsTrait<..>`); the
/// same shape as `Bound`, in pattern position.
#[derive(Debug)]
pub struct PatBinding {
    pub ident: Ident,
    pub rhs: BoundRhs,
    pub span: Span,
}
