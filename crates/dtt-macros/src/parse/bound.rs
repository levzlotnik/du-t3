//! The shared bound/telescope productions: `telescope`, `bound`,
//! `bound_rhs`, `pat_binding` (dtt_design §Grammar).

use crate::diagnostics::{Error, ParseErrorKind};
use crate::syntax::expr::Expr;
use crate::syntax::telescope::{Bound, BoundRhs, PatBinding, Telescope};

use super::cursor::{join, Cursor};
use super::expr::{parse_as_trait_ref, parse_expr, parse_level_expr};
use super::comma_list_until_punct;

/// `telescope ::= ("<" bound ("," bound)* ","? ">")?` — absent ⇒ the empty
/// telescope.
pub fn parse_telescope_opt(cur: &mut Cursor) -> Result<Telescope, Error> {
    let start = cur.next_span();
    if !cur.peek_punct('<') {
        return Ok(Telescope {
            bounds: Vec::new(),
            span: start,
        });
    }
    cur.expect_punct('<')?;
    let bounds = comma_list_until_punct(cur, '>', parse_bound)?;
    cur.expect_punct('>')?;
    Ok(Telescope {
        bounds,
        span: join(start, cur.last_span()),
    })
}

/// `bound ::= ident ":" bound_rhs`
pub fn parse_bound(cur: &mut Cursor) -> Result<Bound, Error> {
    let start = cur.next_span();
    let ident = cur.expect_ident()?;
    cur.expect_punct(':')?;
    let rhs = parse_bound_rhs(cur)?;
    Ok(Bound {
        ident,
        rhs,
        span: join(start, cur.last_span()),
    })
}

/// `bound_rhs ::= "Universe" | "Type" "<" level_expr ">" | "TypeCheck" "<" expr ">"
///              | ident "::" "AsTrait" ("<" as_args ">")? | expr "=" expr
///              | trait_bound`
///
/// The kernel spelling `Univ` is also accepted for `Universe` — the surface
/// examples use both spellings (dtt_design.md: `U: Universe`;
/// some_thoughts.md: `U: Univ`). The `trait_bound` fall-through is the
/// zstruct telescope's coordinate form (`E: Entity + ?Sized`): the leading
/// ident parses as an expr first; `= expr` after it is the Eq sugar (the
/// trait list is then exactly that one ident), anything parseable as a
/// trait-bound tail is a plain user-trait bound.
pub fn parse_bound_rhs(cur: &mut Cursor) -> Result<BoundRhs, Error> {
    if let Some(span) = cur
        .eat_keyword("Universe")
        .or_else(|| cur.eat_keyword("Univ"))
    {
        return Ok(BoundRhs::Universe { span });
    }
    if cur.peek_keyword("TypeCheck") {
        cur.expect_keyword("TypeCheck")?;
        cur.expect_punct('<')?;
        let ty = parse_expr(cur)?;
        cur.expect_punct('>')?;
        return Ok(BoundRhs::TypeCheck(ty));
    }
    if cur.peek_keyword("Type") {
        cur.expect_keyword("Type")?;
        cur.expect_punct('<')?;
        let level = parse_level_expr(cur)?;
        cur.expect_punct('>')?;
        return Ok(BoundRhs::Type(level));
    }
    // `Domain::AsTrait<..>` — membership in our own type.
    if cur.peek_ident(0).is_some()
        && cur.peek_punct_at(1, ':')
        && cur.peek_punct_at(2, ':')
        && cur.peek_keyword_at(3, "AsTrait")
    {
        return Ok(BoundRhs::AsTrait(parse_as_trait_ref(cur)?));
    }
    if cur.peek_ident(0).is_none() {
        return Err(cur.error(ParseErrorKind::ExpectedBound));
    }
    // Fall-through: `expr = expr` (the Eq sugar) or a plain user-trait
    // bound (the zstruct telescope's coordinates, dtt_design §zstruct BNF).
    let start = cur.next_span();
    let first = parse_expr(cur)?;
    if cur.peek_punct('=') {
        cur.expect_punct('=')?;
        let rhs = parse_expr(cur)?;
        return Ok(BoundRhs::EqSugar(first, rhs));
    }
    match first {
        Expr::Ident(trait0) => {
            Ok(BoundRhs::Trait(super::zstruct::finish_trait_bound(cur, start, trait0)?))
        }
        _ => Err(cur.error(ParseErrorKind::ExpectedBound)),
    }
}

/// `pat_binding ::= ident ":" bound_rhs` — a fresh pattern binding in
/// ctor/arm argument position.
pub fn parse_pat_binding(cur: &mut Cursor) -> Result<PatBinding, Error> {
    let start = cur.next_span();
    let ident = cur.expect_ident()?;
    cur.expect_punct(':')?;
    let rhs = parse_bound_rhs(cur)?;
    Ok(PatBinding {
        ident,
        rhs,
        span: join(start, cur.last_span()),
    })
}
