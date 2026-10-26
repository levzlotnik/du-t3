//! The theorem/proof productions. The reasoning layer's surface is PINNED
//! here; the final body-form ruling is T9's — emission is permanently
//! deferred. T7 extends the pinned grammar with the `by {Theorem}<{args}>`
//! appeal form (minted at parse into the call-surface expr) and the
//! optional trailing `;` of the proof head, and lands the statement
//! desugar in `analyze/statement.rs`.

use proc_macro2::Delimiter;

use crate::convention;
use crate::diagnostics::Error;
use crate::syntax::expr::{Expr, Path};
use crate::syntax::proof::{ProofBody, ProofDef, TheoremDef};

use super::bound::parse_telescope_opt;
use super::cursor::{join, Cursor};
use super::decl_zfn::parse_codomain;
use super::expr::parse_expr;
use super::zfn::{parse_congr, parse_match};
use super::{comma_list_until_punct, expect_end, is_congr_ahead};

/// `theorem_def ::= "theorem" ident telescope? ":" codomain ";"`
///
/// A statement — a telescope ending in a Prop (the `A = B` sugar is the
/// codomain's EqSugar form; the desugar to the kernel Eq's four
/// coordinates is `analyze/statement.rs`'s, T7).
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

/// `proof_def ::= "proof" ident "{" proof_body "}" ";"?`
///
/// The trailing `;` is optional — the T2 no-semicolon spelling stays
/// legal, and the spec's `proof {Name} { .. };` spelling is accepted too.
pub fn parse_proof(cur: &mut Cursor) -> Result<ProofDef, Error> {
    let start = cur.expect_keyword("proof")?;
    let target = cur.expect_ident()?;
    let group = cur.expect_group(Delimiter::Brace)?;
    let mut inner = Cursor::new(group.stream());
    let body = parse_proof_body(&mut inner)?;
    expect_end(&mut inner)?;
    cur.eat_punct(';'); // optional
    Ok(ProofDef {
        target,
        body,
        span: join(start, cur.last_span()),
    })
}

/// `proof_body ::= match | congr | by_appeal | expr` — witness, induction,
/// congruence, or appeal. The witness/appeal split is syntactic: the
/// `{Theorem}::Apply<{args}>` call-surface form (T2) and the
/// `by {Theorem}<{args}>` form (T7) are appeals — ONE appeal
/// representation (the by-form mints the call-surface expr at parse, per
/// full_project §Roadmap's own gloss: "by-appeals (`Apply` of another
/// theorem)"); every other expr is a direct witness.
pub fn parse_proof_body(cur: &mut Cursor) -> Result<ProofBody, Error> {
    if is_congr_ahead(cur) {
        Ok(ProofBody::Congruence(parse_congr(cur)?))
    } else if cur.peek_keyword("by") {
        Ok(ProofBody::Appeal(parse_by_appeal(cur)?))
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

/// `by_appeal ::= "by" ident ("<" expr ("," expr)* ","? ">")?`
///
/// The appeal's by-form — minted at parse as the call-surface
/// `{Theorem}::Apply<{args}>` expr (the `Apply` segment is the
/// convention's fixed name; the minted path carries the by-form's span).
fn parse_by_appeal(cur: &mut Cursor) -> Result<Expr, Error> {
    let start = cur.expect_keyword("by")?;
    let theorem = cur.expect_ident()?;
    let args = if cur.peek_punct('<') {
        cur.expect_punct('<')?;
        let args = comma_list_until_punct(cur, '>', parse_expr)?;
        cur.expect_punct('>')?;
        args
    } else {
        Vec::new()
    };
    let span = join(start, cur.last_span());
    let path = Path {
        segments: vec![
            theorem,
            convention::ident(convention::minted::APPLY, span),
        ],
        span,
    };
    Ok(Expr::Apply { path, args, span })
}
