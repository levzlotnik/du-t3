//! Shared token-stream parsing and emission helpers for `du-t3-builtins`.

use proc_macro2::{Delimiter, Span, TokenStream as TokenStream2, TokenTree};
use quote::{quote, quote_spanned};

/// A spanned diagnostic, lowered to a `compile_error!`.
#[derive(Debug)]
pub(crate) struct LitError {
    /// Span of the offending token.
    pub span: Span,
    /// The message.
    pub msg: String,
}

impl LitError {
    /// Lower the diagnostic to a spanned `compile_error!` token stream.
    pub(crate) fn into_compile_error(self) -> TokenStream2 {
        let msg = self.msg;
        quote_spanned! { self.span => compile_error!(#msg); }
    }
}

/// Split a token stream at its top-level commas (angle-bracket-depth aware).
pub(crate) fn split_top_level_commas(ts: TokenStream2) -> Vec<TokenStream2> {
    let mut parts = Vec::new();
    let mut current: Vec<TokenTree> = Vec::new();
    let mut depth = 0usize;
    for token in ts {
        match &token {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                depth += 1;
                current.push(token);
            }
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => {
                depth -= 1;
                current.push(token);
            }
            TokenTree::Punct(p) if p.as_char() == ',' && depth == 0 => {
                if !current.is_empty() {
                    parts.push(current.drain(..).collect());
                }
            }
            _ => current.push(token),
        }
    }
    if !current.is_empty() {
        parts.push(current.into_iter().collect());
    }
    parts
}

/// Recursively unwrap every invisible-delimiter (`Delimiter::None`) group in
/// `ts`, flattening fragments substituted from `macro_rules!` metavariables
/// such as `$n:literal` (which wraps `-42` as a single invisible group
/// `[Punct('-'), Literal(42)]`) or `$p:path`.
pub(crate) fn flatten_opaque(ts: &TokenStream2) -> Vec<TokenTree> {
    let mut out = Vec::new();
    flatten_opaque_into(ts.clone(), &mut out);
    out
}

/// Recursive helper for [`flatten_opaque`].
fn flatten_opaque_into(ts: TokenStream2, out: &mut Vec<TokenTree>) {
    for token in ts {
        match token {
            TokenTree::Group(group) if group.delimiter() == Delimiter::None => {
                flatten_opaque_into(group.stream(), out);
            }
            other => out.push(other),
        }
    }
}

/// Interpret one argument as a non-empty constructor or module path, unwrapping
/// any invisible `macro_rules!` delimiter groups so subsequent `<...>` or
/// `::Digit` attachments parse cleanly.
pub(crate) fn expect_path(
    frag: &TokenStream2,
    role: &str,
    macro_name: &str,
) -> Result<TokenStream2, LitError> {
    let tokens = flatten_opaque(frag);
    if tokens.is_empty() {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!("du_t3::{macro_name}!: expected the {role} path, found an empty argument"),
        });
    }
    Ok(tokens.into_iter().collect())
}

/// Wrap `inner` in `path<inner>`. The paths are emitted verbatim, so they
/// resolve at the invocation site.
pub(crate) fn apply_layer(path: &TokenStream2, inner: TokenStream2) -> TokenStream2 {
    let mut out = path.clone();
    out.extend(quote! { < #inner > });
    out
}

/// Wrap `first` and `second` in `path<first, second>`.
pub(crate) fn apply_layer2(
    path: &TokenStream2,
    first: TokenStream2,
    second: TokenStream2,
) -> TokenStream2 {
    let mut out = path.clone();
    out.extend(quote! { < #first , #second > });
    out
}
