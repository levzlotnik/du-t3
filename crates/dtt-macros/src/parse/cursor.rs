//! `Cursor` — a cursor over a `proc_macro2::TokenStream`: peek/expect/eat
//! helpers with span capture (every syntax node reports at its surface span).

use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};

use crate::diagnostics::{Error, ErrorKind, ParseErrorKind, Spanned};

pub struct Cursor {
    tokens: Vec<TokenTree>,
    pos: usize,
    /// The span of the last consumed token — the error span at a production's
    /// end (`next_span` falls back to it at the cursor's end).
    last_span: Span,
}

impl Cursor {
    pub fn new(stream: TokenStream) -> Self {
        Cursor {
            tokens: stream.into_iter().collect(),
            pos: 0,
            last_span: Span::call_site(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    fn peek_tt(&self, ahead: usize) -> Option<&TokenTree> {
        self.tokens.get(self.pos + ahead)
    }

    fn tt_is_ident(tt: Option<&TokenTree>, kw: &str) -> bool {
        matches!(tt, Some(TokenTree::Ident(id)) if id.to_string() == kw)
    }

    fn tt_is_punct(tt: Option<&TokenTree>, ch: char) -> bool {
        matches!(tt, Some(TokenTree::Punct(p)) if p.as_char() == ch)
    }

    pub fn peek_keyword(&self, kw: &str) -> bool {
        Self::tt_is_ident(self.peek_tt(0), kw)
    }

    pub fn peek_keyword_at(&self, ahead: usize, kw: &str) -> bool {
        Self::tt_is_ident(self.peek_tt(ahead), kw)
    }

    pub fn peek_punct(&self, ch: char) -> bool {
        Self::tt_is_punct(self.peek_tt(0), ch)
    }

    pub fn peek_punct_at(&self, ahead: usize, ch: char) -> bool {
        Self::tt_is_punct(self.peek_tt(ahead), ch)
    }

    pub fn peek_ident(&self, ahead: usize) -> Option<Ident> {
        match self.peek_tt(ahead) {
            Some(TokenTree::Ident(id)) => Some(id.clone()),
            _ => None,
        }
    }

    /// The span of the next token (the offending-token span for errors);
    /// at the cursor's end, the span of the last consumed token.
    pub fn next_span(&self) -> Span {
        match self.peek_tt(0) {
            Some(tt) => tt.span(),
            None => self.last_span,
        }
    }

    pub fn last_span(&self) -> Span {
        self.last_span
    }

    fn bump(&mut self) -> Option<&TokenTree> {
        let tt = self.tokens.get(self.pos);
        if let Some(tt) = tt {
            self.last_span = tt.span();
            self.pos += 1;
        }
        tt
    }

    pub fn eat_keyword(&mut self, kw: &str) -> Option<Span> {
        if self.peek_keyword(kw) {
            self.bump();
            Some(self.last_span)
        } else {
            None
        }
    }

    pub fn expect_keyword(&mut self, kw: &'static str) -> Result<Span, Error> {
        match self.eat_keyword(kw) {
            Some(span) => Ok(span),
            None => Err(self.error(ParseErrorKind::ExpectedKeyword { kw })),
        }
    }

    pub fn eat_punct(&mut self, ch: char) -> Option<Span> {
        if self.peek_punct(ch) {
            self.bump();
            Some(self.last_span)
        } else {
            None
        }
    }

    pub fn expect_punct(&mut self, ch: char) -> Result<Span, Error> {
        match self.eat_punct(ch) {
            Some(span) => Ok(span),
            None => Err(self.error(ParseErrorKind::ExpectedPunct { ch })),
        }
    }

    pub fn expect_ident(&mut self) -> Result<Ident, Error> {
        match self.peek_ident(0) {
            Some(id) => {
                self.bump();
                Ok(id)
            }
            None => Err(self.error(ParseErrorKind::ExpectedIdent)),
        }
    }

    pub fn peek_group(&self, delim: Delimiter) -> bool {
        matches!(self.peek_tt(0), Some(TokenTree::Group(g)) if g.delimiter() == delim)
    }

    pub fn expect_group(&mut self, delim: Delimiter) -> Result<Group, Error> {
        if self.peek_group(delim) {
            match self.bump() {
                Some(TokenTree::Group(g)) => return Ok(g.clone()),
                _ => unreachable!("peek_group guarantees a group"),
            }
        }
        Err(self.error(ParseErrorKind::ExpectedGroup {
            delim: delim_char(delim),
        }))
    }

    /// A spanned parse error at the cursor's current position.
    pub fn error(&self, kind: ParseErrorKind) -> Error {
        Spanned {
            inner: ErrorKind::Parse(kind),
            span: self.next_span(),
        }
    }
}

fn delim_char(delim: Delimiter) -> char {
    match delim {
        Delimiter::Brace => '{',
        Delimiter::Parenthesis => '(',
        Delimiter::Bracket => '[',
        Delimiter::None => ' ',
    }
}

/// `id == kw` — the token comparison behind every keyword/segment dispatch.
pub fn ident_is(id: &Ident, kw: &str) -> bool {
    id.to_string() == kw
}

/// Join two spans (best effort — falls back to the start when unjoinable).
pub fn join(start: Span, end: Span) -> Span {
    start.join(end).unwrap_or(start)
}
