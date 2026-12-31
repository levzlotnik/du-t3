//! Shared token primitives: comma- and angle-aware splitting, path and angle
//! scanning, stream equality, and the recursive group-preserving walkers that
//! the parser, analyzer, and emitter all build on. This module carries no DTT
//! knowledge: it only knows how `proc_macro2` token trees are shaped.

use proc_macro2::{Delimiter, Group, Ident, Punct, Spacing, Span, TokenStream, TokenTree};
use quote::quote;

/// Apply a head path to argument tokens: `Head` when empty, else
/// `Head<Args...>`.
pub fn app(head: TokenStream, args: &[TokenStream]) -> TokenStream {
    if args.is_empty() {
        head
    } else {
        quote! { #head<#(#args),*> }
    }
}

/// Render a `::`-separated path from identifier segments.
pub fn path_ts(segs: &[Ident]) -> TokenStream {
    let mut out: Vec<TokenTree> = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        if i > 0 {
            out.push(TokenTree::Punct(Punct::new(':', Spacing::Joint)));
            out.push(TokenTree::Punct(Punct::new(':', Spacing::Alone)));
        }
        out.push(TokenTree::Ident(s.clone()));
    }
    out.into_iter().collect()
}

/// Whether `ts` is exactly one lifetime token (`'a`, `'static`).
pub fn is_lifetime(ts: &TokenStream) -> bool {
    let mut iter = ts.clone().into_iter();
    matches!(iter.next(), Some(TokenTree::Punct(p)) if p.as_char() == '\'')
        && matches!(iter.next(), Some(TokenTree::Ident(_)))
        && iter.next().is_none()
}

/// Extract the single identifier if `ts` consists of exactly one `Ident`.
pub fn single_ident(ts: &TokenStream) -> Option<Ident> {
    let mut iter = ts.clone().into_iter();
    let first = iter.next()?;
    if iter.next().is_some() {
        return None;
    }
    match first {
        TokenTree::Ident(id) => Some(id),
        _ => None,
    }
}

/// The span of the first token of `ts`, if any.
pub fn first_span(ts: &TokenStream) -> Option<Span> {
    ts.clone().into_iter().next().map(|t| t.span())
}

