//! Parsers for body forms: `match` expressions (with arbitrary scrutinee
//! expressions and an optional `as Dom::Value<...>` annotation), composable
//! `let` compute blocks (both top-level inside `zfn` bodies and explicitly
//! braced `{ let ...; ... }`), and the direct-expression fallback.

use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::diagnostics::Error;
use crate::parse::common::{parse_arg, parse_path};
use crate::parse::cursor::Cur;
use crate::parse::struct_lit::try_struct_lit;
use crate::syntax::{Arg, Arm, Body, Let, Match};
use crate::tokens::{GroupMode, Step, rewrite_groups, split_commas};

/// Parse a body form: `match`, `if` / `else if` / `else`, top-level `let`
/// bindings (when not at a match arm), braced `let` block, struct literal,
/// impossible arm `!`, or direct expression.
pub fn parse_body_form(b: &mut Cur, at_arm: bool) -> Result<Body, Error> {
    if at_arm && b.peek_punct('!') {
        let span = b.span();
        b.pos += 1;
        return Ok(Body::Impossible(span));
    }
    if b.peek_ident("match") {
        return Ok(Body::Match(parse_match(b)?));
    }
    if b.peek_ident("if") {
        return parse_if(b);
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

/// Parse one `match <scrut_expr> [as Dom::Value<...>] { arms }` or a
/// multi-scrutinee `match (<s1> [as T1], <s2> [as T2], ...) { (P1, P2, ...) => ... }`.
/// Multi-scrutinee matches desugar directly into nested single-scrutinee
/// `match`es (grouped by the leading constructor column, with zero `TPair`
/// allocation and no `_` wildcards).
fn parse_match(c: &mut Cur) -> Result<Match, Error> {
    let span = c.span();
    c.expect_ident("match", "to begin match expression")?;
    if let Some(TokenTree::Group(g)) = c.peek()
        && g.delimiter() == Delimiter::Parenthesis
        && matches!(
            c.toks.get(c.pos + 1),
            Some(TokenTree::Group(bg)) if bg.delimiter() == Delimiter::Brace
        )
    {
        let frags = split_commas(&g.stream());
        if frags.len() >= 2 {
            let scrut_group_ts = g.stream();
            c.pos += 1;
            let scruts = parse_tuple_scrutinees(scrut_group_ts, span)?;
            let arms_ts = c.expect_brace("expected match arms")?;
            let rows = parse_tuple_arms(arms_ts, scruts.len())?;
            return desugar_tuple_match(span, &scruts, rows);
        }
    }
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

/// One column of a tuple `match`: `<expr> [as Dom::Value<...>]`.
struct TupleScrut {
    expr: TokenStream,
    ty: Option<TokenStream>,
}

/// One constructor pattern inside a tuple arm row.
struct Pat {
    span: Span,
    ctor: Vec<Ident>,
    args: Vec<Arg>,
}

/// One row of a tuple `match`: `(P1, P2, ...) => Body`.
struct TupleRow {
    rhs_span: Span,
    pats: Vec<Pat>,
    body: Body,
}

/// Parse the comma-separated scrutinees inside `match (s1 [as T1], s2 [as T2], ...)`.
fn parse_tuple_scrutinees(ts: TokenStream, span: Span) -> Result<Vec<TupleScrut>, Error> {
    let mut out = Vec::new();
    for frag in split_commas(&ts) {
        let mut sc = Cur::new(frag);
        let expr = sc.take_until_brace_or_ident("as");
        if expr.is_empty() {
            return Err(Error::new(span, "expected scrutinee expression in tuple `match`"));
        }
        let ty = if sc.eat_ident("as") {
            let ty = sc.take_rest();
            if ty.is_empty() {
                return Err(Error::new(
                    sc.span(),
                    "expected scrutinee type after `as` in tuple `match`",
                ));
            }
            Some(ty)
        } else {
            None
        };
        out.push(TupleScrut { expr, ty });
    }
    Ok(out)
}

/// Parse constructor-pattern tuple arms `(P1, P2, ...) => Body`.
fn parse_tuple_arms(arms_ts: TokenStream, arity: usize) -> Result<Vec<TupleRow>, Error> {
    let mut a = Cur::new(arms_ts);
    let mut rows = Vec::new();
    while !a.eof() {
        a.skip_attrs();
        if a.eof() {
            break;
        }
        let Some(TokenTree::Group(pg)) = a.peek().cloned() else {
            return Err(Error::new(
                a.span(),
                "expected parenthesized pattern tuple `(P1, P2, ...)` in tuple `match` arm",
            ));
        };
        if pg.delimiter() != Delimiter::Parenthesis {
            return Err(Error::new(
                pg.span(),
                "expected parenthesized pattern tuple `(P1, P2, ...)` in tuple `match` arm",
            ));
        }
        a.pos += 1;
        let mut pats = Vec::new();
        for pfrag in split_commas(&pg.stream()) {
            let mut pc = Cur::new(pfrag);
            let ctor = parse_path(&mut pc, "expected constructor name in tuple pattern")?;
            let pat_span = ctor[0].span();
            let mut args = Vec::new();
            if pc.peek_punct('<') {
                let sp = pc.span();
                let inner = pc
                    .take_angle()
                    .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in arm pattern"))?;
                for frag in split_commas(&inner) {
                    args.push(parse_arg(frag)?);
                }
            }
            if !pc.eof() {
                return Err(Error::new(pc.span(), "unexpected tokens in tuple pattern"));
            }
            pats.push(Pat {
                span: pat_span,
                ctor,
                args,
            });
        }
        if pats.len() != arity {
            return Err(Error::new(
                pg.span(),
                format!("tuple pattern has {} elements, expected {arity}", pats.len()),
            ));
        }
        a.expect_punct('=', "in `=>` of tuple match arm")?;
        a.expect_punct('>', "in `=>` of tuple match arm")?;
        let rhs_span = a.span();
        let body = parse_body_form(&mut a, true)?;
        rows.push(TupleRow {
            rhs_span,
            pats,
            body,
        });
        a.eat_punct(',');
    }
    Ok(rows)
}

/// Rename bound pattern identifiers inside a token stream (alpha-renaming when
/// two rows in the same constructor group pick different binder names).
fn rename_idents_ts(ts: &TokenStream, map: &[(String, Ident)]) -> TokenStream {
    if map.is_empty() {
        return ts.clone();
    }
    let mut step = |toks: &[TokenTree], i: usize| {
        let prev_cc = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        match &toks[i] {
            TokenTree::Ident(id) if !prev_cc => map
                .iter()
                .find(|(from, _)| *from == id.to_string())
                .map(|(_, to)| Step::one(vec![TokenTree::Ident(to.clone())])),
            _ => None,
        }
    };
    rewrite_groups(ts, GroupMode::All, &mut step)
}

/// Alpha-rename identifiers across a parsed `Body`.
fn rename_idents_body(b: Body, map: &[(String, Ident)]) -> Body {
    if map.is_empty() {
        return b;
    }
    match b {
        Body::Expr(e) => Body::Expr(rename_idents_ts(&e, map)),
        Body::Match(m) => Body::Match(Match {
            span: m.span,
            scrut: rename_idents_ts(&m.scrut, map),
            ty: m.ty.map(|t| rename_idents_ts(&t, map)),
            arms: m
                .arms
                .into_iter()
                .map(|a| Arm {
                    span: a.span,
                    rhs_span: a.rhs_span,
                    ctor: a.ctor,
                    args: a.args,
                    body: rename_idents_body(a.body, map),
                })
                .collect(),
        }),
        Body::Lets(lets, tail) => Body::Lets(
            lets.into_iter()
                .map(|l| Let {
                    span: l.span,
                    name: l.name,
                    bound: rename_idents_ts(&l.bound, map),
                    rhs: rename_idents_ts(&l.rhs, map),
                    rhs_body: l.rhs_body.map(|rb| Box::new(rename_idents_body(*rb, map))),
                })
                .collect(),
            Box::new(rename_idents_body(*tail, map)),
        ),
        Body::StructLit(mut sl) => {
            sl.targs = sl.targs.into_iter().map(|t| rename_idents_ts(&t, map)).collect();
            Body::StructLit(sl)
        }
        Body::Impossible(sp) => Body::Impossible(sp),
    }
}

/// Desugar a tuple `match` into nested single-scrutinee `Match` nodes by
/// grouping rows on the leading constructor column (preserving source order).
fn desugar_tuple_match(
    span: Span,
    scruts: &[TupleScrut],
    rows: Vec<TupleRow>,
) -> Result<Match, Error> {
    let head = &scruts[0];
    if scruts.len() == 1 {
        let arms = rows
            .into_iter()
            .map(|mut r| {
                let p = r.pats.remove(0);
                Arm {
                    span: p.span,
                    rhs_span: r.rhs_span,
                    ctor: p.ctor,
                    args: p.args,
                    body: r.body,
                }
            })
            .collect();
        return Ok(Match {
            span,
            scrut: head.expr.clone(),
            ty: head.ty.clone(),
            arms,
        });
    }

    let mut groups: Vec<(Vec<String>, Span, Span, Vec<Ident>, Vec<Arg>, Vec<TupleRow>)> =
        Vec::new();
    for mut row in rows {
        let p = row.pats.remove(0);
        let key: Vec<String> = p.ctor.iter().map(ToString::to_string).collect();
        if let Some((_, _, _, _, canon_args, grp_rows)) =
            groups.iter_mut().find(|(k, _, _, _, _, _)| *k == key)
        {
            if p.args.len() != canon_args.len() {
                return Err(Error::new(
                    p.span,
                    format!(
                        "constructor pattern has {} arguments, expected {}",
                        p.args.len(),
                        canon_args.len()
                    ),
                ));
            }
            let mut renames = Vec::new();
            for (canon_arg, cur_arg) in canon_args.iter().zip(p.args.iter()) {
                if let (Arg::Typed { name: cn, .. }, Arg::Typed { name: rn, .. }) =
                    (canon_arg, cur_arg)
                    && cn != rn
                {
                    renames.push((rn.to_string(), cn.clone()));
                }
            }
            row.body = rename_idents_body(row.body, &renames);
            grp_rows.push(row);
        } else {
            groups.push((key, p.span, row.rhs_span, p.ctor, p.args, vec![row]));
        }
    }

    let mut arms = Vec::with_capacity(groups.len());
    for (_, arm_span, rhs_span, ctor, args, grp_rows) in groups {
        let inner = desugar_tuple_match(rhs_span, &scruts[1..], grp_rows)?;
        arms.push(Arm {
            span: arm_span,
            rhs_span,
            ctor,
            args,
            body: Body::Match(inner),
        });
    }
    Ok(Match {
        span,
        scrut: head.expr.clone(),
        ty: head.ty.clone(),
        arms,
    })
}

/// Extract the domain path prefix preceding `::Value` (or all leading
/// identifier segments) for `if cond as Dom::Value { ... } else { ... }`.
fn bool_dom_path(ty: &TokenStream, span: Span) -> Vec<Ident> {
    let toks: Vec<TokenTree> = ty.clone().into_iter().collect();
    if let Some((segs, _)) = crate::tokens::leading_path(&toks) {
        if segs.len() >= 2 && segs.last().is_some_and(|id| id == "Value") {
            return segs[..segs.len() - 1].to_vec();
        }
        if !segs.is_empty() {
            return segs;
        }
    }
    vec![Ident::new("TBool", span)]
}

/// Desugar `if <cond> [as Dom::Value] { <then> } else [if ... | { <else> }]`
/// directly into a lazy `match` on `Dom::True` / `Dom::False`.
fn parse_if(c: &mut Cur) -> Result<Body, Error> {
    let span = c.span();
    c.expect_ident("if", "to begin `if` expression")?;
    let cond = c.take_until_brace_or_ident("as");
    if cond.is_empty() {
        return Err(Error::new(
            c.span(),
            "expected condition expression after `if`",
        ));
    }
    let explicit_ty = if c.eat_ident("as") {
        let ty = c.take_until_brace();
        if ty.is_empty() {
            return Err(Error::new(c.span(), "expected boolean type after `as`"));
        }
        Some(ty)
    } else {
        None
    };
    let then_ts = c.expect_brace("expected `{ ... }` body after `if` condition")?;
    let then_span = c.span();
    let then_body = parse_braced_body(then_ts)?;
    if !c.eat_ident("else") {
        return Err(Error::new(
            c.span(),
            "expected `else` after `if` branch (`zfn` conditionals must be exhaustive)",
        ));
    }
    let else_span = c.span();
    let else_body = if c.peek_ident("if") {
        parse_if(c)?
    } else {
        let else_ts = c.expect_brace("expected `{ ... }` or `if` after `else`")?;
        parse_braced_body(else_ts)?
    };
    let dom = match &explicit_ty {
        Some(ty) => bool_dom_path(ty, span),
        None => vec![Ident::new("TBool", span)],
    };
    let mut true_ctor = dom.clone();
    true_ctor.push(Ident::new("True", span));
    let mut false_ctor = dom;
    false_ctor.push(Ident::new("False", span));
    let match_ty = explicit_ty.unwrap_or_else(|| quote! { TBool::Value });
    Ok(Body::Match(Match {
        span,
        scrut: cond,
        ty: Some(match_ty),
        arms: vec![
            Arm {
                span,
                rhs_span: then_span,
                ctor: true_ctor,
                args: Vec::new(),
                body: then_body,
            },
            Arm {
                span: else_span,
                rhs_span: else_span,
                ctor: false_ctor,
                args: Vec::new(),
                body: else_body,
            },
        ],
    }))
}

/// Parse zero or more `let Name: Bound = Rhs;` bindings from `c`. Each binding
/// must declare both its bound (`let X: = Y;` is rejected) and a non-empty
/// right-hand side (`let X: B = ;` is rejected). A right-hand side starting
/// with `match` or `if` is parsed as a structured [`Body`].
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
        if c.peek_ident("match") {
            let body = Body::Match(parse_match(c)?);
            c.expect_punct(';', "after `match` in `let` binding")?;
            lets.push(Let {
                span: let_span,
                name,
                bound,
                rhs: TokenStream::new(),
                rhs_body: Some(Box::new(body)),
            });
            continue;
        }
        if c.peek_ident("if") {
            let body = parse_if(c)?;
            c.expect_punct(';', "after `if` in `let` binding")?;
            lets.push(Let {
                span: let_span,
                name,
                bound,
                rhs: TokenStream::new(),
                rhs_body: Some(Box::new(body)),
            });
            continue;
        }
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
            rhs_body: None,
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
