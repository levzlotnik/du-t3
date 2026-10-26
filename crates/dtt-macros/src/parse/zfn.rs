//! The zfn productions: `zfn_def`, `body`, `match`, `arm`, `ctor_pattern`,
//! `congr` (dtt_design §zfn BNF).

use proc_macro2::Delimiter;

use crate::diagnostics::Error;
use crate::syntax::zfn::{Arm, CongrTactic, CtorPattern, Match, ZfnDef};

use super::bound::parse_telescope_opt;
use super::cursor::{join, Cursor};
use super::expr::{parse_as_trait_ref, parse_expr};
use super::zenum::parse_ctor_arg;
use super::{comma_list_until_end, comma_list_until_punct, expect_end, parse_body_item};

/// `zfn_def ::= "zfn" ident ":" decl_path telescope? "{" body "}"`
///
/// The telescope is restated in full (the local-macro ruling); the decl is
/// referenced by name → path only (the emitted module sits at the user
/// crate's root — the convention's cross-item linking layer).
pub fn parse(cur: &mut Cursor) -> Result<ZfnDef, Error> {
    let start = cur.expect_keyword("zfn")?;
    let name = cur.expect_ident()?;
    cur.expect_punct(':')?;
    let decl = cur.expect_ident()?;
    let restated_telescope = parse_telescope_opt(cur)?;
    let group = cur.expect_group(Delimiter::Brace)?;
    let mut inner = Cursor::new(group.stream());
    let body = parse_body_item(&mut inner)?;
    expect_end(&mut inner)?;
    Ok(ZfnDef {
        name,
        decl,
        restated_telescope,
        body,
        span: join(start, cur.last_span()),
    })
}

/// `match ::= "match" ident "as" as_trait_ref "{" arm ("," arm)* ","? "}"`
pub fn parse_match(cur: &mut Cursor) -> Result<Match, Error> {
    let start = cur.expect_keyword("match")?;
    let scrutinee = cur.expect_ident()?;
    cur.expect_keyword("as")?;
    let scrutinee_ty = parse_as_trait_ref(cur)?;
    let group = cur.expect_group(Delimiter::Brace)?;
    let mut inner = Cursor::new(group.stream());
    let arms = comma_list_until_end(&mut inner, parse_arm)?;
    expect_end(&mut inner)?;
    Ok(Match {
        scrutinee,
        scrutinee_ty,
        arms,
        span: join(start, cur.last_span()),
    })
}

/// `arm ::= ctor_pattern "=>" arm_rhs ","?`
pub fn parse_arm(cur: &mut Cursor) -> Result<Arm, Error> {
    let start = cur.next_span();
    let pattern = parse_ctor_pattern(cur)?;
    cur.expect_punct('=')?;
    cur.expect_punct('>')?;
    let rhs = parse_body_item(cur)?;
    Ok(Arm {
        pattern,
        rhs,
        span: join(start, cur.last_span()),
    })
}

/// `ctor_pattern ::= ident ("::" ident)? ("<" ctor_arg ("," ctor_arg)* ","? ">")?`
///
/// The domain prefix is optional at the surface (dtt_design writes
/// `List::Nil<U, T>`; some_thoughts writes `Nil<U, T>`).
pub fn parse_ctor_pattern(cur: &mut Cursor) -> Result<CtorPattern, Error> {
    let start = cur.next_span();
    let first = cur.expect_ident()?;
    let (domain, name) = if cur.peek_punct(':') && cur.peek_punct_at(1, ':') {
        cur.expect_punct(':')?;
        cur.expect_punct(':')?;
        let second = cur.expect_ident()?;
        (Some(first), second)
    } else {
        (None, first)
    };
    let args = if cur.peek_punct('<') {
        cur.expect_punct('<')?;
        let args = comma_list_until_punct(cur, '>', parse_ctor_arg)?;
        cur.expect_punct('>')?;
        args
    } else {
        Vec::new()
    };
    Ok(CtorPattern {
        domain,
        name,
        args,
        span: join(start, cur.last_span()),
    })
}

/// `congr ::= "Eq" "::" "congr" "!" "(" expr ":" expr "=" expr ","
///            ident "=>" expr (":" expr)? ")"`
pub fn parse_congr(cur: &mut Cursor) -> Result<CongrTactic, Error> {
    let start = cur.expect_keyword("Eq")?;
    cur.expect_punct(':')?;
    cur.expect_punct(':')?;
    cur.expect_keyword("congr")?;
    cur.expect_punct('!')?;
    let group = cur.expect_group(Delimiter::Parenthesis)?;
    let mut inner = Cursor::new(group.stream());
    let hyp = parse_expr(&mut inner)?;
    inner.expect_punct(':')?;
    let lhs = parse_expr(&mut inner)?;
    inner.expect_punct('=')?;
    let rhs = parse_expr(&mut inner)?;
    inner.expect_punct(',')?;
    let binder = inner.expect_ident()?;
    inner.expect_punct('=')?;
    inner.expect_punct('>')?;
    let body = parse_expr(&mut inner)?;
    let ret = if inner.eat_punct(':').is_some() {
        Some(parse_expr(&mut inner)?)
    } else {
        None
    };
    expect_end(&mut inner)?;
    Ok(CongrTactic {
        hyp,
        lhs,
        rhs,
        binder,
        body,
        ret,
        span: join(start, cur.last_span()),
    })
}
