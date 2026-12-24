//! Detect and parse a regular Rust free function directly inside a
//! `du_t3::program!` block. A function item is any top-level item whose first
//! non-attribute tokens are an optional visibility qualifier and function
//! modifiers (`default`, `unsafe`, `async`, `const`, `extern "ABI"`) followed
//! by the `fn` keyword.

use proc_macro2::{Delimiter, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::Cur;
use crate::syntax::RustFn;

/// Whether the item at `cur.pos` (after any attributes have been taken) is a
/// regular Rust free function: an optional `pub [..]` visibility, then any of
/// `default` / `unsafe` / `async` / `const` / `extern ["ABI"]`, then the `fn`
/// keyword. The cursor is left untouched.
pub fn peek_is_rust_fn(cur: &Cur) -> bool {
    let mut i = cur.pos;
    let tok = |j: usize| cur.toks.get(j);
    if matches!(tok(i), Some(TokenTree::Ident(id)) if id == "pub") {
        i += 1;
        if matches!(tok(i), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
        {
            i += 1;
        }
    }
    loop {
        match tok(i) {
            Some(TokenTree::Ident(id))
                if matches!(id.to_string().as_str(), "default" | "unsafe" | "async" | "const") =>
            {
                i += 1;
            }
            Some(TokenTree::Ident(id)) if id == "extern" => {
                i += 1;
                if matches!(tok(i), Some(TokenTree::Literal(_))) {
                    i += 1;
                }
            }
            _ => break,
        }
    }
    matches!(tok(i), Some(TokenTree::Ident(id)) if id == "fn")
}

/// Parse a regular Rust free function at `cur.pos` (already known to be one by
/// [`peek_is_rust_fn`]), collecting its header up to the `{ ... }` body.
pub fn parse_rust_fn(cur: &mut Cur, attrs: TokenStream) -> Result<RustFn, Error> {
    let span = cur.span();
    let header = cur.take_until_brace();
    let body = cur.expect_brace("expected the `fn ... { ... }` body")?;
    Ok(RustFn {
        span,
        attrs,
        header,
        body,
    })
}
