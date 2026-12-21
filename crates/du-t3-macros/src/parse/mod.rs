//! Hand-rolled parser (no `syn`): turns `program! { ... }` tokens into the
//! surface AST with spanned error diagnostics.

mod body;
mod common;
mod cursor;
mod domain;
mod impl_block;
mod rust_item;
mod struct_lit;
mod use_item;
mod zfn;

use proc_macro2::TokenStream;

use crate::diagnostics::Error;
use crate::syntax::Item;
use cursor::Cur;

pub(crate) use struct_lit::parse_lit_items;

/// Parse a whole `program! { ... }` block into top-level surface items.
pub fn parse_items(ts: TokenStream) -> Result<Vec<Item>, Error> {
    let mut cur = Cur::new(ts);
    let mut items = Vec::new();
    while !cur.eof() {
        let attrs = cur.take_attrs();
        if cur.eof() {
            break;
        }
        if cur.eat_ident("pub") {
            let span = cur.span();
            cur.expect_ident("use", "after `pub` at top level of `program!`")?;
            items.push(Item::Use(use_item::parse_use_item(&mut cur, true, span)?));
        } else if cur.peek_ident("use") {
            let span = cur.span();
            cur.pos += 1;
            items.push(Item::Use(use_item::parse_use_item(&mut cur, false, span)?));
        } else if cur.eat_ident("zenum") {
            items.push(Item::Zenum(domain::parse_zenum(&mut cur)?));
        } else if cur.eat_ident("zstruct") {
            items.push(Item::Zstruct(domain::parse_zstruct(&mut cur)?));
        } else if cur.eat_ident("decl") {
            cur.expect_ident("zfn", "after `decl`")?;
            items.push(Item::DeclZfn(domain::parse_decl_zfn(&mut cur, attrs)?));
        } else if cur.eat_ident("zfn") {
            items.push(Item::Zfn(zfn::parse_zfn(&mut cur, attrs)?));
        } else if cur.peek_ident("impl") {
            let span = cur.span();
            cur.pos += 1;
            items.push(impl_block::parse_impl_or_attach(&mut cur, span, attrs)?);
        } else {
            return Err(Error::new(
                cur.span(),
                "expected `zenum`, `zstruct`, `decl`, or `zfn` (or an `impl Dom { ... }` block)",
            ));
        }
    }
    Ok(items)
}
