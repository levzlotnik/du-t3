//! The theorem/proof productions. The reasoning layer's surface is PINNED
//! here (parse-only); the final body-form ruling is T9's — emission is
//! permanently deferred.

use proc_macro2::Delimiter;

use crate::diagnostics::Error;
use crate::syntax::expr::Expr;
use crate::syntax::proof::{ProofBody, ProofDef, TheoremDef};

use super::bound::parse_telescope_opt;
use super::cursor::{join, Cursor};
use super::decl_zfn::parse_codomain;
use super::expr::parse_expr;
use super::zfn::{parse_congr, parse_match};
use super::{expect_end, is_congr_ahead};

/// `theorem_def ::= "theorem" ident telescope? ":" codomain ";"`
///
/// A statement — a telescope ending in a Prop (the `A = B` sugar is the
/// codomain's EqSugar form).
pub fn parse_theorem(cur: &mut Cursor) -> Result<TheoremDef, Error> {
    let start = cur.expect_keyword("theorem")?;
    let name = cur.expect_ident()?;
    let telescope = parse_telescope_opt(cur)?;
    cur.expect_punct(':')?;
    let statement = parse_codomain(cur)?;
    cur.expect_punct(';')?;
    Ok(TheoremDef {
        name,
        telescope,
        statement,
        span: join(start, cur.last_span()),
    })
}

/// `proof_def ::= "proof" ident "{" proof_body "}"`
pub fn parse_proof(cur: &mut Cursor) -> Result<ProofDef, Error> {
    let start = cur.expect_keyword("proof")?;
    let target = cur.expect_ident()?;
    let group = cur.expect_group(Delimiter::Brace)?;
    let mut inner = Cursor::new(group.stream());
    let body = parse_proof_body(&mut inner)?;
    expect_end(&mut inner)?;
    Ok(ProofDef {
        target,
        body,
        span: join(start, cur.last_span()),
    })
}

/// `proof_body ::= match | congr | expr` — witness, induction, congruence,
/// or appeal. The witness/appeal split is syntactic: the `{Theorem}::Apply`
/// call-surface form is an appeal, every other expr a direct witness.
pub fn parse_proof_body(cur: &mut Cursor) -> Result<ProofBody, Error> {
    if is_congr_ahead(cur) {
        Ok(ProofBody::Congruence(parse_congr(cur)?))
    } else if cur.peek_keyword("match") {
        Ok(ProofBody::Induction(parse_match(cur)?))
    } else {
        let expr = parse_expr(cur)?;
        if matches!(expr, Expr::Apply { .. }) {
            Ok(ProofBody::Appeal(expr))
        } else {
            Ok(ProofBody::Witness(expr))
        }
    }
}
