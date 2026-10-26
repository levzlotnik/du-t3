//! `Spanned<Error>`, the per-phase error kinds, and the lowering to spanned
//! `compile_error!` tokens (full_project §`dtt-macros`).

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

/// A spanned wrapper — the diagnostic carrier for every phase.
#[derive(Debug)]
pub struct Spanned<E> {
    pub inner: E,
    pub span: Span,
}

/// The spanned error: `Spanned<ErrorKind>`.
pub type Error = Spanned<ErrorKind>;

/// Per-phase error kinds. Phases 2/3 are pinned here as stubs until T5+/T3+.
#[derive(Debug)]
pub enum ErrorKind {
    /// PHASE 1 — TokenStream → syntax failed.
    Parse(ParseErrorKind),
    /// The node kind parsed, but no emitter exists for it yet (one per node
    /// kind; the constant tag lives on `syntax::Node::kind`).
    NotYetEmitted(&'static str),
    /// PHASE 2 — syntax → plan; the emission laws. Constructed from T3 (the
    /// zstruct slice's p10 rulings); `msg` names the law and the artifact.
    Analyze { msg: String },
    /// The plan IR — T5+.
    #[allow(dead_code)] // pinned for the phase structure; constructed from T5
    Plan,
    /// PHASE 3 — plan → TokenStream — T3+.
    #[allow(dead_code)] // pinned for the phase structure; constructed from T3
    Emit,
}

/// The parse-error inventory (PHASE 1). Every error carries the span of the
/// offending token (the cursor's current position).
#[derive(Debug)]
pub enum ParseErrorKind {
    /// The block item does not open with a node kind.
    ExpectedNode,
    ExpectedKeyword { kw: &'static str },
    ExpectedIdent,
    ExpectedPunct { ch: char },
    ExpectedGroup { delim: char },
    /// A bound's RHS is none of the five bound forms.
    ExpectedBound,
    /// Leftover tokens where the production required its end.
    TrailingTokens,
}

impl ParseErrorKind {
    pub fn message(&self) -> String {
        match self {
            ParseErrorKind::ExpectedNode => {
                "expected a node kind (zenum | zstruct | decl zfn | zfn | theorem | proof)".into()
            }
            ParseErrorKind::ExpectedKeyword { kw } => {
                format!("expected the keyword `{kw}`")
            }
            ParseErrorKind::ExpectedIdent => "expected an identifier".into(),
            ParseErrorKind::ExpectedPunct { ch } => format!("expected `{ch}`"),
            ParseErrorKind::ExpectedGroup { delim } => {
                format!("expected a `{delim}` group")
            }
            ParseErrorKind::ExpectedBound => {
                "expected a bound (Universe | Type<..> | TypeCheck<..> | Domain::AsTrait<..> | expr = expr)"
                    .into()
            }
            ParseErrorKind::TrailingTokens => "unexpected trailing tokens".into(),
        }
    }
}

impl ErrorKind {
    pub fn message(&self) -> String {
        match self {
            ErrorKind::Parse(kind) => format!("parse error: {}", kind.message()),
            ErrorKind::NotYetEmitted(kind) => format!("not yet emitted: {kind}"),
            ErrorKind::Analyze { msg } => format!("analysis error: {msg}"),
            ErrorKind::Plan => "plan error".into(),
            ErrorKind::Emit => "emission error".into(),
        }
    }
}

impl Error {
    pub fn message(&self) -> String {
        self.inner.message()
    }
}

/// Lower the errors to spanned `compile_error!` items (one per error).
pub fn to_compile_errors(errors: &[Error]) -> TokenStream {
    errors
        .iter()
        .map(|err| {
            let span = err.span;
            let msg = err.message();
            quote_spanned! { span => compile_error!(#msg); }
        })
        .collect()
}
