//! Parsers for the domain declarations: `zenum` (including indexed GADT
//! headers and constructors), `zstruct` (including record items), and
//! `decl zfn` signatures.

use crate::diagnostics::Error;
use crate::parse::common::{parse_arg, parse_generics, parse_params, parse_where};
use crate::parse::cursor::Cur;
use crate::syntax::{Ctor, DeclZfn, StructItem, Zenum, Zstruct};
use crate::tokens::split_commas;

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
    let (lifetimes, params) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        (Vec::new(), Vec::new())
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
        lifetimes,
        params,
        indices,
        ctors,
    })
}

/// Parse one `zstruct` domain, with optional `<Params...>` and optional
/// trailing `where` predicates.
pub fn parse_zstruct(c: &mut Cur) -> Result<Zstruct, Error> {
    let name = c.expect_next_ident("expected zstruct name")?;
    let (lifetimes, params) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        (Vec::new(), Vec::new())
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
        lifetimes,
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
        let sig = b.take_until_semi_or_brace();
        if b.peek_punct(';') {
            b.pos += 1;
            Ok(StructItem::Fn {
                name,
                sig,
                default_body: None,
            })
        } else if b.peek_brace() {
            let body = b.expect_brace("expected the fn default body")?;
            Ok(StructItem::Fn {
                name,
                sig,
                default_body: Some(body),
            })
        } else {
            Err(Error::new(
                b.span(),
                "expected `;` or a `{ ... }` default body after the fn signature",
            ))
        }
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
    let (lifetimes, args) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        (Vec::new(), Vec::new())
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
        lifetimes,
        args,
        ret,
        where_preds,
    })
}
