//! Parsers for body forms: `match` expressions (with arbitrary scrutinee
//! expressions and an optional `as Dom::AsTrait<...>` annotation), composable
//! `let` compute blocks (both top-level inside `zfn` bodies and explicitly
//! braced `{ let ...; ... }`), and the direct-expression fallback.

use proc_macro2::TokenStream;

use crate::diagnostics::Error;
use crate::parse::common::{parse_arg, parse_path};
use crate::parse::cursor::Cur;
use crate::parse::struct_lit::try_struct_lit;
use crate::syntax::{Arm, Body, Let, Match};
use crate::tokens::split_commas;

/// Parse a body form: `match`, top-level `let` bindings (when not at a match
/// arm), braced `let` block, struct literal, impossible arm `!`, or direct
/// expression.
pub fn parse_body_form(b: &mut Cur, at_arm: bool) -> Result<Body, Error> {
    if at_arm && b.peek_punct('!') {
        let span = b.span();
        b.pos += 1;
        return Ok(Body::Impossible(span));
    }
    if b.peek_ident("match") {
        return Ok(Body::Match(parse_match(b)?));
    }
    if !at_arm && b.peek_ident("let") {
        let lets = parse_let_bindings(b)?;
        if b.eof() {
            return Err(Error::new(
                b.span(),
                "a compute block must end in a result expression or `match`",
            ));
        }
        let tail = parse_body_form(b, false)?;
        return Ok(Body::Lets(lets, Box::new(tail)));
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

/// Parse zero or more `let Name: Bound = Rhs;` bindings from `c`. Each binding
/// must declare both its bound (`let X: = Y;` is rejected) and a non-empty
/// right-hand side (`let X: B = ;` is rejected).
fn parse_let_bindings(c: &mut Cur) -> Result<Vec<Let>, Error> {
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
        if rhs.is_empty() {
            return Err(Error::new(
                c.span(),
                "expected expression after `=` in `let` binding",
            ));
        }
        c.expect_punct(';', "after let binding value")?;
        lets.push(Let {
            span: let_span,
            name,
            bound,
            rhs,
        });
    }
    Ok(lets)
}

/// Parse a braced compute block: zero or more `let Name: Bound = Rhs;`
/// bindings followed by the result form (an expression, a `match`, a struct
/// literal, or a nested braced block).
fn parse_braced_body(inner: TokenStream) -> Result<Body, Error> {
    let mut c = Cur::new(inner);
    let lets = parse_let_bindings(&mut c)?;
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
