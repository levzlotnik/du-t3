//! Spanned diagnostics for the `program!` compiler phases, lowered to spanned
//! `compile_error!` tokens.

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

/// A diagnostic carrying the surface span of the offending token.
#[derive(Debug, Clone)]
pub struct Error {
    /// Surface span where the error is anchored.
    pub span: Span,
    /// Human-readable error message.
    pub msg: String,
}

impl Error {
    /// Construct a new spanned error.
    pub fn new(span: Span, msg: impl Into<String>) -> Self {
        Self {
            span,
            msg: msg.into(),
        }
    }

    /// Lower this error to a spanned `compile_error!(...)` item.
    pub fn into_compile_error(self) -> TokenStream {
        let span = self.span;
        let msg = self.msg;
        quote_spanned! { span => compile_error!(#msg); }
    }
}

/// Emit a spanned `compile_error!` token stream directly.
pub fn compile_error(span: Span, msg: &str) -> TokenStream {
    quote_spanned! { span => compile_error!(#msg); }
}
