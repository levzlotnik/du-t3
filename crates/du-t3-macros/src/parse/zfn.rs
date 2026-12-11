//! Parser for standalone clause-functions (`zfn`): header, optional trailing
//! `where` clause, leading `use` items, and the body form. Old `zfn as Sig`
//! syntax is rejected with a spanned diagnostic pointing to ad-hoc
//! `impl ... as Sig` attachments.

use proc_macro2::TokenStream;

use crate::diagnostics::Error;
use crate::parse::body::parse_body_form;
use crate::parse::common::{parse_generics_with, parse_where};
use crate::parse::cursor::Cur;
use crate::syntax::Zfn;

/// Parse one standalone `zfn` item, with an optional trailing `where` clause
/// between the result type and the body.
pub fn parse_zfn(c: &mut Cur, attrs: TokenStream) -> Result<Zfn, Error> {
    if c.peek_ident("as") {
        return Err(Error::new(
            c.span(),
            "du_t3::program!: `zfn as Sig` has been removed; declare a standalone `zfn` and attach it with `impl<...> [Name =] Zfn<...> as Sig<TypeCell = Expr>(TermCell, ...) [where ...];`",
        ));
    }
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
        args,
        ret,
        where_preds,
        uses,
        body,
    })
}
