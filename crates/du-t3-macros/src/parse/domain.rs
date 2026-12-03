//! Parsers for domain declarations (`zenum`, `zstruct`, `decl zfn`) and
//! shared parameter/argument lists.

use proc_macro2::{Span, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::{split_commas, Cur};
use crate::syntax::{Arg, Ctor, DeclZfn, Param, StructItem, Zenum, Zstruct};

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
pub(crate) fn parse_params_with(cur: &mut Cur, refined_self: bool) -> Result<Vec<Param>, Error> {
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
                        first_span(&rest),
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
pub(crate) fn starts_with_angle(ts: &TokenStream) -> bool {
    matches!(
        ts.clone().into_iter().next(),
        Some(TokenTree::Punct(p)) if p.as_char() == '<'
    )
}

/// Leading token span of a token stream, falling back to the call site.
fn first_span(ts: &TokenStream) -> Span {
    ts.clone()
        .into_iter()
        .next()
        .map(|t| t.span())
        .unwrap_or_else(Span::call_site)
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

/// Parse one `zenum` constructor.
fn parse_ctor(mut c: Cur) -> Result<Ctor, Error> {
    c.skip_attrs();
    let name = c.expect_next_ident("expected constructor name")?;
    let mut args = Vec::new();
    if c.peek_punct('<') {
        let sp = c.span();
        let inner = c
            .take_angle()
            .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in constructor"))?;
        for frag in split_commas(&inner) {
            args.push(parse_arg(frag)?);
        }
    }
    let ret = if c.peek_punct('=') {
        c.pos += 1;
        c.expect_punct('>', "in `=>` after constructor")?;
        Some(c.take_rest())
    } else {
        None
    };
    if !c.eof() {
        return Err(Error::new(c.span(), "trailing tokens in constructor"));
    }
    Ok(Ctor { name, args, ret })
}

/// Parse one `zenum` domain, with optional uniform `<Params...>` and optional
/// indexed `: <Indices...> -> Type` signature.
pub fn parse_zenum(c: &mut Cur) -> Result<Zenum, Error> {
    let name = c.expect_next_ident("expected zenum name")?;
    let params = if c.peek_punct('<') {
        parse_params(c)?
    } else {
        Vec::new()
    };
    let indices = if c.eat_punct(':') {
        let idx = parse_params(c)?;
        c.expect_punct('-', "for `-> Type` after zenum index list")?;
        c.expect_punct('>', "for `-> Type` after zenum index list")?;
        c.expect_ident("Type", "after `->` in indexed zenum header")?;
        idx
    } else {
        Vec::new()
    };
    let body = c.expect_brace("expected zenum body")?;
    let mut ctors = Vec::new();
    for frag in split_commas(&body) {
        let mut fc = Cur::new(frag);
        fc.skip_attrs();
        if fc.eof() {
            continue;
        }
        ctors.push(parse_ctor(fc)?);
    }
    Ok(Zenum {
        name,
        params,
        indices,
        ctors,
    })
}

/// Parse one `zstruct` domain, with optional `<Params...>` and optional
/// trailing `where` predicates.
pub fn parse_zstruct(c: &mut Cur) -> Result<Zstruct, Error> {
    let name = c.expect_next_ident("expected zstruct name")?;
    let params = if c.peek_punct('<') {
        parse_params(c)?
    } else {
        Vec::new()
    };
    let where_preds = parse_where(c, |c| c.take_until_brace());
    let body = c.expect_brace("expected zstruct body")?;
    let mut b = Cur::new(body);
    let mut items = Vec::new();
    while !b.eof() {
        b.skip_attrs();
        if b.eof() {
            break;
        }
        items.push(parse_struct_item(&mut b)?);
    }
    Ok(Zstruct {
        name,
        params,
        where_preds,
        items,
    })
}

/// Parse one item inside a `zstruct` body. A `type` field must declare its
/// bound and a `const` item its type: nothing between `:` and `;` is an error.
fn parse_struct_item(b: &mut Cur) -> Result<StructItem, Error> {
    if b.eat_ident("type") {
        let name = b.expect_next_ident("expected field name")?;
        b.expect_punct(':', "after field name")?;
        let bound = b.take_until_punct(';');
        if bound.is_empty() {
            return Err(Error::new(b.span(), "expected bound after `:` in zstruct item"));
        }
        b.expect_punct(';', "after field bound")?;
        Ok(StructItem::Type { name, bound })
    } else if b.eat_ident("const") {
        let name = b.expect_next_ident("expected const name")?;
        b.expect_punct(':', "after const name")?;
        let ty = b.take_until_punct(';');
        if ty.is_empty() {
            return Err(Error::new(b.span(), "expected type after `:` in zstruct item"));
        }
        b.expect_punct(';', "after const type")?;
        Ok(StructItem::Const { name, ty })
    } else if b.eat_ident("fn") {
        let name = b.expect_next_ident("expected fn name")?;
        let sig = b.take_until_punct(';');
        b.expect_punct(';', "after fn signature")?;
        Ok(StructItem::Fn { name, sig })
    } else {
        Err(Error::new(
            b.span(),
            "expected `type`, `const`, or `fn` in zstruct body",
        ))
    }
}

/// Parse one `decl zfn` signature, with an optional trailing `where` clause.
pub fn parse_decl_zfn(c: &mut Cur) -> Result<DeclZfn, Error> {
    let name = c.expect_next_ident("expected decl zfn name")?;
    let args = if c.peek_punct('<') {
        parse_params(c)?
    } else {
        Vec::new()
    };
    c.expect_punct(':', "before decl result type")?;
    let ret = c.take_until_ident_or_punct("where", ';');
    let where_preds = parse_where(c, |c| c.take_until_punct(';'));
    c.expect_punct(';', "after decl zfn")?;
    if ret.is_empty() {
        return Err(Error::new(c.span(), "expected result type before `where`"));
    }
    Ok(DeclZfn {
        name,
        args,
        ret,
        where_preds,
    })
}
