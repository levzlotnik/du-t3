//! Parser for `impl` items: distinguishes module-attached `impl Dom { ... }`
//! blocks from ad-hoc signature attachments
//! `impl<...> [Name =] Zfn<...> as Sig<'a..., TypeCell = Expr>(TermCell, ...) [where ...];`.

use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::common::{parse_generics, parse_path, parse_where};
use crate::parse::cursor::Cur;
use crate::parse::rust_item::take_rust_item;
use crate::parse::zfn::parse_zfn;
use crate::syntax::{
    Attach, ImplBlock, ImplItem, Item, LifetimeParam, MacroDef, Param, RustItem, TermCellBinding,
    TypeCellBinding,
};
use crate::tokens::{is_lifetime, split_commas};

/// Parse either an `impl Dom { ... }` block or an `impl ... as Sig...;`
/// attachment once the leading `impl` keyword has been consumed.
pub fn parse_impl_or_attach(c: &mut Cur, span: Span, attrs: TokenStream) -> Result<Item, Error> {
    let (lifetimes, params) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        (Vec::new(), Vec::new())
    };

    let is_named_attach = matches!(c.peek(), Some(TokenTree::Ident(_)))
        && matches!(c.toks.get(c.pos + 1), Some(TokenTree::Punct(p)) if p.as_char() == '=');
    if is_named_attach {
        let handle = c.expect_next_ident("expected attachment handle name")?;
        c.expect_punct('=', "after attachment handle name")?;
        return parse_attach_tail(c, span, attrs, lifetimes, params, Some(handle))
            .map(Item::Attach);
    }

    let path = parse_path(c, "expected the `impl` target domain or `zfn` path")?;
    let angle_args: Vec<TokenStream> = if c.peek_punct('<') {
        let sp = c.span();
        let inner = c.take_angle().ok_or_else(|| {
            Error::new(sp, "unbalanced `<...>` after the `impl` target name")
        })?;
        split_commas(&inner)
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect()
    } else {
        Vec::new()
    };

    if c.peek_ident("as") {
        return parse_attach_after_zfn(
            c, span, attrs, lifetimes, params, None, path, angle_args,
        )
        .map(Item::Attach);
    }

    if path.len() != 1 {
        return Err(Error::new(
            span,
            "du_t3::program!: `impl Dom { ... }` target must be a bare domain identifier (or write `as Sig...;` for an attachment)",
        ));
    }
    let target = path.into_iter().next().expect("len 1");
    let body = c.expect_brace("expected the `impl Dom { ... }` body")?;
    let mut b = Cur::new(body);
    let mut items = Vec::new();
    while !b.eof() {
        let item_attrs = b.take_attrs();
        if b.eof() {
            break;
        }
        items.push(parse_impl_item(&mut b, item_attrs)?);
    }
    Ok(Item::Impl(ImplBlock {
        span,
        lifetimes,
        params,
        target,
        target_args: angle_args,
        items,
    }))
}

