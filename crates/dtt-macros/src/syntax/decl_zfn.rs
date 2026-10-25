//! `DeclZfnDef`, `Codomain` — the decl zfn productions (the declared Pi; the
//! surface form is some_thoughts.md's `decl zfn ListBinOp<..>: ..;`).

use proc_macro2::{Ident, Span};

use super::expr::{AsTraitRef, Expr};
use super::telescope::Telescope;

/// `decl_zfn_def ::= "decl" "zfn" ident telescope? ":" codomain ";"`
///
/// A declaration and a name for a Pi type — no body. The argument parse rules
/// (Univ/Type coords vs folded GAT args — some_thoughts.md) are analysis';
/// T2 pins the surface.
#[derive(Debug)]
pub struct DeclZfnDef {
    pub name: Ident,
    pub telescope: Telescope,
    pub codomain: Codomain,
    pub span: Span,
}

/// `codomain ::= as_trait_ref | expr "=" expr`
#[derive(Debug)]
pub enum Codomain {
    /// `: List::AsTrait<U = U, T = T>` — general: any domain.
    AsTrait(AsTraitRef),
    /// `: A = B` — the Eq sugar (desugars to `Eq::AsTrait<X = lhs, Y = rhs>`
    /// at analysis — T5's).
    EqSugar(Expr, Expr),
}
