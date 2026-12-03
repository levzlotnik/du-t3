//! Hand-rolled parser (no `syn`): turns `program! { ... }` tokens into the
//! surface AST with spanned error diagnostics.

pub mod cursor;
mod domain;
mod zfn;

use proc_macro2::TokenStream;

use crate::diagnostics::Error;
use crate::syntax::Item;
use cursor::Cur;

pub use cursor::split_commas;
pub(crate) use zfn::parse_lit_items;

/// Parse a whole `program! { ... }` block into top-level surface items.
pub fn parse_items(ts: TokenStream) -> Result<Vec<Item>, Error> {
    let mut cur = Cur::new(ts);
    let mut items = Vec::new();
    while !cur.eof() {
        cur.skip_attrs();
        if cur.eof() {
            break;
        }
        if cur.eat_ident("zenum") {
            items.push(Item::Zenum(domain::parse_zenum(&mut cur)?));
        } else if cur.eat_ident("zstruct") {
            items.push(Item::Zstruct(domain::parse_zstruct(&mut cur)?));
        } else if cur.eat_ident("decl") {
            cur.expect_ident("zfn", "after `decl`")?;
            items.push(Item::DeclZfn(domain::parse_decl_zfn(&mut cur)?));
        } else if cur.eat_ident("zfn") {
            items.push(Item::Zfn(zfn::parse_zfn(&mut cur)?));
        } else {
            return Err(Error::new(
                cur.span(),
                "expected `zenum`, `zstruct`, `decl`, or `zfn`",
            ));
        }
    }
    Ok(items)
}
