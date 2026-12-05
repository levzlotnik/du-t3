//! Shared parsers for parameter lists, trailing `where` clauses, constructor /
//! pattern arguments, and `::`-separated paths.

use proc_macro2::{Ident, Span, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::Cur;
use crate::syntax::{Arg, Param};
use crate::tokens::{first_span, split_commas};

/// Parse a `<Name[: Bound], ...>` parameter list; the bound may be omitted
/// (`<T>`), yielding an empty `bound`.
pub fn parse_params(cur: &mut Cur) -> Result<Vec<Param>, Error> {
    parse_params_with(cur, false)
}

/// Parse a `<Name[: Bound], ...>` parameter list; the bound may be omitted
/// (`<T>`), yielding an empty `bound`. When `refined_self` is set, a
/// parameter written without a `:` yet carrying tokens is the refined
/// receiver `Self<Refinements...>` of an associated `zfn` (see
/// `analyze::desugar_associated`): its angle-bracket refinements are kept in
/// `bound` verbatim; any other such parameter is an error.
pub fn parse_params_with(cur: &mut Cur, refined_self: bool) -> Result<Vec<Param>, Error> {
    let span = cur.span();
    let inner = cur
        .take_angle()
        .ok_or_else(|| Error::new(span, "expected `<...>` parameter list"))?;
    let mut params = Vec::new();
    for frag in split_commas(&inner) {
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
        params.push(Param { name, bound });
    }
    Ok(params)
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
