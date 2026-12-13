//! Parsers for struct literals: the whole-body `Dom::AsTrait<TArgs...> {
//! items }` form (parsed speculatively) and the item list shared with inline
//! literals recognized inside expressions.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use crate::convention::names;
use crate::diagnostics::Error;
use crate::parse::cursor::Cur;
use crate::syntax::{LitItem, StructLit};
use crate::tokens::split_commas;

/// Speculatively parse a struct literal `Dom::...::AsTrait<TArgs...> { items }`;
/// rolls back the cursor when the tokens do not match that shape.
pub fn try_struct_lit(c: &mut Cur) -> Result<Option<StructLit>, Error> {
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
    let ends_astrait = segs.last().is_some_and(|i| i == names::AS_TRAIT);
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
pub fn parse_lit_items(inner: TokenStream) -> Result<Vec<LitItem>, Error> {
    let mut c = Cur::new(inner);
    let mut items = Vec::new();
    while !c.eof() {
        c.skip_attrs();
        if c.eof() {
            break;
        }
        if c.eat_ident("type") {
            let name = c.expect_next_ident("expected field name")?;
            let generics = if c.peek_punct('<') {
                let sp = c.span();
                let inner = c
                    .take_angle()
                    .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in struct literal type"))?;
                quote! { <#inner> }
            } else {
                TokenStream::new()
            };
            let mut where_clause = if c.eat_ident("where") {
                let preds = c.take_until_punct('=');
                quote! { where #preds }
            } else {
                TokenStream::new()
            };
            c.expect_punct('=', "after field name")?;
            let rhs = c.take_until_any(Some("where"), &[';']);
            if where_clause.is_empty() && c.eat_ident("where") {
                let preds = c.take_until_punct(';');
                where_clause = quote! { where #preds };
            }
            c.expect_punct(';', "after field value")?;
            items.push(LitItem::Type {
                name,
                generics,
                rhs,
                where_clause,
            });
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
