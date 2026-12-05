//! Recognition of inline struct literals `Path::AsTrait [<TArgs>]? { items }`
//! inside expression token streams.

use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};

use crate::convention::names;
use crate::tokens::{angle_end, leading_path, split_commas};

/// An inline struct literal `Path::AsTrait [<TArgs>]? { items }` recognized
/// inside an expression token stream.
pub struct InlineStructLit {
    /// Span of the leading domain path identifier.
    pub span: Span,
    /// Domain path segments preceding `AsTrait`.
    pub dom: Vec<Ident>,
    /// Type arguments, in order.
    pub targs: Vec<TokenStream>,
    /// Inner tokens of the literal's brace group.
    pub items: TokenStream,
    /// Token index just past the literal.
    pub end: usize,
}

/// Recognize an inline struct literal `Path::AsTrait [<TArgs>]? { items }`
/// starting at `toks[i]`, without consuming anything.
pub fn recognize_inline_struct_lit(toks: &[TokenTree], i: usize) -> Option<InlineStructLit> {
    let (mut segs, mut idx) = leading_path(&toks[i..])?;
    let last = segs.last()?.to_string();
    if last != names::AS_TRAIT || segs.len() < 2 {
        return None;
    }
    let span = segs[0].span();
    segs.pop();
    let mut targs = Vec::new();
    if matches!(toks.get(i + idx), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        let end = angle_end(&toks[i..], idx)?;
        let inner: TokenStream = toks[i + idx + 1..i + end - 1].iter().cloned().collect();
        targs = split_commas(&inner);
        idx = end;
    }
    let TokenTree::Group(g) = toks.get(i + idx)? else {
        return None;
    };
    if g.delimiter() != Delimiter::Brace {
        return None;
    }
    Some(InlineStructLit {
        span,
        dom: segs,
        targs,
        items: g.stream(),
        end: i + idx + 1,
    })
}
