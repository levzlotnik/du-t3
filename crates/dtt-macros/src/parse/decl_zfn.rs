//! The decl zfn productions: `decl_zfn_def`, `codomain` (some_thoughts.md's
//! `decl zfn ListBinOp<..>: ..;`).

use crate::diagnostics::Error;
use crate::syntax::decl_zfn::{Codomain, DeclZfnDef};

use super::bound::parse_telescope_opt;
use super::cursor::{join, Cursor};
use super::expr::{parse_as_trait_ref, parse_expr};

/// `decl_zfn_def ::= "decl" "zfn" ident telescope? ":" codomain ";"`
pub fn parse(cur: &mut Cursor) -> Result<DeclZfnDef, Error> {
    let start = cur.expect_keyword("decl")?;
    cur.expect_keyword("zfn")?;
    let name = cur.expect_ident()?;
    let telescope = parse_telescope_opt(cur)?;
    cur.expect_punct(':')?;
    let codomain = parse_codomain(cur)?;
    cur.expect_punct(';')?;
    Ok(DeclZfnDef {
        name,
        telescope,
        codomain,
        span: join(start, cur.last_span()),
    })
}

/// `codomain ::= as_trait_ref | expr "=" expr`
///
/// Dispatch: `Domain::AsTrait<..>` opens the general form; anything else is
/// the `A = B` Eq sugar.
pub fn parse_codomain(cur: &mut Cursor) -> Result<Codomain, Error> {
    if cur.peek_ident(0).is_some()
        && cur.peek_punct_at(1, ':')
        && cur.peek_punct_at(2, ':')
        && cur.peek_keyword_at(3, "AsTrait")
    {
        return Ok(Codomain::AsTrait(parse_as_trait_ref(cur)?));
    }
    let lhs = parse_expr(cur)?;
    cur.expect_punct('=')?;
    let rhs = parse_expr(cur)?;
    Ok(Codomain::EqSugar(lhs, rhs))
}
