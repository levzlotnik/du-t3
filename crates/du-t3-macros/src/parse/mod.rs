//! Hand-rolled parser (no `syn`): turns `program! { ... }` tokens into the
//! surface AST with spanned error diagnostics.

mod body;
mod common;
mod cursor;
mod domain;
mod impl_block;
mod rust_fn;
mod rust_item;
mod struct_lit;
mod use_item;
mod zfn;

use proc_macro2::{TokenStream, TokenTree};
use quote::quote;

use crate::diagnostics::Error;
use crate::syntax::Item;
use cursor::Cur;

pub(crate) use struct_lit::parse_lit_items;

/// Parse a whole `program! { ... }` block into top-level surface items.
///
/// Regular Rust free functions are collected as [`Item::RustFn`]; `unsafe impl`
/// blocks are collected as [`Item::RustImpl`] with the `unsafe` keyword
/// preserved in the item's prefix token stream; everything else dispatches on
/// its leading keyword.
pub fn parse_items(ts: TokenStream) -> Result<Vec<Item>, Error> {
    let mut cur = Cur::new(ts);
    let mut items = Vec::new();
    while !cur.eof() {
        let attrs = cur.take_attrs();
        if cur.eof() {
            break;
        }
        if rust_fn::peek_is_rust_fn(&cur) {
            items.push(Item::RustFn(rust_fn::parse_rust_fn(&mut cur, attrs)?));
            continue;
        }
        if cur.eat_ident("pub") {
            let span = cur.span();
            if cur.peek_ident("extern") {
                return Err(Error::new(
                    span,
                    "du_t3::program!: `extern` declarations only register already-in-scope items for this `program!` block and cannot be `pub`",
                ));
            }
            cur.expect_ident("use", "after `pub` at top level of `program!`")?;
            items.push(Item::Use(use_item::parse_use_item(&mut cur, true)?));
        } else if cur.peek_ident("use") {
            cur.pos += 1;
            items.push(Item::Use(use_item::parse_use_item(&mut cur, false)?));
        } else if cur.peek_ident("extern") {
            cur.pos += 1;
            items.push(Item::Extern(use_item::parse_extern_item(&mut cur)?));
        } else if cur.eat_ident("zenum") {
            items.push(Item::Zenum(domain::parse_zenum(&mut cur)?));
        } else if cur.eat_ident("zstruct") {
            items.push(Item::Zstruct(domain::parse_zstruct(&mut cur)?));
        } else if cur.eat_ident("decl") {
            cur.expect_ident("zfn", "after `decl`")?;
            items.push(Item::DeclZfn(domain::parse_decl_zfn(&mut cur, attrs)?));
        } else if cur.eat_ident("zfn") {
            items.push(Item::Zfn(zfn::parse_zfn(&mut cur, attrs)?));
        } else if cur.peek_ident("unsafe")
            && matches!(cur.toks.get(cur.pos + 1), Some(TokenTree::Ident(id)) if id == "impl")
        {
            let span = cur.span();
            cur.pos += 1;
            let mut unsafed = attrs;
            unsafed.extend(quote! { unsafe });
            cur.pos += 1;
            items.push(impl_block::parse_impl_or_attach(&mut cur, span, unsafed)?);
        } else if cur.peek_ident("impl") {
            let span = cur.span();
            cur.pos += 1;
            items.push(impl_block::parse_impl_or_attach(&mut cur, span, attrs)?);
        } else {
            return Err(Error::new(
                cur.span(),
                "expected `zenum`, `zstruct`, `decl`, or `zfn`, an `impl zenum|zstruct Dom { ... }` block, a regular Rust `impl`/`unsafe impl`/`fn` item, or a `use`/`extern` declaration",
            ));
        }
    }
    Ok(items)
}
