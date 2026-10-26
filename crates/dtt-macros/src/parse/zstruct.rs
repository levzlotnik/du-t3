//! The zstruct productions: `zstruct_def`, `member`, `trait_bound`,
//! `fn_param` (dtt_design §zstruct BNF).

use proc_macro2::{Delimiter, Ident, Span};

use crate::diagnostics::{Error, ParseErrorKind};
use crate::syntax::zstruct::{FnParam, GatArg, Member, TraitBound, ZstructDef};

use super::bound::parse_telescope_opt;
use super::cursor::{join, Cursor};
use super::expr::{parse_as_arg, parse_expr, parse_level_expr};
use super::{comma_list_until_end, comma_list_until_punct, expect_end};

/// `zstruct_def ::= "zstruct" ident telescope? ":" "Type" "<" level_expr ">"
///                 "{" member* "}"`
pub fn parse(cur: &mut Cursor) -> Result<ZstructDef, Error> {
    let start = cur.expect_keyword("zstruct")?;
    let name = cur.expect_ident()?;
    let telescope = parse_telescope_opt(cur)?;
    cur.expect_punct(':')?;
    cur.expect_keyword("Type")?;
    cur.expect_punct('<')?;
    let level = parse_level_expr(cur)?;
    cur.expect_punct('>')?;
    let group = cur.expect_group(Delimiter::Brace)?;
    let mut inner = Cursor::new(group.stream());
    // Members are `;`-terminated, not comma-separated.
    let mut members = Vec::new();
    while !inner.is_empty() {
        members.push(parse_member(&mut inner)?);
    }
    Ok(ZstructDef {
        name,
        telescope,
        level,
        members,
        span: join(start, cur.last_span()),
    })
}

/// `member ::= "type" ident (telescope ":")? trait_bound ";"
///           | "const" ident ":" expr ";"
///           | "fn" ident "(" fn_params ")" "->" expr ";"`
pub fn parse_member(cur: &mut Cursor) -> Result<Member, Error> {
    let start = cur.next_span();
    if cur.eat_keyword("type").is_some() {
        let name = cur.expect_ident()?;
        // `<gat_arg_list>` present ⇒ a method-as-GAT, absent ⇒ a plain field.
        // The GAT args are trait bounds (`X: XBound`), not the five bound
        // forms (dtt_design's SomeGAT is the ruling example).
        let args = if cur.peek_punct('<') {
            cur.expect_punct('<')?;
            let args = comma_list_until_punct(cur, '>', parse_gat_arg)?;
            cur.expect_punct('>')?;
            args
        } else {
            Vec::new()
        };
        cur.expect_punct(':')?;
        let bound = parse_trait_bound(cur)?;
        cur.expect_punct(';')?;
        let span = join(start, cur.last_span());
        if args.is_empty() {
            Ok(Member::TypeField { name, bound, span })
        } else {
            Ok(Member::GatMember { name, args, bound, span })
        }
    } else if cur.eat_keyword("const").is_some() {
        let name = cur.expect_ident()?;
        cur.expect_punct(':')?;
        let ty = parse_expr(cur)?;
        cur.expect_punct(';')?;
        Ok(Member::ConstField {
            name,
            ty,
            span: join(start, cur.last_span()),
        })
    } else if cur.eat_keyword("fn").is_some() {
        let name = cur.expect_ident()?;
        let group = cur.expect_group(Delimiter::Parenthesis)?;
        let mut inner = Cursor::new(group.stream());
        let params = comma_list_until_end(&mut inner, parse_fn_param)?;
        expect_end(&mut inner)?;
        cur.expect_punct('-')?;
        cur.expect_punct('>')?;
        let ret = parse_expr(cur)?;
        cur.expect_punct(';')?;
        Ok(Member::FnMember {
            name,
            params,
            ret,
            span: join(start, cur.last_span()),
        })
    } else {
        Err(cur.error(ParseErrorKind::ExpectedKeyword { kw: "type | const | fn" }))
    }
}

/// `gat_arg ::= ident ":" trait_bound`
pub fn parse_gat_arg(cur: &mut Cursor) -> Result<GatArg, Error> {
    let start = cur.next_span();
    let ident = cur.expect_ident()?;
    cur.expect_punct(':')?;
    let bound = parse_trait_bound(cur)?;
    Ok(GatArg {
        ident,
        bound,
        span: join(start, cur.last_span()),
    })
}

/// `trait_bound ::= ident ("+" ident)* ("<" as_args ">")? ("+ ?Sized")?`
pub fn parse_trait_bound(cur: &mut Cursor) -> Result<TraitBound, Error> {
    let start = cur.next_span();
    let first = cur.expect_ident()?;
    finish_trait_bound(cur, start, first)
}

/// The tail of a `trait_bound` once its principal ident is consumed —
/// shared with the telescope's plain-trait-bound fall-through
/// (`E: Entity + ?Sized`, `C: Container<V>` — the zstruct coordinates).
pub fn finish_trait_bound(
    cur: &mut Cursor,
    start: Span,
    first: Ident,
) -> Result<TraitBound, Error> {
    let mut traits = vec![first];
    while cur.peek_punct('+') && cur.peek_ident(1).is_some() {
        cur.expect_punct('+')?;
        traits.push(cur.expect_ident()?);
    }
    let args = if cur.peek_punct('<') {
        cur.expect_punct('<')?;
        let args = comma_list_until_punct(cur, '>', parse_as_arg)?;
        cur.expect_punct('>')?;
        args
    } else {
        Vec::new()
    };
    let possibly_unsized = if cur.peek_punct('+') {
        cur.expect_punct('+')?;
        cur.expect_punct('?')?;
        cur.expect_keyword("Sized")?;
        true
    } else {
        false
    };
    Ok(TraitBound {
        traits,
        args,
        possibly_unsized,
        span: join(start, cur.last_span()),
    })
}

/// `fn_param ::= ident ":" expr`
pub fn parse_fn_param(cur: &mut Cursor) -> Result<FnParam, Error> {
    let start = cur.next_span();
    let ident = cur.expect_ident()?;
    cur.expect_punct(':')?;
    let ty = parse_expr(cur)?;
    Ok(FnParam {
        ident,
        ty,
        span: join(start, cur.last_span()),
    })
}
