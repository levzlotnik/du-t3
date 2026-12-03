//! Parsers for clause-functions (`zfn` and `zfn as Sig`), match expressions
//! (with arbitrary scrutinee expressions), `let` compute blocks, and struct
//! literals.

use proc_macro2::{Ident, TokenStream};

use crate::convention::names;
use crate::diagnostics::Error;
use crate::parse::cursor::{parse_path, split_commas, Cur};
use crate::parse::domain::{parse_arg, parse_params_with, parse_where};
use crate::syntax::{Arm, Body, Let, LitItem, Match, StructLit, Zfn};

/// Parse one `zfn` or `zfn as Sig` item, with an optional trailing `where`
/// clause between the result type and the body. `attrs` carries the leading
/// attributes (doc comments included) already collected by the caller.
pub fn parse_zfn(c: &mut Cur, attrs: TokenStream) -> Result<Zfn, Error> {
    let sig = if c.eat_ident("as") {
        Some(parse_path(c, "expected signature path after `as`")?)
    } else {
        None
    };
    let name = c.expect_next_ident("expected zfn name")?;
    if !c.peek_punct('<') {
        return Err(Error::new(c.span(), "zfn requires an argument telescope"));
    }
    let args = parse_params_with(c, true)?;
    c.expect_punct(':', "before zfn result type")?;
    let ret = c.take_until_brace_or_ident("where");
    let where_preds = parse_where(c, |c| c.take_until_brace());
    if ret.is_empty() {
        return Err(Error::new(c.span(), "expected result type before the body"));
    }
    let body_ts = c.expect_brace("expected zfn body")?;
    let mut b = Cur::new(body_ts);
    let mut uses = Vec::new();
    while b.peek_ident("use") {
        b.pos += 1;
        let inner = b.take_until_punct(';');
        b.expect_punct(';', "after `use` item")?;
        uses.push(inner);
    }
    let body = parse_body_form(&mut b, false)?;
    if !b.eof() {
        return Err(Error::new(b.span(), "trailing tokens after zfn body"));
    }
    Ok(Zfn {
        attrs,
        name,
        sig,
        args,
        ret,
        where_preds,
        uses,
        body,
    })
}

/// Parse a body form: `match`, braced `let` block, struct literal, or direct
/// expression.
fn parse_body_form(b: &mut Cur, at_arm: bool) -> Result<Body, Error> {
    if b.peek_ident("match") {
        return Ok(Body::Match(parse_match(b)?));
    }
    if b.peek_brace() {
        let inner = b.next_brace().expect("checked brace");
        return parse_braced_body(inner);
    }
    if let Some(sl) = try_struct_lit(b)? {
        return Ok(Body::StructLit(sl));
    }
    if at_arm {
        let expr = b.take_until_punct(',');
        if expr.is_empty() {
            return Err(Error::new(b.span(), "expected match arm body"));
        }
        Ok(Body::Expr(expr))
    } else {
        let expr = b.take_rest();
        if expr.is_empty() {
            return Err(Error::new(b.span(), "expected zfn body expression"));
        }
        Ok(Body::Expr(expr))
    }
}

/// Speculatively parse a struct literal `Dom::...::AsTrait<TArgs...> { items }`;
/// rolls back the cursor when the tokens do not match that shape.
fn try_struct_lit(c: &mut Cur) -> Result<Option<StructLit>, Error> {
    let start = c.pos;
    let mut segs: Vec<Ident> = Vec::new();
    loop {
        match c.next_ident() {
            Some(id) => segs.push(id),
            None => {
                c.pos = start;
                return Ok(None);
            }
        }
        if !c.peek_double_colon() {
            break;
        }
        c.pos += 2;
    }
    let ends_astrait = segs
        .last()
        .is_some_and(|i| i == names::AS_TRAIT);
    if !ends_astrait || segs.len() < 2 {
        c.pos = start;
        return Ok(None);
    }
    let mut targs = Vec::new();
    if c.peek_punct('<') {
        match c.take_angle() {
            Some(inner) => targs = split_commas(&inner),
            None => {
                c.pos = start;
                return Ok(None);
            }
        }
    }
    if !c.peek_brace() {
        c.pos = start;
        return Ok(None);
    }
    let body = c.next_brace().expect("checked brace");
    let items = parse_lit_items(body)?;
    let span = segs[0].span();
    segs.pop();
    Ok(Some(StructLit {
        span,
        dom: segs,
        targs,
        items,
    }))
}

