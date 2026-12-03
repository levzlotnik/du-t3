//! Emission for module-attached `impl Dom { ... }` blocks: the same-block
//! target diagnostic, `[pub] macro_rules!` lowering (a hidden `#[macro_export]`
//! macro re-exported under its surface name), associated `zfn` modules with
//! the `Self` receiver sugar, and pass-through Rust items.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote_spanned};

use crate::analyze::desugar_associated;
use crate::convention::names;
use crate::diagnostics::compile_error;
use crate::emit::zfn;
use crate::syntax::{ImplBlock, ImplItem, MacroDef, Param, RustItem};

/// The spanned `compile_error!` for an `impl` block whose target is neither a
/// `zenum` nor a `zstruct` declared in the same `program!` block.
pub fn unknown_target(target: &Ident) -> TokenStream {
    compile_error(
        target.span(),
        &format!(
            "impl block target `{target}` must be a `zenum` or `zstruct` declared in the same `du_t3::program!` block"
        ),
    )
}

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

/// Lower every item of one `impl Dom { ... }` block into the items emitted
/// inside `pub mod Dom`, in declaration order. `indices` are the ATB indices
/// the target `zenum` declares (empty for a `zstruct`); their bounds
/// complete the index bindings of a refined receiver's scrutinee type.
pub fn emit_impl_block(blk: &ImplBlock, indices: &[Param]) -> TokenStream {
    let mut inside = TokenStream::new();
    for item in &blk.items {
        match item {
            ImplItem::Macro(m) => inside.extend(emit_macro(&blk.target, m)),
            ImplItem::Zfn(f) => {
                let mut f = f.clone();
                match desugar_associated(&mut f, blk, indices) {
                    Ok(()) => inside.extend(zfn::emit_zfn_in(&f, &blk.target)),
                    Err(e) => inside.extend(e.into_compile_error()),
                }
            }
            ImplItem::Rust(RustItem { attrs, tokens }) => {
                let span = tokens
                    .clone()
                    .into_iter()
                    .next()
                    .map(|t| t.span())
                    .unwrap_or(blk.span);
                inside.extend(quote_spanned! { span => #attrs #tokens });
            }
        }
    }
    inside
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
///   lint ignores local `#[allow]`s inside the expansion.
/// - private: defined inside `Dom` under a hidden name and re-imported as
///   `name` with `pub(crate) use`, so `Dom::name!(...)` works crate-wide.
///   The hidden name is required: inside a macro expansion, re-importing a
///   `macro_rules!` under the very name it was defined with is rejected
///   (`E0252`), unlike the same idiom in plain source.
fn emit_macro(dom: &Ident, m: &MacroDef) -> TokenStream {
    let MacroDef {
        attrs,
        is_pub,
        name,
        body,
    } = m;
    let attrs = attrs.clone();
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
        quote_spanned! { name.span() =>
            #attrs
            #[doc(hidden)]
            #[macro_export]
            macro_rules! #exported { #body }
            pub use #exported as #name;
        }
    } else {
        quote_spanned! { name.span() =>
            #attrs
            #[doc(hidden)]
            macro_rules! #exported { #body }
            pub(crate) use #exported as #name;
        }
    }
}
