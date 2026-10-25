//! `ZstructDef`, `Member`, `TraitBound` — the zstruct productions (dtt_design
//! §zstruct BNF).

use proc_macro2::{Ident, Span};

use super::expr::{AsArg, Expr, LevelExpr};
use super::telescope::Telescope;

/// `zstruct_def ::= "zstruct" ident telescope? ":" "Type" "<" level_expr ">"
///                 "{" member* "}"`
#[derive(Debug)]
pub struct ZstructDef {
    pub name: Ident,
    pub telescope: Telescope,
    pub level: LevelExpr,
    pub members: Vec<Member>,
    pub span: Span,
}

/// `member ::= "type" ident (":" | "<" gat_arg_list ">":) trait_bound ";"
///           | "const" ident ":" expr ";"
///           | "fn" ident "(" fn_params ")" "->" expr ";"`
#[derive(Debug)]
pub enum Member {
    /// `type Field: Bound;` — a field as an associated type.
    TypeField { name: Ident, bound: TraitBound, span: Span },
    /// `const CONST: Type;` — may be `Self::Field`.
    ConstField { name: Ident, ty: Expr, span: Span },
    /// `fn function(..) -> ..;`
    FnMember { name: Ident, params: Vec<FnParam>, ret: Expr, span: Span },
    /// `type GatAsFn<Args>: Bound<..>;` — a method-as-GAT. The GAT args are
    /// trait bounds (`X: XBound` — dtt_design's SomeGAT), not the five bound
    /// forms, so they get their own arg type rather than a sixth BoundRhs.
    GatMember { name: Ident, args: Vec<GatArg>, bound: TraitBound, span: Span },
}

/// `gat_arg ::= ident ":" trait_bound` — a GAT parameter.
#[derive(Debug)]
pub struct GatArg {
    pub ident: Ident,
    pub bound: TraitBound,
    pub span: Span,
}

/// `fn_param ::= ident ":" expr`
#[derive(Debug)]
pub struct FnParam {
    pub ident: Ident,
    pub ty: Expr,
    pub span: Span,
}

/// `trait_bound ::= ident ("+" ident)* ("<" assoc_args ">")? ("+ ?Sized")?`
///
/// `traits` is the `ident ("+" ident)*` chain (the principal trait first; the
/// args — when present — attach to the last ident, per the BNF);
/// `possibly_unsized` records a trailing `+ ?Sized` (`unsized` is a reserved
/// keyword in edition 2024).
#[derive(Debug)]
pub struct TraitBound {
    pub traits: Vec<Ident>,
    pub args: Vec<AsArg>,
    pub possibly_unsized: bool,
    pub span: Span,
}
