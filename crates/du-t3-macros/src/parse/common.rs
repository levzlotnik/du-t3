//! Shared parsers for parameter lists, trailing `where` clauses, constructor /
//! pattern arguments, and `::`-separated paths.

use proc_macro2::{Ident, Span, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::Cur;
use crate::syntax::{Arg, LifetimeParam, Param};
use crate::tokens::{first_span, split_commas};

/// Parse a `<Name[: Bound], ...>` type-parameter list, skipping any leading
/// lifetime parameters; the bound may be omitted (`<T>`), yielding an empty
/// `bound`.
pub fn parse_params(cur: &mut Cur) -> Result<Vec<Param>, Error> {
    parse_generics(cur).map(|(_, params)| params)
}

/// Parse a generic list `<'a, 'b: 'a, T: Type, ...>` into its lifetime
/// parameters (in declaration order) and its type parameters. A fragment
/// starting with a tick is a lifetime; every other fragment is a `Param`.
pub fn parse_generics(
    cur: &mut Cur,
) -> Result<(Vec<LifetimeParam>, Vec<Param>), Error> {
    parse_generics_with(cur, false)
}

/// Parse a generic list into lifetimes and type parameters, with the
/// `refined_self` allowance of `parse_params_with`.
pub fn parse_generics_with(
    cur: &mut Cur,
    refined_self: bool,
) -> Result<(Vec<LifetimeParam>, Vec<Param>), Error> {
    let span = cur.span();
    let inner = cur
        .take_angle()
        .ok_or_else(|| Error::new(span, "expected `<...>` parameter list"))?;
    parse_generics_inner(&inner, refined_self)
}

/// Parse the comma-separated contents of a `<...>` or `{...}` generic parameter list.
pub fn parse_generics_inner(
    inner: &TokenStream,
    refined_self: bool,
) -> Result<(Vec<LifetimeParam>, Vec<Param>), Error> {
    let mut lifetimes = Vec::new();
    let mut params = Vec::new();
    for frag in split_commas(inner) {
        if let Some(life) = parse_lifetime(&frag)? {
            lifetimes.push(life);
            continue;
        }
        params.push(parse_type_param(frag, refined_self)?);
    }
    Ok((lifetimes, params))
}

/// Parse one comma fragment as a lifetime parameter `'a` or `'a: 'b`, or
/// return `None` when it does not begin with a tick.
fn parse_lifetime(frag: &TokenStream) -> Result<Option<LifetimeParam>, Error> {
    let mut c = Cur::new(frag.clone());
    if !c.peek_punct('\'') {
        return Ok(None);
    }
    c.pos += 1;
    let name = c.expect_next_ident("expected a lifetime name after `'`")?;
    let bound = if c.eat_punct(':') {
        let bound = c.take_rest();
        if bound.is_empty() {
            return Err(Error::new(
                c.span(),
                "expected an outlives bound after `:` in a lifetime parameter",
            ));
        }
        Some(bound)
    } else {
        let rest = c.take_rest();
        if !rest.is_empty() {
            return Err(Error::new(
                first_span(&rest).unwrap_or_else(Span::call_site),
                "expected `:` or the end of the lifetime parameter",
            ));
        }
        None
    };
    Ok(Some(LifetimeParam { name, bound }))
}

/// Parse one comma fragment as a `Name[: Bound]` type parameter.
fn parse_type_param(frag: TokenStream, refined_self: bool) -> Result<Param, Error> {
    let mut c = Cur::new(frag);
    let name = c.expect_next_ident("expected parameter name")?;
    let bound = if c.eat_punct(':') {
        let bound = c.take_rest();
        if bound.is_empty() {
            return Err(Error::new(c.span(), "expected parameter bound after `:`"));
        }
        bound
    } else {
        let rest = c.take_rest();
        if !rest.is_empty() {
            if !refined_self || name != "Self" || !starts_with_angle(&rest) {
                return Err(Error::new(
                    first_span(&rest).unwrap_or_else(Span::call_site),
                    "expected `:` or the end of the parameter",
                ));
            }
            rest
        } else {
            TokenStream::new()
        }
    };
    Ok(Param { name, bound })
}

/// Whether the first token of `ts` is `<`.
fn starts_with_angle(ts: &TokenStream) -> bool {
    matches!(
        ts.clone().into_iter().next(),
        Some(TokenTree::Punct(p)) if p.as_char() == '<'
    )
}

/// Parse an optional trailing `where Pred1, Pred2, ...` clause, collecting
/// its predicates with `take_preds` (which stops at the following item).
pub fn parse_where(
    cur: &mut Cur,
    take_preds: impl FnOnce(&mut Cur) -> TokenStream,
) -> Vec<TokenStream> {
    if cur.eat_ident("where") {
        split_commas(&take_preds(cur))
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect()
    } else {
        Vec::new()
    }
}

/// Parse one constructor or match-pattern argument: `Name: Bounds` vs bare
/// type expression. A single `:` (not `::`) after a leading identifier marks a
/// typed argument, whose bound must be non-empty (`Head:` alone is an error).
pub fn parse_arg(frag: TokenStream) -> Result<Arg, Error> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    if toks.len() >= 2 {
        let second_is_colon = matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':');
        let third_is_colon =
            matches!(toks.get(2), Some(TokenTree::Punct(p)) if p.as_char() == ':');
        if second_is_colon && !third_is_colon {
            if let TokenTree::Ident(name) = &toks[0] {
                if toks.len() == 2 {
                    return Err(Error::new(
                        toks[1].span(),
                        "expected bound after `:` in argument",
                    ));
                }
                let bound: TokenStream = toks[2..].to_vec().into_iter().collect();
                return Ok(Arg::Typed {
                    name: name.clone(),
                    bound,
                });
            }
        }
    }
    Ok(Arg::Bare { tokens: frag })
}

/// Parse a `::`-separated identifier path of one or more segments.
pub fn parse_path(cur: &mut Cur, msg: &str) -> Result<Vec<Ident>, Error> {
    let mut segs = vec![cur.expect_next_ident(msg)?];
    while cur.peek_double_colon() {
        cur.pos += 2;
        segs.push(cur.expect_next_ident("expected path segment after `::`")?);
    }
    Ok(segs)
}
