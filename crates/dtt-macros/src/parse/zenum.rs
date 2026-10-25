//! The zenum productions: `zenum_def`, `ctor`, `ctor_arg` (dtt_design §zenum
//! BNF).

use proc_macro2::Delimiter;

use crate::diagnostics::Error;
use crate::syntax::zenum::{Ctor, CtorArg, ZenumDef};

use super::bound::{parse_pat_binding, parse_telescope_opt};
use super::cursor::{join, Cursor};
use super::expr::{parse_as_trait_ref, parse_expr, parse_level_expr};
use super::{comma_list_until_end, comma_list_until_punct, expect_end};

/// `zenum_def ::= "zenum" ident telescope? ":" "Type" "<" level_expr ">"
///                "{" ctor ("," ctor)* ","? "}"`
pub fn parse(cur: &mut Cursor) -> Result<ZenumDef, Error> {
    let start = cur.expect_keyword("zenum")?;
    let name = cur.expect_ident()?;
    let telescope = parse_telescope_opt(cur)?;
    cur.expect_punct(':')?;
    cur.expect_keyword("Type")?;
    cur.expect_punct('<')?;
    let level = parse_level_expr(cur)?;
    cur.expect_punct('>')?;
    let group = cur.expect_group(Delimiter::Brace)?;
    let mut inner = Cursor::new(group.stream());
    let ctors = comma_list_until_end(&mut inner, parse_ctor)?;
    expect_end(&mut inner)?;
    Ok(ZenumDef {
        name,
        telescope,
        level,
        ctors,
        span: join(start, cur.last_span()),
    })
}

/// `ctor ::= ident ("<" ctor_arg ("," ctor_arg)* ","? ">")? (":" as_trait_ref)?`
///
/// No `:` target ⇒ the default `Domain::AsTrait<{FormArgs}>` (the defaulting
/// is analysis'; stored as `None`).
pub fn parse_ctor(cur: &mut Cursor) -> Result<Ctor, Error> {
    let start = cur.next_span();
    let name = cur.expect_ident()?;
    let args = if cur.peek_punct('<') {
        cur.expect_punct('<')?;
        let args = comma_list_until_punct(cur, '>', parse_ctor_arg)?;
        cur.expect_punct('>')?;
        args
    } else {
        Vec::new()
    };
    let target = if cur.eat_punct(':').is_some() {
        Some(parse_as_trait_ref(cur)?)
    } else {
        None
    };
    Ok(Ctor {
        name,
        args,
        target,
        span: join(start, cur.last_span()),
    })
}

/// `ctor_arg ::= expr | pat_binding` — an existing param re-instantiated, or
/// a fresh pattern binding. Dispatch: a single `:` after the ident opens a
/// binding; `::` opens a qualified expr.
pub fn parse_ctor_arg(cur: &mut Cursor) -> Result<CtorArg, Error> {
    if cur.peek_ident(0).is_some()
        && cur.peek_punct_at(1, ':')
        && !cur.peek_punct_at(2, ':')
    {
        Ok(CtorArg::Binding(parse_pat_binding(cur)?))
    } else {
        Ok(CtorArg::Expr(parse_expr(cur)?))
    }
}
