//! Angle-bracket-aware token cursor with span tracking.

use proc_macro2::{Delimiter, Ident, Punct, Spacing, Span, TokenStream, TokenTree};

use crate::diagnostics::Error;

/// A token cursor over a flat `TokenStream`.
pub struct Cur {
    /// The tokens of the stream.
    pub toks: Vec<TokenTree>,
    /// Current read index.
    pub pos: usize,
    /// Fallback span when the cursor is at EOF.
    end_span: Span,
}

impl Cur {
    /// Build a cursor over a token stream.
    pub fn new(ts: TokenStream) -> Self {
        let toks: Vec<TokenTree> = ts.into_iter().collect();
        let end_span = toks
            .last()
            .map(TokenTree::span)
            .unwrap_or_else(Span::call_site);
        Self {
            toks,
            pos: 0,
            end_span,
        }
    }

    /// Whether all tokens have been consumed.
    pub fn eof(&self) -> bool {
        self.pos >= self.toks.len()
    }

    /// Span of the current token, or the stream's end span at EOF.
    pub fn span(&self) -> Span {
        self.peek().map(TokenTree::span).unwrap_or(self.end_span)
    }

    /// Peek at the current token without advancing.
    pub fn peek(&self) -> Option<&TokenTree> {
        self.toks.get(self.pos)
    }

    /// Whether the current token is the punctuation `c`.
    pub fn peek_punct(&self, c: char) -> bool {
        matches!(self.peek(), Some(TokenTree::Punct(p)) if p.as_char() == c)
    }

    /// Whether the current token is an identifier matching `s`.
    pub fn peek_ident(&self, s: &str) -> bool {
        matches!(self.peek(), Some(TokenTree::Ident(i)) if i == s)
    }

