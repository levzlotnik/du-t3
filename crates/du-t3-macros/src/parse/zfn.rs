//! Parser for clause-functions (`zfn` and `zfn as Sig`): header, optional
//! trailing `where` clause, leading `use` items, and the body form.

use proc_macro2::TokenStream;

use crate::diagnostics::Error;
use crate::parse::body::parse_body_form;
use crate::parse::common::{parse_generics_with, parse_path, parse_where};
use crate::parse::cursor::Cur;
use crate::syntax::{SigRef, Zfn};
use crate::tokens::split_commas;

/// Parse one `zfn` or `zfn as Sig[<Args...>]` item, with an optional trailing
/// `where` clause between the result type and the body. `attrs` carries the
/// leading attributes (doc comments included) already collected by the caller.
pub fn parse_zfn(c: &mut Cur, attrs: TokenStream) -> Result<Zfn, Error> {
    let sig = if c.eat_ident("as") {
        let path = parse_path(c, "expected signature path after `as`")?;
        let args = if c.peek_punct('<') {
            let sp = c.span();
            let inner = c
                .take_angle()
                .ok_or_else(|| Error::new(sp, "unbalanced `<...>` in signature arguments"))?;
            split_commas(&inner)
        } else {
            Vec::new()
        };
        Some(SigRef { path, args })
    } else {
        None
    };
    let name = c.expect_next_ident("expected zfn name")?;
    if !c.peek_punct('<') {
        return Err(Error::new(c.span(), "zfn requires an argument telescope"));
    }
    let (lifetimes, args) = parse_generics_with(c, true)?;
    c.expect_punct(':', "before zfn result type")?;
    let ret = c.take_until_brace_or_ident("where");
    let where_preds = parse_where(c, |c| c.take_until_brace());
    if ret.is_empty() {
        return Err(Error::new(c.span(), "expected result type before the body"));
    }
    let body_ts = c.expect_brace("expected zfn body")?;
    let mut b = Cur::new(body_ts);
    let mut uses = Vec::new();
    while b.peek_ident("use") {
        b.pos += 1;
        let inner = b.take_until_punct(';');
        b.expect_punct(';', "after `use` item")?;
        uses.push(inner);
    }
    let body = parse_body_form(&mut b, false)?;
    if !b.eof() {
        return Err(Error::new(b.span(), "trailing tokens after zfn body"));
    }
    Ok(Zfn {
        attrs,
        name,
        lifetimes,
        sig,
        args,
        ret,
        where_preds,
        uses,
        body,
    })
}
