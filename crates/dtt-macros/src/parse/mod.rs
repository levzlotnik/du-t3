//! PHASE 1b — TokenStream → syntax. Textbook recursive descent: one function
//! per production in dtt_design.md's BNF, spans captured per node.

pub mod bound;
pub mod cursor;
pub mod decl_zfn;
pub mod expr;
pub mod proof;
pub mod zenum;
pub mod zfn;
pub mod zstruct;

pub use cursor::Cursor;

use crate::diagnostics::{Error, ParseErrorKind};
use crate::syntax::zfn::ZfnBody;
use crate::syntax::{DttBlock, Node};

/// `dtt_block ::= "{" node* "}"` — the braces are the proc-macro input; the
/// cursor holds the block's contents.
pub fn parse_dtt_block(cur: &mut Cursor) -> Result<DttBlock, Error> {
    let mut nodes = Vec::new();
    while !cur.is_empty() {
        nodes.push(parse_node(cur)?);
    }
    let span = match (nodes.first(), nodes.last()) {
        (Some(first), Some(last)) => {
            cursor::join(first.span(), last.span())
        }
        _ => proc_macro2::Span::call_site(),
    };
    Ok(DttBlock { nodes, span })
}

/// `node ::= zenum | zstruct | decl zfn | zfn | theorem | proof`
fn parse_node(cur: &mut Cursor) -> Result<Node, Error> {
    if cur.peek_keyword("zenum") {
        Ok(Node::Zenum(zenum::parse(cur)?))
    } else if cur.peek_keyword("zstruct") {
        Ok(Node::Zstruct(zstruct::parse(cur)?))
    } else if cur.peek_keyword("decl") {
        Ok(Node::DeclZfn(decl_zfn::parse(cur)?))
    } else if cur.peek_keyword("zfn") {
        Ok(Node::Zfn(zfn::parse(cur)?))
    } else if cur.peek_keyword("theorem") {
        Ok(Node::Theorem(proof::parse_theorem(cur)?))
    } else if cur.peek_keyword("proof") {
        Ok(Node::Proof(proof::parse_proof(cur)?))
    } else {
        Err(cur.error(ParseErrorKind::ExpectedNode))
    }
}

/// `body_item ::= match | congr | expr` — the shared arm-rhs / zfn-body /
/// proof-body item production.
pub fn parse_body_item(cur: &mut Cursor) -> Result<ZfnBody, Error> {
    if is_congr_ahead(cur) {
        Ok(ZfnBody::Tactic(zfn::parse_congr(cur)?))
    } else if cur.peek_keyword("match") {
        Ok(ZfnBody::Match(zfn::parse_match(cur)?))
    } else {
        Ok(ZfnBody::Expr(expr::parse_expr(cur)?))
    }
}

/// `Eq ::` `congr` `!` lookahead — a tactic head, never an expr.
pub fn is_congr_ahead(cur: &Cursor) -> bool {
    cur.peek_keyword("Eq")
        && cur.peek_punct_at(1, ':')
        && cur.peek_punct_at(2, ':')
        && cur.peek_keyword_at(3, "congr")
        && cur.peek_punct_at(4, '!')
}

/// A comma-separated list ending at the cursor's end (inside a group):
/// `item ("," item)* ","?`
pub fn comma_list_until_end<T>(
    cur: &mut Cursor,
    mut item: impl FnMut(&mut Cursor) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    let mut items = Vec::new();
    if cur.is_empty() {
        return Ok(items);
    }
    loop {
        items.push(item(cur)?);
        if cur.eat_punct(',').is_none() {
            return Ok(items);
        }
        if cur.is_empty() {
            return Ok(items); // trailing comma
        }
    }
}

/// A comma-separated list inside `<…>`: `item ("," item)* ","?` — the caller
/// consumes the terminating punct.
pub fn comma_list_until_punct<T>(
    cur: &mut Cursor,
    terminator: char,
    mut item: impl FnMut(&mut Cursor) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    let mut items = Vec::new();
    if cur.peek_punct(terminator) {
        return Ok(items); // empty list
    }
    loop {
        items.push(item(cur)?);
        if cur.eat_punct(',').is_none() {
            return Ok(items);
        }
        if cur.peek_punct(terminator) {
            return Ok(items); // trailing comma
        }
    }
}

/// The production ended but tokens remain.
pub fn expect_end(cur: &mut Cursor) -> Result<(), Error> {
    if cur.is_empty() {
        Ok(())
    } else {
        Err(cur.error(ParseErrorKind::TrailingTokens))
    }
}
