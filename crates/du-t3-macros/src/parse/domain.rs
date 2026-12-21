//! Parsers for the domain declarations: `zenum` (including indexed GADT
//! headers and constructors), `zstruct` (including record items), and
//! `decl zfn` signatures.

use proc_macro2::TokenStream;
use quote::quote;

use crate::analyze::fn_generic_params;
use crate::diagnostics::Error;
use crate::parse::common::{
    parse_arg, parse_generics, parse_generics_inner, parse_params, parse_where,
};
use crate::parse::cursor::Cur;
use crate::syntax::{Ctor, CtorField, DeclZfn, StructItem, Zenum, Zstruct};
use crate::tokens::split_commas;

/// Parse optional `{ field: Ty, ... }` runtime fields on a `zenum` constructor.
fn parse_ctor_fields(body: TokenStream) -> Result<Vec<CtorField>, Error> {
    let mut fields = Vec::new();
    for frag in split_commas(&body) {
        let mut fc = Cur::new(frag);
        fc.skip_attrs();
        if fc.eof() {
            continue;
        }
        fc.eat_ident("pub");
        let name = fc.expect_next_ident("expected constructor field name")?;
        fc.expect_punct(':', "after constructor field name")?;
        let ty = fc.take_rest();
        if ty.is_empty() {
            return Err(Error::new(
                fc.span(),
                "expected field type after `:` in zenum constructor",
            ));
        }
        fields.push(CtorField { name, ty });
    }
    Ok(fields)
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
    let runtime_fields = if c.peek_brace() {
        let body = c.expect_brace("expected constructor field block")?;
        parse_ctor_fields(body)?
    } else {
        Vec::new()
    };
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
    Ok(Ctor {
        name,
        args,
        runtime_fields,
        ret,
    })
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

/// Parse one item inside a `zstruct` body.
///
/// `type` items accept full Rust associated-type / GAT syntax
/// (`type Name [<Generics...>] [: Bound] [where Preds...] [= Default];`),
/// rejecting only a dangling `:` with no bound (`type Name:;`). `const` items
/// accept optional defaults (`const NAME: Ty [= Default];`), and `fn` items
/// accept optional default bodies.
fn parse_struct_item(b: &mut Cur) -> Result<StructItem, Error> {
    if b.eat_ident("type") {
        let name = b.expect_next_ident("expected field name")?;
        let (generics, generic_args) = if b.peek_punct('<') {
            let sp = b.span();
            let inner = b
                .take_angle()
                .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in zstruct type item"))?;
            let gen_ts = quote! { <#inner> };
            let args = fn_generic_params(&gen_ts);
            (gen_ts, args)
        } else {
            (TokenStream::new(), Vec::new())
        };
        let bound = if b.eat_punct(':') {
            let ts = b.take_until_any(Some("where"), &['=', ';']);
            if ts.is_empty() {
                return Err(Error::new(b.span(), "expected bound after `:` in zstruct item"));
            }
            ts
        } else {
            TokenStream::new()
        };
        let mut where_clause = if b.eat_ident("where") {
            let preds = b.take_until_any(None, &['=', ';']);
            if preds.is_empty() {
                return Err(Error::new(
                    b.span(),
                    "expected predicates after `where` in zstruct type item",
                ));
            }
            quote! { where #preds }
        } else {
            TokenStream::new()
        };
        let default_ty = if b.eat_punct('=') {
            let rhs = b.take_until_any(Some("where"), &[';']);
            if rhs.is_empty() {
                return Err(Error::new(
                    b.span(),
                    "expected default type after `=` in zstruct type item",
                ));
            }
            if where_clause.is_empty() && b.eat_ident("where") {
                let preds = b.take_until_punct(';');
                if preds.is_empty() {
                    return Err(Error::new(
                        b.span(),
                        "expected predicates after `where` in zstruct type item",
                    ));
                }
                where_clause = quote! { where #preds };
            }
            rhs
        } else {
            TokenStream::new()
        };
        b.expect_punct(';', "after type item in zstruct")?;
        Ok(StructItem::Type {
            name,
            generics,
            generic_args,
            bound,
            where_clause,
            default_ty,
        })
    } else if b.eat_ident("const") {
        let name = b.expect_next_ident("expected const name")?;
        b.expect_punct(':', "after const name")?;
        let ty = b.take_until_any(None, &['=', ';']);
        if ty.is_empty() {
            return Err(Error::new(b.span(), "expected type after `:` in zstruct item"));
        }
        let default_val = if b.eat_punct('=') {
            let rhs = b.take_until_punct(';');
            if rhs.is_empty() {
                return Err(Error::new(
                    b.span(),
                    "expected default value after `=` in zstruct const item",
                ));
            }
            Some(rhs)
        } else {
            None
        };
        b.expect_punct(';', "after const type")?;
        Ok(StructItem::Const {
            name,
            ty,
            default_val,
        })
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

/// Parse one `decl zfn` Pi signature:
/// `decl zfn Name { ['a...,] TArgs... } [: <Indices...>] <IArgs...> -> Ret [where Preds...];`
pub fn parse_decl_zfn(c: &mut Cur, attrs: TokenStream) -> Result<DeclZfn, Error> {
    let name = c.expect_next_ident("expected decl zfn name")?;
    let brace_inner = c.expect_brace("expected `{ TArgs... }` after `decl zfn` name")?;
    let (lifetimes, targs) = parse_generics_inner(&brace_inner, false)?;
    let indices = if c.eat_punct(':') {
        parse_params(c)?
    } else {
        Vec::new()
    };
    let (iarg_lifetimes, iargs) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        return Err(Error::new(
            c.span(),
            "expected `<IArgs...>` applied argument list in `decl zfn`",
        ));
    };
    if !iarg_lifetimes.is_empty() {
        return Err(Error::new(
            iarg_lifetimes[0].name.span(),
            "lifetime parameters in `decl zfn` belong inside `{ ... }`, not `<IArgs...>`",
        ));
    }
    if iargs.is_empty() {
        return Err(Error::new(
            c.span(),
            "`decl zfn` requires at least one applied argument in `<IArgs...>`",
        ));
    }
    c.expect_punct('-', "expected `->` before `decl zfn` return bound")?;
    c.expect_punct('>', "expected `->` before `decl zfn` return bound")?;
    let ret = c.take_until_ident_or_punct("where", ';');
    let where_preds = parse_where(c, |c| c.take_until_punct(';'));
    c.expect_punct(';', "after `decl zfn`")?;
    if ret.is_empty() {
        return Err(Error::new(c.span(), "expected return bound after `->` in `decl zfn`"));
    }
    Ok(DeclZfn {
        attrs,
        name,
        lifetimes,
        targs,
        indices,
        iargs,
        ret,
        where_preds,
    })
}
