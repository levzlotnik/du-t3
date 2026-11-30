//! Parsers for domain declarations (`zenum`, `zstruct`, `decl zfn`) and
//! shared parameter/argument lists.

use proc_macro2::{TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::{split_commas, Cur};
use crate::syntax::{Arg, Ctor, DeclZfn, Param, StructItem, Zenum, Zstruct};

/// Parse a `<Name: Bound, ...>` parameter list.
pub fn parse_params(cur: &mut Cur) -> Result<Vec<Param>, Error> {
    let span = cur.span();
    let inner = cur
        .take_angle()
        .ok_or_else(|| Error::new(span, "expected `<...>` parameter list"))?;
    let mut params = Vec::new();
    for frag in split_commas(&inner) {
        let mut c = Cur::new(frag);
        let name = c.expect_next_ident("expected parameter name")?;
        c.expect_punct(':', "in parameter")?;
        let bound = c.take_rest();
        if bound.is_empty() {
            return Err(Error::new(c.span(), "expected parameter bound after `:`"));
        }
        params.push(Param { name, bound });
    }
    Ok(params)
}

/// Parse one constructor or match-pattern argument: `Name: Bounds` vs bare
/// type expression. A single `:` (not `::`) after a leading identifier marks a
/// typed argument.
pub fn parse_arg(frag: TokenStream) -> Result<Arg, Error> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    if toks.len() >= 2 {
        let second_is_colon = matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':');
        let third_is_colon =
            matches!(toks.get(2), Some(TokenTree::Punct(p)) if p.as_char() == ':');
        if second_is_colon && !third_is_colon {
            if let TokenTree::Ident(name) = &toks[0] {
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

/// Parse one `zstruct` domain.
pub fn parse_zstruct(c: &mut Cur) -> Result<Zstruct, Error> {
    let name = c.expect_next_ident("expected zstruct name")?;
    let params = if c.peek_punct('<') {
        parse_params(c)?
    } else {
        Vec::new()
    };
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
        items,
    })
}

/// Parse one item inside a `zstruct` body.
fn parse_struct_item(b: &mut Cur) -> Result<StructItem, Error> {
    if b.eat_ident("type") {
        let name = b.expect_next_ident("expected field name")?;
        b.expect_punct(':', "after field name")?;
        let bound = b.take_until_punct(';');
        b.expect_punct(';', "after field bound")?;
        Ok(StructItem::Type { name, bound })
    } else if b.eat_ident("const") {
        let name = b.expect_next_ident("expected const name")?;
        b.expect_punct(':', "after const name")?;
        let ty = b.take_until_punct(';');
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

/// Parse one `decl zfn` signature.
pub fn parse_decl_zfn(c: &mut Cur) -> Result<DeclZfn, Error> {
    let name = c.expect_next_ident("expected decl zfn name")?;
    let args = if c.peek_punct('<') {
        parse_params(c)?
    } else {
        Vec::new()
    };
    c.expect_punct(':', "before decl result type")?;
    let ret = c.take_until_punct(';');
    c.expect_punct(';', "after decl zfn")?;
    Ok(DeclZfn { name, args, ret })
}
