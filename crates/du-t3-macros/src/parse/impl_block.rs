//! Parser for module-attached `impl Dom { ... }` blocks and their items.

use proc_macro2::{Span, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::common::parse_generics;
use crate::parse::cursor::Cur;
use crate::parse::rust_item::take_rust_item;
use crate::parse::zfn::parse_zfn;
use crate::syntax::{ImplBlock, ImplItem, MacroDef, RustItem};
use crate::tokens::split_commas;

/// Parse one `impl [<Params...>] Dom [<Args...>] { items }` block. The target
/// is a bare identifier optionally followed by `<...>` domain arguments; the
/// match against a `zenum` / `zstruct` declared in the same block happens at
/// emission time.
pub fn parse_impl_block(c: &mut Cur, span: Span) -> Result<ImplBlock, Error> {
    let (lifetimes, params) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        (Vec::new(), Vec::new())
    };
    let target = c.expect_next_ident("expected the `impl` target domain name")?;
    let target_args = if c.peek_punct('<') {
        let sp = c.span();
        let inner = c.take_angle().ok_or_else(|| {
            Error::new(sp, "unbalanced `<...>` after the `impl` target domain name")
        })?;
        split_commas(&inner)
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    let body = c.expect_brace("expected the `impl Dom { ... }` body")?;
    let mut b = Cur::new(body);
    let mut items = Vec::new();
    while !b.eof() {
        let attrs = b.take_attrs();
        if b.eof() {
            break;
        }
        items.push(parse_impl_item(&mut b, attrs)?);
    }
    Ok(ImplBlock {
        span,
        lifetimes,
        params,
        target,
        target_args,
        items,
    })
}

/// Parse one item of an `impl Dom { ... }` body: a `[pub] macro_rules!`, an
/// associated `zfn` / `zfn as Sig`, or an ordinary Rust item passed through
/// verbatim. Leading attributes are carried onto the emitted item.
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
