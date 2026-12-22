//! Spanned diagnostics for the `program!` compiler phases, lowered to spanned
//! `compile_error!` tokens. Every message carries the standard
//! `du_t3::program!: ` prefix (added idempotently, so messages that already
//! spell it out are never double-prefixed).

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

/// The standard prefix every `program!` diagnostic message carries.
const PROGRAM_PREFIX: &str = "du_t3::program!: ";

/// Prepend [`PROGRAM_PREFIX`] unless `msg` already starts with it.
fn prefixed(msg: String) -> String {
    if msg.starts_with(PROGRAM_PREFIX) {
        msg
    } else {
        format!("{PROGRAM_PREFIX}{msg}")
    }
}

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
            msg: prefixed(msg.into()),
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
    let msg = prefixed(msg.to_string());
    quote_spanned! { span => compile_error!(#msg); }
}
