//! `Expr`, `Path`, `Coord`, `AsTraitRef`, `Level` — the shared expression
//! productions (dtt_design §Grammar).

use proc_macro2::{Ident, Span};

/// A universe-level constant — `level ::= "L0" | "L1" | "L2" | "LProp"`.
#[derive(Debug)]
pub struct Level {
    pub kind: LevelKind,
    pub span: Span,
}

#[derive(Debug)]
pub enum LevelKind {
    L0,
    L1,
    L2,
    LProp,
}

/// A universe-level expression: a constant or a level parameter (`Type<U>`
/// vs `Type<L1>`). Levels are computed, never declared — the surface only
/// ever names a constant or a parameter; `Max`/`Succ` trees are macro-minted.
#[derive(Debug)]
pub enum LevelExpr {
    Const { level: Level, span: Span },
    Param(Ident),
}

impl LevelExpr {
    pub fn span(&self) -> Span {
        match self {
            LevelExpr::Const { span, .. } => *span,
            LevelExpr::Param(ident) => ident.span(),
        }
    }
}

/// A two-segment qualified path: `Domain::Name` (`List::Nil`,
/// `Concat::Apply`). The grammar pins two segments.
#[derive(Debug)]
pub struct Path {
    pub segments: Vec<Ident>,
    pub span: Span,
}

/// `expr ::= ident | "Self" "::" ident | ident "::" ident ("<" expr_list ">")?`
#[derive(Debug)]
pub enum Expr {
    /// A bare identifier — `U`, `T`, `L2` (also a bare `Self`).
    Ident(Ident),
    /// `Self::Member` — a coordinate projection on the current interface.
    SelfPath { member: Ident, span: Span },
    /// `Domain::Name<Args>` — a qualified term/type.
    Qualified { path: Path, args: Vec<Expr>, span: Span },
    /// `{Name}::Apply<Args>` — THE call surface (the last segment is the
    /// convention's `Apply`); an arm-RHS `Apply` of the zfn's own name is the
    /// recursive call (the IH — analyze's to detect, T6).
    Apply { path: Path, args: Vec<Expr>, span: Span },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Ident(ident) => ident.span(),
            Expr::SelfPath { span, .. } | Expr::Qualified { span, .. } | Expr::Apply { span, .. } => {
                *span
            }
        }
    }
}

/// `coord ::= ident "=" expr` — a named argument in `AsTrait<..>` position.
#[derive(Debug)]
pub struct Coord {
    pub ident: Ident,
    pub expr: Expr,
    pub span: Span,
}

/// One argument inside `<…>`: a positional expr or a named coord
/// (`as_args ::= (coord | expr) ("," (coord | expr))*`).
#[derive(Debug)]
pub enum AsArg {
    Expr(Expr),
    Coord(Coord),
}

/// `as_trait_ref ::= ident "::" "AsTrait" ("<" as_args ">")?` — the
/// bound-position spelling of a type (the `AsTrait` segment is the
/// convention's fixed name — not stored).
#[derive(Debug)]
pub struct AsTraitRef {
    pub domain: Ident,
    pub args: Vec<AsArg>,
    pub span: Span,
}
