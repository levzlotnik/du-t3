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

    /// Collect zero or more outer attributes (`#[...]`, including `///` doc
    /// comments) instead of skipping them.
    pub fn take_attrs(&mut self) -> TokenStream {
        let mut out: Vec<TokenTree> = Vec::new();
        while self.peek_punct('#')
            && matches!(
                self.toks.get(self.pos + 1),
                Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket
            )
        {
            out.push(self.toks[self.pos].clone());
            out.push(self.toks[self.pos + 1].clone());
            self.pos += 2;
        }
        out.into_iter().collect()
    }

    /// Whether the pass-through Rust item starting at the cursor ends at `;`
    /// only (`const`, `static`, and `type` items) rather than at a `{ ... }`
    /// body: a brace in their initializer or type is an opaque group, never
    /// the item's body. Visibility qualifiers and leading modifiers (`pub`,
    /// `unsafe`, `extern`, `async`) are skipped first; a `const fn` is a
    /// function and keeps a brace body.
    fn rust_item_ends_with_semi(&self) -> bool {
        let mut i = self.pos;
        let tok = |i: usize| self.toks.get(i);
        if matches!(tok(i), Some(TokenTree::Ident(id)) if id == "pub") {
            i += 1;
            if matches!(tok(i), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
            {
                i += 1;
            }
        }
        loop {
            match tok(i) {
                Some(TokenTree::Ident(id)) if matches!(id.to_string().as_str(), "unsafe" | "async") => {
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
        match tok(i) {
            Some(TokenTree::Ident(id)) if id == "const" => {
                !matches!(tok(i + 1), Some(TokenTree::Ident(next)) if next == "fn")
            }
            Some(TokenTree::Ident(id)) => matches!(id.to_string().as_str(), "static" | "type"),
            _ => false,
        }
    }

    /// Collect a pass-through Rust item: every token up to the first
    /// top-level `;` or the first top-level `{ ... }` brace group (whichever
    /// comes first), including that terminator as the item's body or `;`.
    ///
    /// A `const`, `static`, or `type` item always ends at `;`, so a brace
    /// initializer (`const X: u32 = { 1 };`) never truncates it. Angle-bracket
    /// depth is tracked so a `;` or brace inside `<...>` never ends the scan,
    /// but a `<` that is really the less-than or shift operator of a const
    /// expression (`pub const MASK: u32 = 1 << 4;`) never opens a level, so
    /// the terminating `;` is not skipped either.
    pub fn take_rust_item(&mut self) -> Result<TokenStream, Error> {
        let semi_only = self.rust_item_ends_with_semi();
        let mut out: Vec<TokenTree> = Vec::new();
        let mut depth: usize = 0;
        loop {
            match self.peek() {
                None => break,
                Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                    let run = self.lt_run_len();
                    let bracket = if run == 2 {
                        matches!(out.last(), Some(TokenTree::Punct(p)) if p.as_char() == ':')
                    } else {
                        !lt_is_operator(out.last(), self.toks.get(self.pos + 1))
                    };
                    if bracket {
                        depth += run;
                    }
                    out.extend(self.toks[self.pos..self.pos + run].iter().cloned());
                    self.pos += run;
                }
                Some(TokenTree::Punct(p)) if p.as_char() == '>' && depth > 0 => {
                    depth -= 1;
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
                Some(t) if depth == 0 && rust_item_terminator(t, semi_only) => {
                    out.push(t.clone());
                    self.pos += 1;
                    return Ok(out.into_iter().collect());
                }
                Some(_) => {
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
            }
        }
        Err(Error::new(
            self.span(),
            "expected `;` or a `{ ... }` body to end the item",
        ))
    }

    /// Length (1 or 2) of the run of adjacent `<` punctuation at the cursor:
    /// a lone `<`, or a joint `<<` (the shift operator, or two nested opening
    /// brackets directly after a path separator, as in `Foo::<<A as B>::C>`).
    fn lt_run_len(&self) -> usize {
        match (self.peek(), self.toks.get(self.pos + 1)) {
            (Some(TokenTree::Punct(p)), Some(TokenTree::Punct(q)))
                if p.as_char() == '<'
                    && p.spacing() == Spacing::Joint
                    && q.as_char() == '<' =>
            {
                2
            }
            _ => 1,
        }
    }

    /// Collect tokens until a top-level token satisfying `stop` (not
    /// consumed), tracking angle-bracket depth so nested `<...>` tokens never
    /// stop the scan.
    fn take_until(&mut self, stop: impl Fn(&TokenTree) -> bool) -> TokenStream {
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
                Some(t) if depth == 0 && stop(t) => break,
                Some(_) => {
                    out.push(self.toks[self.pos].clone());
                    self.pos += 1;
                }
            }
        }
        out.into_iter().collect()
    }

    /// Collect tokens until top-level punctuation `c` (not consumed), tracking
    /// angle-bracket depth so nested `<...>` commas/colons do not stop the
    /// scan.
    pub fn take_until_punct(&mut self, c: char) -> TokenStream {
        self.take_until(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == c))
    }

    /// Collect tokens until top-level identifier `kw` or punctuation `c`
    /// (neither consumed), tracking angle-bracket depth.
    pub fn take_until_ident_or_punct(&mut self, kw: &str, c: char) -> TokenStream {
        self.take_until(|t| match t {
            TokenTree::Ident(i) => i == kw,
            TokenTree::Punct(p) => p.as_char() == c,
            _ => false,
        })
    }

    /// Collect tokens until the next top-level `{ ... }` brace group or
    /// top-level identifier `kw` (neither consumed).
    pub fn take_until_brace_or_ident(&mut self, kw: &str) -> TokenStream {
        self.take_until(|t| match t {
            TokenTree::Group(g) => g.delimiter() == Delimiter::Brace,
            TokenTree::Ident(i) => i == kw,
            _ => false,
        })
    }

    /// Collect tokens until the next top-level `{ ... }` brace group (not
    /// consumed).
    pub fn take_until_brace(&mut self) -> TokenStream {
        self.take_until(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace))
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

/// Whether `t` ends a pass-through Rust item: the `;` terminator, or — unless
/// the item is `const`, `static`, or `type` (`semi_only`) — a `{ ... }` body.
fn rust_item_terminator(t: &TokenTree, semi_only: bool) -> bool {
    match t {
        TokenTree::Punct(p) => p.as_char() == ';',
        TokenTree::Group(g) => !semi_only && g.delimiter() == Delimiter::Brace,
        _ => false,
    }
}

/// Keywords that introduce a generic argument list, so a `<` directly after
/// one always opens a bracket (`fn<`, `impl<`, `trait<`, `type<`, ...).
const GENERIC_KEYWORDS: [&str; 8] = ["fn", "impl", "trait", "type", "struct", "enum", "union", "for"];

/// Whether a `<` following `prev` and preceding `next` is the less-than or
/// shift operator rather than an opening angle bracket. After a literal
/// (`1 << 4`), a delimited group (`(a) < b`), or any operator punctuation it
/// is an operator; after `::` or a single `:` it is a turbofish or a
/// qualified path; after a path segment it is a bracket unless the next token
/// shows a comparison in progress (`N < 4`, `N <= 4`).
fn lt_is_operator(prev: Option<&TokenTree>, next: Option<&TokenTree>) -> bool {
    match prev {
        None => false,
        Some(TokenTree::Literal(_)) | Some(TokenTree::Group(_)) => true,
        Some(TokenTree::Punct(p)) => p.as_char() != ':',
        Some(TokenTree::Ident(id)) => {
            let introduces_generics =
                GENERIC_KEYWORDS.contains(&id.to_string().as_str());
            !introduces_generics
                && (matches!(next, Some(TokenTree::Literal(_)))
                    || matches!(next, Some(TokenTree::Punct(p)) if p.as_char() == '='))
        }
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