/// Whether two token streams consist of the same tokens. Punctuation is
/// compared by character only: a run such as `>>` may arrive as one joint
/// pair or as separate tokens depending on how it was written, so the string
/// form of a stream is not a reliable equality test.
pub fn same_tokens(a: &TokenStream, b: &TokenStream) -> bool {
    let mut left: Vec<TokenTree> = a.clone().into_iter().collect();
    let mut right: Vec<TokenTree> = b.clone().into_iter().collect();
    loop {
        match (left.pop(), right.pop()) {
            (None, None) => return true,
            (Some(x), Some(y)) => {
                let equal = match (&x, &y) {
                    (TokenTree::Punct(p), TokenTree::Punct(q)) => p.as_char() == q.as_char(),
                    (TokenTree::Ident(i), TokenTree::Ident(j)) => i.to_string() == j.to_string(),
                    (TokenTree::Literal(i), TokenTree::Literal(j)) => {
                        i.to_string() == j.to_string()
                    }
                    (TokenTree::Group(g), TokenTree::Group(h)) => {
                        g.delimiter() == h.delimiter() && same_tokens(&g.stream(), &h.stream())
                    }
                    _ => false,
                };
                if !equal {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// Whether `toks[i..=i+1]` forms an arrow (`->` or `=>`) whose `>` must not be
/// mistaken for a closing angle bracket.
fn is_arrow_at(toks: &[TokenTree], i: usize) -> bool {
    matches!(
        toks.get(i),
        Some(TokenTree::Punct(p))
            if (p.as_char() == '-' || p.as_char() == '=') && p.spacing() == Spacing::Joint
    ) && matches!(
        toks.get(i + 1),
        Some(TokenTree::Punct(q)) if q.as_char() == '>'
    )
}

/// Split a token stream at its top-level occurrences of `sep` (angle-bracket
/// depth aware, skipping `->` and `=>` arrows). Empty fragments are dropped, so
/// a trailing separator leaves no empty tail.
pub fn split_top_level(ts: &TokenStream, sep: char) -> Vec<TokenStream> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut parts = Vec::new();
    let mut cur: Vec<TokenTree> = Vec::new();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < toks.len() {
        if is_arrow_at(&toks, i) {
            cur.push(toks[i].clone());
            cur.push(toks[i + 1].clone());
            i += 2;
            continue;
        }
        let t = &toks[i];
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                depth += 1;
                cur.push(t.clone());
            }
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => {
                depth -= 1;
                cur.push(t.clone());
            }
            TokenTree::Punct(p) if p.as_char() == sep && depth == 0 => {
                parts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(t.clone()),
        }
        i += 1;
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
        .into_iter()
        .map(|p| p.into_iter().collect())
        .collect()
}

/// Split a token stream at its top-level commas (angle-bracket-depth aware).
pub fn split_commas(ts: &TokenStream) -> Vec<TokenStream> {
    split_top_level(ts, ',')
}

/// Split a `::`-separated leading identifier path at the start of `toks`,
/// returning its segments and the index just past the path.
pub fn leading_path(toks: &[TokenTree]) -> Option<(Vec<Ident>, usize)> {
    let TokenTree::Ident(first) = toks.first()? else {
        return None;
    };
    let mut segs = vec![first.clone()];
    let mut idx = 1usize;
    loop {
        let sep = matches!(toks.get(idx), Some(TokenTree::Punct(p)) if p.as_char() == ':')
            && matches!(toks.get(idx + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':');
        if !sep {
            break;
        }
        let TokenTree::Ident(next) = toks.get(idx + 2)? else {
            return None;
        };
        segs.push(next.clone());
        idx += 3;
    }
    Some((segs, idx))
}

/// Index just past the `<...>` group opening at `toks[open]` (which must be
/// `<`), or `None` when the angle brackets are unbalanced.
pub fn angle_end(toks: &[TokenTree], open: usize) -> Option<usize> {
    if !matches!(toks.get(open), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let mut depth = 1usize;
    let mut j = open + 1;
    while j < toks.len() && depth > 0 {
        if is_arrow_at(toks, j) {
            j += 2;
            continue;
        }
        match &toks[j] {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' => depth -= 1,
            _ => {}
        }
        j += 1;
    }
    (depth == 0).then_some(j)
}

/// Index of the `<` opening a trailing balanced `<...>` reaching the end of
/// `toks`, or `toks.len()` when there is no trailing angle group.
pub fn trailing_angle_start(toks: &[TokenTree]) -> Option<usize> {
    let mut depth: isize = 0;
    let mut open: Option<usize> = None;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                if depth == 0 {
                    open = Some(i);
                }
                depth += 1;
            }
            TokenTree::Punct(p) if p.as_char() == '>' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    Some(open.unwrap_or(toks.len()))
}

/// How a recursive walk treats delimited groups.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GroupMode {
    /// Recurse into every delimited group.
    All,
    /// Recurse into every group except a `{ ... }` brace group.
    NonBrace,
}

impl GroupMode {
    /// Whether a group with `delimiter` is entered under this mode.
    fn enters(self, delimiter: Delimiter) -> bool {
        self == GroupMode::All || delimiter != Delimiter::Brace
    }
}

/// One replacement produced by a rewriting walk: `tokens` replace the token
/// position, and `consumed` tokens are taken from the current level.
pub struct Step {
    /// The replacement tokens.
    pub tokens: Vec<TokenTree>,
    /// How many tokens of the current level the step consumes (at least 1).
    pub consumed: usize,
}

impl Step {
    /// Replace one token with `tokens`.
    pub fn one(tokens: Vec<TokenTree>) -> Self {
        Self {
            tokens,
            consumed: 1,
        }
    }

    /// Copy `consumed` tokens unchanged.
    pub fn verbatim(consumed: usize, tokens: Vec<TokenTree>) -> Self {
        Self { tokens, consumed }
    }
}

/// One observation produced by a query walk.
pub enum Probe<T> {
    /// Stop the walk and return this value.
    Found(T),
    /// Keep scanning.
    Next,
}

/// Rewrite a token stream recursively through delimited groups. At every
/// position the `step` callback may claim the token(s) there; a claimed
/// position is replaced verbatim by the step's tokens. Unclaimed groups are
/// re-entered according to `mode`, preserving their delimiter and span.
pub fn rewrite_groups<F>(ts: &TokenStream, mode: GroupMode, step: &mut F) -> TokenStream
where
    F: FnMut(&[TokenTree], usize) -> Option<Step>,
{
    fn go<F>(toks: &[TokenTree], mode: GroupMode, step: &mut F, out: &mut Vec<TokenTree>)
    where
        F: FnMut(&[TokenTree], usize) -> Option<Step>,
    {
        let mut i = 0usize;
        while i < toks.len() {
            if let Some(step) = step(toks, i) {
                out.extend(step.tokens);
                i += step.consumed.max(1);
                continue;
            }
            match &toks[i] {
                TokenTree::Group(g) if mode.enters(g.delimiter()) => {
                    let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                    let mut rewritten = Vec::new();
                    go(&inner, mode, step, &mut rewritten);
                    let mut outer = Group::new(g.delimiter(), rewritten.into_iter().collect());
                    outer.set_span(g.span());
                    out.push(TokenTree::Group(outer));
                }
                _ => out.push(toks[i].clone()),
            }
            i += 1;
        }
    }
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out = Vec::new();
    go(&toks, mode, step, &mut out);
    out.into_iter().collect()
}

/// Query a token stream recursively through delimited groups, returning the
/// first value the `probe` callback reports. Groups are entered according to
/// `mode`.
pub fn find_groups<T, F>(ts: &TokenStream, mode: GroupMode, probe: &mut F) -> Option<T>
where
    F: FnMut(&[TokenTree], usize) -> Probe<T>,
{
    fn go<T, F>(toks: &[TokenTree], mode: GroupMode, probe: &mut F) -> Option<T>
    where
        F: FnMut(&[TokenTree], usize) -> Probe<T>,
    {
        let mut i = 0usize;
        while i < toks.len() {
            if let Probe::Found(value) = probe(toks, i) {
                return Some(value);
            }
            if let TokenTree::Group(g) = &toks[i] {
                if mode.enters(g.delimiter()) {
                    let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                    if let Some(value) = go(&inner, mode, probe) {
                        return Some(value);
                    }
                }
            }
            i += 1;
        }
        None
    }
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    go(&toks, mode, probe)
}

/// Split a `{literal}_{Domain}` token string (e.g. `"42_TNat"`,
/// `"0xdeadbeef_TUint1024"`, `"\"hello\"_TStr"`) into
/// `(base_literal, domain_ident)` iff the suffix starts with an ASCII
/// uppercase letter (leaving Rust suffixes such as `1_u64` / `2_usize` alone).
pub fn split_domain_suffix(s: &str) -> Option<(&str, &str)> {
    let idx = if let Some(rest) = s.strip_prefix('"') {
        let mut escaped = false;
        let mut end_quote = None;
        for (i, ch) in rest.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                end_quote = Some(1 + i + 1);
                break;
            }
        }
        let after = end_quote?;
        let tail = s.get(after..)?;
        if tail.is_empty() {
            return None;
        }
        after
    } else if s.starts_with('\'') {
        return None;
    } else {
        s.rfind('_')?
    };
    let (base, raw_suffix) = s.split_at(idx);
    let dom = raw_suffix.strip_prefix('_').unwrap_or(raw_suffix);
    if base.is_empty() || dom.is_empty() {
        return None;
    }
    let mut chars = dom.chars();
    if !chars.next()?.is_ascii_uppercase() {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    Some((base, dom))
}
