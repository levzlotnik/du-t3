//! Lowering of `[pub] macro_rules!` items attached to a domain inside
//! `impl Dom { ... }`: a hidden definition re-imported under the surface name,
//! with a deterministic per-body hash keeping same-name macros in different
//! modules apart.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{format_ident, quote_spanned};

use crate::convention::names;
use crate::syntax::MacroDef;

/// Deterministic 64-bit FNV-1a hash of `(Dom, name, body)`, rendered as 16
/// hex digits: two modules of the same crate attaching different bodies to
/// macros of the same name never collide under the hidden name.
fn macro_hash(dom: &Ident, name: &Ident, body: &TokenStream) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in format!("{dom}\u{1f}{name}\u{1f}{body}").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Split leading attributes into `#[doc = ...]` attributes and everything
/// else, so docs can ride a `pub use` re-export while the definition stays
/// hidden.
fn split_doc_attrs(attrs: &TokenStream) -> (TokenStream, TokenStream) {
    let toks: Vec<TokenTree> = attrs.clone().into_iter().collect();
    let mut docs: Vec<TokenTree> = Vec::new();
    let mut rest: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if matches!(&toks[i], TokenTree::Punct(p) if p.as_char() == '#') {
            if let Some(TokenTree::Group(g)) = toks.get(i + 1) {
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                let is_doc = matches!(inner.first(), Some(TokenTree::Ident(id)) if id == "doc");
                let target = if is_doc { &mut docs } else { &mut rest };
                target.push(toks[i].clone());
                target.push(toks[i + 1].clone());
                i += 2;
                continue;
            }
        }
        rest.push(toks[i].clone());
        i += 1;
    }
    (docs.into_iter().collect(), rest.into_iter().collect())
}

/// Lower one `[pub] macro_rules! name { ... }`:
/// - `pub`: a hidden `#[doc(hidden)] #[macro_export]` macro named
///   `__du_t3_<Dom>_<name>_<hash>` defined inside `Dom` and re-exported from
///   `Dom` as `name` by its bare (textually scoped) name, so `Dom::name!(...)`
///   works from any crate. `#[macro_export]` makes the re-export legal
///   (`E0364` otherwise) and hoists the macro to the crate root under its
///   hashed name, which keeps two modules attaching different bodies to
///   macros of the same name from colliding there. The import is deliberately
///   bare: rustc denies every *path-based* reference to a macro-expanded
///   `#[macro_export]` macro of the current crate (future-incompatibility lint
///   `macro_expanded_macro_exports_accessed_by_absolute_paths`), and that
///   lint ignores local `#[allow]`s inside the expansion. The surface doc
///   attributes ride the `#[doc(inline)] pub use` re-export (not the hidden
///   definition), so `cargo doc` documents `Dom::name!` under the name users
///   call.
/// - private: defined inside `Dom` under a hidden name and re-imported as
///   `name` with `pub(crate) use`, so `Dom::name!(...)` works crate-wide.
///   The hidden name is required: inside a macro expansion, re-importing a
///   `macro_rules!` under the very name it was defined with is rejected
///   (`E0252`), unlike the same idiom in plain source.
pub fn emit_macro(dom: &Ident, m: &MacroDef) -> TokenStream {
    let MacroDef {
        attrs,
        is_pub,
        name,
        body,
    } = m;
    let body = body.clone();
    let exported = format_ident!(
        "{}",
        format!(
            "{}{}_{}_{}",
            names::MACRO_EXPORT_PREFIX,
            dom,
            name,
            macro_hash(dom, name, &body)
        )
    );
    if *is_pub {
        let (docs, rest) = split_doc_attrs(attrs);
        quote_spanned! { name.span() =>
            #rest
            #[doc(hidden)]
            #[macro_export]
            macro_rules! #exported { #body }
            #docs
            #[doc(inline)]
            pub use #exported as #name;
        }
    } else {
        let attrs = attrs.clone();
        quote_spanned! { name.span() =>
            #attrs
            #[doc(hidden)]
            macro_rules! #exported { #body }
            pub(crate) use #exported as #name;
        }
    }
}