/// Parse `ZfnPath[<Args...>] as SigPath[<...>](...) [where ...];` after `Name =`.
fn parse_attach_tail(
    c: &mut Cur,
    span: Span,
    attrs: TokenStream,
    lifetimes: Vec<LifetimeParam>,
    params: Vec<Param>,
    handle: Option<Ident>,
) -> Result<Attach, Error> {
    let zfn_path = parse_path(c, "expected `zfn` path after `=` in attachment")?;
    let zfn_args = if c.peek_punct('<') {
        let sp = c.span();
        let inner = c
            .take_angle()
            .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in attachment `zfn` arguments"))?;
        split_commas(&inner)
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    parse_attach_after_zfn(
        c, span, attrs, lifetimes, params, handle, zfn_path, zfn_args,
    )
}

/// Parse `as SigPath[<'a..., TypeCell = Expr, ...>](TermCell [= Param], ...) [where ...];`.
#[allow(clippy::too_many_arguments)]
fn parse_attach_after_zfn(
    c: &mut Cur,
    span: Span,
    attrs: TokenStream,
    lifetimes: Vec<LifetimeParam>,
    params: Vec<Param>,
    handle: Option<Ident>,
    zfn_path: Vec<Ident>,
    zfn_args: Vec<TokenStream>,
) -> Result<Attach, Error> {
    c.expect_ident("as", "in signature attachment")?;
    let sig_path = parse_path(c, "expected signature path after `as`")?;

    let mut sig_lifetimes = Vec::new();
    let mut type_bindings = Vec::new();
    if c.peek_punct('<') {
        let sp = c.span();
        let inner = c.take_angle().ok_or_else(|| {
            Error::new(sp, "unbalanced `<...>` in attachment signature arguments")
        })?;
        for part in split_commas(&inner) {
            if part.is_empty() {
                continue;
            }
            if is_lifetime(&part) {
                sig_lifetimes.push(part);
                continue;
            }
            let mut pc = Cur::new(part);
            let cell = pc.expect_next_ident(
                "expected `TypeCell = Expr` binding in attachment signature `<...>`",
            )?;
            pc.expect_punct('=', "after type cell name in attachment signature `<...>`")?;
            let expr = pc.take_until_punct(';');
            if expr.is_empty() {
                return Err(Error::new(
                    cell.span(),
                    "du_t3::program!: expected type expression after `=` in attachment signature",
                ));
            }
            type_bindings.push(TypeCellBinding { cell, expr });
        }
    }

    let paren_ts = match c.peek() {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => {
            let s = g.stream();
            c.pos += 1;
            s
        }
        _ => {
            return Err(Error::new(
                c.span(),
                "du_t3::program!: expected `(TermCell, ...)` term argument list in attachment",
            ));
        }
    };

    let mut term_bindings = Vec::new();
    for part in split_commas(&paren_ts) {
        if part.is_empty() {
            continue;
        }
        let mut pc = Cur::new(part);
        let cell = pc.expect_next_ident("expected term cell name in attachment `(...)`")?;
        let param = if pc.eat_punct('=') {
            pc.expect_next_ident("expected parameter identifier after `=` in attachment `(...)`")?
        } else {
            cell.clone()
        };
        if !pc.eof() {
            return Err(Error::new(
                pc.span(),
                "du_t3::program!: unexpected trailing tokens in attachment term cell",
            ));
        }
        term_bindings.push(TermCellBinding { cell, param });
    }

    let where_preds = parse_where(c, |cur| cur.take_until_punct(';'));
    c.expect_punct(';', "at end of signature attachment")?;

    Ok(Attach {
        attrs,
        span,
        lifetimes,
        params,
        handle,
        zfn_path,
        zfn_args,
        sig_path,
        sig_lifetimes,
        type_bindings,
        term_bindings,
        where_preds,
    })
}

/// Parse one item of an `impl Dom { ... }` body: a `[pub] macro_rules!`, an
/// associated `zfn`, or an ordinary Rust item passed through verbatim.
fn parse_impl_item(b: &mut Cur, attrs: TokenStream) -> Result<ImplItem, Error> {
    let is_macro = b.peek_ident("macro_rules");
    let is_pub_macro = b.peek_ident("pub")
        && matches!(b.toks.get(b.pos + 1), Some(TokenTree::Ident(i)) if i == "macro_rules");
    if is_macro || is_pub_macro {
        if is_pub_macro {
            b.pos += 1;
        }
        return parse_macro(b, attrs, is_pub_macro);
    }
    if b.eat_ident("zfn") {
        return Ok(ImplItem::Zfn(parse_zfn(b, attrs)?));
    }
    for kw in ["decl", "zenum", "zstruct"] {
        if b.peek_ident(kw) {
            return Err(Error::new(
                b.span(),
                format!(
                    "du_t3::program!: `{kw}` cannot be declared inside `impl Dom {{ ... }}`; only `macro_rules!`, `zfn`, and ordinary Rust items are allowed"
                ),
            ));
        }
    }
    Ok(ImplItem::Rust(RustItem {
        attrs,
        tokens: take_rust_item(b)?,
    }))
}

/// Parse `macro_rules! name { rules }` once the keyword is in sight.
fn parse_macro(b: &mut Cur, attrs: TokenStream, is_pub: bool) -> Result<ImplItem, Error> {
    b.expect_ident("macro_rules", "to begin a macro definition")?;
    b.expect_punct('!', "after `macro_rules`")?;
    let name = b.expect_next_ident("expected the macro name")?;
    let body = b.expect_brace("expected the macro rules `{ ... }`")?;
    Ok(ImplItem::Macro(MacroDef {
        attrs,
        is_pub,
        name,
        body,
    }))
}
