//! `ZenumDef`, `Ctor`, `CtorArg` — the zenum productions (dtt_design §zenum
//! BNF).

use proc_macro2::{Ident, Span};

use super::expr::{AsTraitRef, Expr, LevelExpr};
use super::telescope::{PatBinding, Telescope};

/// `zenum_def ::= "zenum" ident telescope? ":" "Type" "<" level_expr ">"
///                "{" ctor ("," ctor)* ","? "}"`
#[derive(Debug)]
pub struct ZenumDef {
    pub name: Ident,
    pub telescope: Telescope,
    /// The head's universe — a level constant (`Nat: Type<L1>`) or a level
    /// parameter (`List<..>: Type<U>`).
    pub level: LevelExpr,
    pub ctors: Vec<Ctor>,
    pub span: Span,
}

/// `ctor ::= ident ("<" ctor_arg ("," ctor_arg)* ","? ">")? (":" as_trait_ref)?`
///
/// A ctor without a `:` target defaults to `Domain::AsTrait<{FormArgs}>`
/// (the defaulting is analysis'; the target is stored as `None`).
#[derive(Debug)]
pub struct Ctor {
    pub name: Ident,
    pub args: Vec<CtorArg>,
    pub target: Option<AsTraitRef>,
    pub span: Span,
}

/// `ctor_arg ::= expr | pat_binding` — an existing param re-instantiated
/// (`U`, `T`) or a fresh pattern binding (`Head: TypeCheck<T>`).
#[derive(Debug)]
pub enum CtorArg {
    Expr(Expr),
    Binding(PatBinding),
}
