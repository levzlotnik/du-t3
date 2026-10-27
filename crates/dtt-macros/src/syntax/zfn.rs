//! `ZfnDef`, `ZfnBody`, `Match`, `Arm`, `CtorPattern`, `CongrTactic` — the
//! zfn productions (dtt_design §zfn BNF).

use proc_macro2::{Ident, Span};

use super::expr::{AsTraitRef, Expr};
use super::telescope::Telescope;
use super::zenum::CtorArg;

/// `zfn_def ::= "zfn" ident ":" decl_path telescope? "{" body "}"`
///
/// The zfn restates its full telescope inline (the local-macro ruling): the
/// subscribed decl is referenced only by name → path (`{DeclPath}` — the
/// convention places the emitted decl module at the user crate's root), and
/// the convention derives every other shape the subscription needs. The
/// decl's codomain is NOT restated (the decl family's `Out` ATB carries it).
#[derive(Debug)]
pub struct ZfnDef {
    pub name: Ident,
    /// `{DeclPath}` — the subscribed decl, a name → path.
    pub decl: Ident,
    /// The FULL restated telescope.
    pub restated_telescope: Telescope,
    pub body: ZfnBody,
    pub span: Span,
}

/// `body ::= match | tactic` (top level); `arm_rhs ::= expr | match | tactic`.
/// One enum serves both positions — the same production, one type.
#[derive(Debug)]
pub enum ZfnBody {
    Expr(Expr),
    Match(Match),
    Tactic(CongrTactic),
}

/// `match ::= "match" ident "as" as_trait_ref "{" arm* ","? "}"`
#[derive(Debug)]
pub struct Match {
    /// The matched variable (`L1` — bound by the match, never enters a capture).
    pub scrutinee: Ident,
    /// The scrutinee's domain spelling.
    pub scrutinee_ty: AsTraitRef,
    pub arms: Vec<Arm>,
    pub span: Span,
}

/// `arm ::= ctor_pattern "=>" arm_rhs ","?`
#[derive(Debug)]
pub struct Arm {
    pub pattern: CtorPattern,
    pub rhs: ZfnBody,
    pub span: Span,
}

/// `ctor_pattern ::= ident ("::" ident)? ("<" ctor_arg ("," ctor_arg)* ","? ">")?`
///
/// The domain prefix is optional at the surface (dtt_design writes
/// `List::Nil<U, T>`; some_thoughts writes `Nil<U, T>`).
#[derive(Debug)]
pub struct CtorPattern {
    pub domain: Option<Ident>,
    pub name: Ident,
    pub args: Vec<CtorArg>,
    pub span: Span,
}

/// `congr ::= "Eq::congr!" "(" expr ":" expr "=" expr "," ident "=>" expr
///            (":" expr)? ")"`
///
/// The congruence delegation (the Eq-point elimination regime): `Hyp: Lhs =
/// Rhs, Z => F<.., Z> (: Ret)`. Spiritually a match at the Eq point, emitted
/// in the already-lowered delegation form (dtt_design §`Eq::congr!()`).
#[derive(Debug)]
pub struct CongrTactic {
    pub hyp: Expr,
    pub lhs: Expr,
    pub rhs: Expr,
    pub binder: Ident,
    pub body: Expr,
    pub ret: Option<Expr>,
    pub span: Span,
}