    /// Whether the next two tokens form `::`.
    pub fn peek_double_colon(&self) -> bool {
        self.peek_punct(':')
            && self
                .toks
                .get(self.pos + 1)
                .is_some_and(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ':'))
    }

    /// Whether the current token is a `{ ... }` brace group.
    pub fn peek_brace(&self) -> bool {
        matches!(
            self.peek(),
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace
        )
    }

    /// Consume punctuation `c` if present.
    pub fn eat_punct(&mut self, c: char) -> bool {
        if self.peek_punct(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Consume identifier `s` if present.
    pub fn eat_ident(&mut self, s: &str) -> bool {
        if self.peek_ident(s) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Require and consume punctuation `c`, or return a spanned error.
    pub fn expect_punct(&mut self, c: char, ctx: &str) -> Result<(), Error> {
        if self.eat_punct(c) {
            Ok(())
        } else {
            Err(Error::new(self.span(), format!("expected `{c}` {ctx}")))
        }
    }

    /// Require and consume identifier `s`, or return a spanned error.
    pub fn expect_ident(&mut self, s: &str, ctx: &str) -> Result<(), Error> {
        if self.eat_ident(s) {
            Ok(())
        } else {
            Err(Error::new(self.span(), format!("expected `{s}` {ctx}")))
        }
    }

    /// Consume the next identifier, if any.
    pub fn next_ident(&mut self) -> Option<Ident> {
        match self.peek() {
            Some(TokenTree::Ident(i)) => {
                let i = i.clone();
                self.pos += 1;
                Some(i)
            }
            _ => None,
        }
    }

    /// Require and consume the next identifier, or return a spanned error.
    pub fn expect_next_ident(&mut self, msg: &str) -> Result<Ident, Error> {
        self.next_ident().ok_or_else(|| Error::new(self.span(), msg))
    }

    /// Consume the next `{ ... }` brace group and return its inner stream.
    pub fn next_brace(&mut self) -> Option<TokenStream> {
        match self.peek() {
            Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => {
                let s = g.stream();
                self.pos += 1;
                Some(s)
            }
            _ => None,
        }
    }

    /// Require and consume a `{ ... }` brace group, or return a spanned error.
    pub fn expect_brace(&mut self, msg: &str) -> Result<TokenStream, Error> {
        self.next_brace().ok_or_else(|| Error::new(self.span(), msg))
    }

    /// Skip zero or more outer attributes (`#[...]`, including `///` doc
    /// comments).
    pub fn skip_attrs(&mut self) {
        while self.peek_punct('#')
            && matches!(
                self.toks.get(self.pos + 1),
                Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket
            )
        {
            self.pos += 2;
        }
    }

    /// Collect tokens until top-level punctuation `c` (not consumed), tracking
    /// angle-bracket depth so nested `<...>` commas/colons do not stop the
    /// scan.
    pub fn take_until_punct(&mut self, c: char) -> TokenStream {
        let mut out = Vec::new();
        let mut depth: usize = 0;
        loop {
            match self.peek() {
                None => break,
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    depth += 1;
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
                Some(TokenTree::Punct(p)) if p.as_char() == '>' && depth > 0 => {
                    depth -= 1;
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
                Some(TokenTree::Punct(p)) if p.as_char() == c && depth == 0 => break,
                Some(_) => {
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
            }
        }
        out.into_iter().collect()
    }

    /// Collect tokens until top-level identifier `kw` (not consumed), tracking
    /// angle-bracket depth so `as` inside `<I as Trait>::Field` does not stop
    /// the scan.
    pub fn take_until_ident(&mut self, kw: &str) -> TokenStream {
        let mut out = Vec::new();
        let mut depth: usize = 0;
        loop {
            match self.peek() {
                None => break,
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    depth += 1;
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
                Some(TokenTree::Punct(p)) if p.as_char() == '>' && depth > 0 => {
                    depth -= 1;
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
                Some(TokenTree::Ident(i)) if i == kw && depth == 0 => break,
                Some(_) => {
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
            }
        }
        out.into_iter().collect()
    }

    /// Collect tokens until the next top-level `{ ... }` brace group (not
    /// consumed).
    pub fn take_until_brace(&mut self) -> TokenStream {
        let mut out = Vec::new();
        loop {
            match self.peek() {
                None => break,
                Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace => break,
                Some(_) => {
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
            }
        }
        out.into_iter().collect()
    }

    /// Collect all remaining tokens.
    pub fn take_rest(&mut self) -> TokenStream {
        let out: Vec<TokenTree> = self.toks[self.pos..].to_vec();
        self.pos = self.toks.len();
        out.into_iter().collect()
    }

    /// Consume a balanced `<...>` span (current token must be `<`) and return
    /// its inner tokens without the outer angle brackets.
    pub fn take_angle(&mut self) -> Option<TokenStream> {
        if !self.eat_punct('<') {
            return None;
        }
        let mut out = Vec::new();
        let mut depth = 1usize;
        loop {
            match self.peek() {
                None => return None,
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    depth += 1;
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
                Some(TokenTree::Punct(p)) if p.as_char() == '>' => {
                    let sp = p.span();
                    depth -= 1;
                    self.pos += 1;
                    if depth == 0 {
                        break;
                    }
                    let mut alone = Punct::new('>', Spacing::Alone);
                    alone.set_span(sp);
                    out.push(TokenTree::Punct(alone));
                }
                Some(_) => {
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
            }
        }
        Some(out.into_iter().collect())
    }
}

/// Split a token stream at its top-level commas (angle-bracket-depth aware).
pub fn split_commas(ts: &TokenStream) -> Vec<TokenStream> {
    let mut parts = Vec::new();
    let mut cur: Vec<TokenTree> = Vec::new();
    let mut depth = 0usize;
    for t in ts.clone() {
        match &t {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                depth += 1;
                cur.push(t);
            }
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => {
                depth -= 1;
                cur.push(t);
            }
            TokenTree::Punct(p) if p.as_char() == ',' && depth == 0 => {
                parts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(t),
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
        .into_iter()
        .map(|p| p.into_iter().collect())
        .collect()
}

/// Parse a `::`-separated identifier path of one or more segments.
pub fn parse_path(cur: &mut Cur, msg: &str) -> Result<Vec<Ident>, Error> {
    let mut segs = vec![cur.expect_next_ident(msg)?];
    while cur.peek_double_colon() {
        cur.pos += 2;
        segs.push(cur.expect_next_ident("expected path segment after `::`")?);
    }
    Ok(segs)
}