/// Parse the items of a struct literal (also used for inline struct literals
/// found inside expressions).
pub(crate) fn parse_lit_items(inner: TokenStream) -> Result<Vec<LitItem>, Error> {
    let mut c = Cur::new(inner);
    let mut items = Vec::new();
    while !c.eof() {
        c.skip_attrs();
        if c.eof() {
            break;
        }
        if c.eat_ident("type") {
            let name = c.expect_next_ident("expected field name")?;
            c.expect_punct('=', "after field name")?;
            let rhs = c.take_until_punct(';');
            c.expect_punct(';', "after field value")?;
            items.push(LitItem::Type { name, rhs });
        } else if c.eat_ident("const") {
            let name = c.expect_next_ident("expected const name")?;
            c.expect_punct(':', "after const name")?;
            let ty = c.take_until_punct('=');
            c.expect_punct('=', "after const type")?;
            let rhs = c.take_until_punct(';');
            c.expect_punct(';', "after const value")?;
            items.push(LitItem::Const { name, ty, rhs });
        } else if c.eat_ident("fn") {
            let name = c.expect_next_ident("expected fn name")?;
            let sig = c.take_until_brace();
            let body = c.expect_brace("expected fn body")?;
            items.push(LitItem::Fn { name, sig, body });
        } else {
            return Err(Error::new(
                c.span(),
                "expected `type`, `const`, or `fn` in struct literal",
            ));
        }
    }
    Ok(items)
}

/// Parse one `match <scrut_expr> [as Dom::AsTrait<...>] { arms }`. The
/// scrutinee type is optional: when `as ...` is omitted it is inferred from
/// the ambient bound of the scrutinee variable during lowering.
fn parse_match(c: &mut Cur) -> Result<Match, Error> {
    let span = c.span();
    c.expect_ident("match", "to begin match expression")?;
    let scrut = c.take_until_brace_or_ident("as");
    if scrut.is_empty() {
        return Err(Error::new(
            c.span(),
            "expected scrutinee expression after `match`",
        ));
    }
    let ty = if c.eat_ident("as") {
        let ty = c.take_until_brace();
        if ty.is_empty() {
            return Err(Error::new(c.span(), "expected scrutinee type after `as`"));
        }
        Some(ty)
    } else {
        None
    };
    let arms_ts = c.expect_brace("expected match arms")?;
    let mut a = Cur::new(arms_ts);
    let mut arms = Vec::new();
    while !a.eof() {
        a.skip_attrs();
        if a.eof() {
            break;
        }
        let ctor = parse_path(&mut a, "expected constructor name in match arm")?;
        let arm_span = ctor[0].span();
        let mut args = Vec::new();
        if a.peek_punct('<') {
            let sp = a.span();
            let inner = a
                .take_angle()
                .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in arm pattern"))?;
            for frag in split_commas(&inner) {
                args.push(parse_arg(frag)?);
            }
        }
        a.expect_punct('=', "in `=>` of match arm")?;
        a.expect_punct('>', "in `=>` of match arm")?;
        let rhs_span = a.span();
        let body = parse_body_form(&mut a, true)?;
        arms.push(Arm {
            span: arm_span,
            rhs_span,
            ctor,
            args,
            body,
        });
        a.eat_punct(',');
    }
    Ok(Match {
        span,
        scrut,
        ty,
        arms,
    })
}

/// Parse a braced compute block: zero or more `let Name: Bound = Rhs;`
/// bindings followed by the result form (an expression, a `match`, a struct
/// literal, or a nested braced block). A `let` binding must declare its bound:
/// `let X: = Y;` (nothing between `:` and `=`) is a spanned error, since the
/// bound is what `ComputeBlock` checks the right-hand side against.
fn parse_braced_body(inner: TokenStream) -> Result<Body, Error> {
    let mut c = Cur::new(inner);
    let mut lets = Vec::new();
    while c.peek_ident("let") {
        let let_span = c.span();
        c.pos += 1;
        let name = c.expect_next_ident("expected let binding name")?;
        c.expect_punct(':', "after let binding name")?;
        let bound = c.take_until_punct('=');
        if bound.is_empty() {
            return Err(Error::new(
                c.span(),
                "expected bound after `:` in `let` binding",
            ));
        }
        c.expect_punct('=', "after let binding bound")?;
        let rhs = c.take_until_punct(';');
        c.expect_punct(';', "after let binding value")?;
        lets.push(Let {
            span: let_span,
            name,
            bound,
            rhs,
        });
    }
    if c.eof() {
        return Err(Error::new(
            c.span(),
            "a compute block must end in a result expression or `match`",
        ));
    }
    let tail = parse_body_form(&mut c, false)?;
    if !c.eof() {
        return Err(Error::new(c.span(), "trailing tokens after compute block"));
    }
    Ok(Body::Lets(lets, Box::new(tail)))
}
