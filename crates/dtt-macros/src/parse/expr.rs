//! The shared expression productions: `expr`, `level`, `level_expr`,
//! `coord`, `as_arg`, `as_trait_ref` (dtt_design §Grammar).

use crate::diagnostics::Error;
use crate::syntax::expr::{AsArg, AsTraitRef, Coord, Expr, Level, LevelExpr, LevelKind, Path};

use super::cursor::{ident_is, join, Cursor};
use super::comma_list_until_punct;

/// `expr ::= ident | "Self" "::" ident
///         | ident "::" ident ("<" expr_list ">")?`
///
/// A qualified path whose final segment is the convention's `Apply` parses as
/// `Expr::Apply` (the call surface); every other qualified path parses as
/// `Expr::Qualified`. A bare `Self` parses as `Expr::Ident` (it names the
/// interface itself; `RetType<Self>`).
pub fn parse_expr(cur: &mut Cursor) -> Result<Expr, Error> {
    let start = cur.next_span();
    let first = cur.expect_ident()?;
    if cur.peek_punct(':') && cur.peek_punct_at(1, ':') {
        cur.expect_punct(':')?;
        cur.expect_punct(':')?;
        let second = cur.expect_ident()?;
        if ident_is(&first, "Self") {
            return Ok(Expr::SelfPath {
                member: second,
                span: join(start, cur.last_span()),
            });
        }
        let is_apply = ident_is(&second, "Apply");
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
            segments: vec![first, second],
            span,
        };
        if is_apply {
            Ok(Expr::Apply { path, args, span })
        } else {
            Ok(Expr::Qualified { path, args, span })
        }
    } else {
        Ok(Expr::Ident(first))
    }
}

/// `level_expr ::= level | ident` — a level constant or a level parameter.
pub fn parse_level_expr(cur: &mut Cursor) -> Result<LevelExpr, Error> {
    let id = cur.expect_ident()?;
    let kind = match id.to_string().as_str() {
        "L0" => Some(LevelKind::L0),
        "L1" => Some(LevelKind::L1),
        "L2" => Some(LevelKind::L2),
        "LProp" => Some(LevelKind::LProp),
        _ => None,
    };
    match kind {
        Some(kind) => {
            let span = id.span();
            Ok(LevelExpr::Const {
                level: Level { kind, span },
                span,
            })
        }
        None => Ok(LevelExpr::Param(id)),
    }
}

/// `as_trait_ref ::= ident "::" "AsTrait" ("<" as_args ">")?`
pub fn parse_as_trait_ref(cur: &mut Cursor) -> Result<AsTraitRef, Error> {
    let start = cur.next_span();
    let domain = cur.expect_ident()?;
    cur.expect_punct(':')?;
    cur.expect_punct(':')?;
    cur.expect_keyword("AsTrait")?;
    let args = if cur.peek_punct('<') {
        cur.expect_punct('<')?;
        let args = comma_list_until_punct(cur, '>', parse_as_arg)?;
        cur.expect_punct('>')?;
        args
    } else {
        Vec::new()
    };
    Ok(AsTraitRef {
        domain,
        args,
        span: join(start, cur.last_span()),
    })
}

/// `as_arg ::= coord | expr` — dispatch: `ident =` opens a coord.
pub fn parse_as_arg(cur: &mut Cursor) -> Result<AsArg, Error> {
    if cur.peek_ident(0).is_some() && cur.peek_punct_at(1, '=') {
        return Ok(AsArg::Coord(parse_coord(cur)?));
    }
    Ok(AsArg::Expr(parse_expr(cur)?))
}

/// `coord ::= ident "=" expr`
pub fn parse_coord(cur: &mut Cursor) -> Result<Coord, Error> {
    let start = cur.next_span();
    let ident = cur.expect_ident()?;
    cur.expect_punct('=')?;
    let expr = parse_expr(cur)?;
    Ok(Coord {
        ident,
        expr,
        span: join(start, cur.last_span()),
    })
}
