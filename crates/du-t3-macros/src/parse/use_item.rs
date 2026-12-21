//! Parser for kind-tagged `[pub] use zfn|ctor|zenum|zstruct|(decl zfn) <tree>;`
//! imports inside `program!`.

use proc_macro2::{Delimiter, Ident, Span, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::Cur;
use crate::syntax::{UseItem, UseKind, UseLeaf};

/// Parse one `[pub] use <kind> <tree>;` item after `pub` (if any) and `use` have
/// been consumed.
pub fn parse_use_item(cur: &mut Cur, is_pub: bool, span: Span) -> Result<UseItem, Error> {
    let kind = if cur.eat_ident("zfn") {
        UseKind::Zfn
    } else if cur.eat_ident("ctor") {
        UseKind::Ctor
    } else if cur.eat_ident("zenum") {
        UseKind::Zenum
    } else if cur.eat_ident("zstruct") {
        UseKind::Zstruct
    } else if cur.eat_ident("decl") {
        cur.expect_ident("zfn", "after `use decl`")?;
        UseKind::DeclZfn
    } else {
        return Err(Error::new(
            cur.span(),
            "expected kind tag (`zfn`, `ctor`, `zenum`, `zstruct`, or `decl zfn`) after `use`",
        ));
    };

    let leading_colon = if cur.peek_double_colon() {
        cur.pos += 2;
        true
    } else {
        false
    };

    let mut leaves = Vec::new();
    parse_use_tree(cur, leading_colon, &[], &mut leaves)?;
    cur.expect_punct(';', "after `use` item")?;

    Ok(UseItem {
        is_pub,
        kind,
        leaves,
        span,
    })
}

/// Recursively parse a Rust `use` tree into flattened `UseLeaf` entries.
fn parse_use_tree(
    cur: &mut Cur,
    leading_colon: bool,
    base_prefix: &[Ident],
    out: &mut Vec<UseLeaf>,
) -> Result<(), Error> {
    if let Some(TokenTree::Group(g)) = cur.peek() {
        if g.delimiter() == Delimiter::Brace {
            let inner = g.stream();
            cur.pos += 1;
            let mut inner_cur = Cur::new(inner);
            while !inner_cur.eof() {
                parse_use_tree(&mut inner_cur, leading_colon, base_prefix, out)?;
                if !inner_cur.eat_punct(',') {
                    break;
                }
            }
            if !inner_cur.eof() {
                return Err(Error::new(
                    inner_cur.span(),
                    "unexpected tokens inside `use` group",
                ));
            }
            return Ok(());
        }
    }

    let mut segs: Vec<Ident> = base_prefix.to_vec();
    let first = cur
        .next_ident()
        .ok_or_else(|| Error::new(cur.span(), "expected path identifier in `use` item"))?;
    segs.push(first);

    while cur.peek_double_colon() {
        cur.pos += 2;
        if cur.peek_brace() {
            return parse_use_tree(cur, leading_colon, &segs, out);
        }
        let next = cur
            .next_ident()
            .ok_or_else(|| Error::new(cur.span(), "expected identifier or `{...}` after `::`"))?;
        segs.push(next);
    }

    let alias = if cur.eat_ident("as") {
        let a = cur
            .next_ident()
            .ok_or_else(|| Error::new(cur.span(), "expected alias identifier after `as`"))?;
        Some(a)
    } else {
        None
    };

    let name = segs
        .pop()
        .ok_or_else(|| Error::new(cur.span(), "empty path in `use` item"))?;
    out.push(UseLeaf {
        leading_colon,
        prefix: segs,
        name,
        alias,
    });
    Ok(())
}
