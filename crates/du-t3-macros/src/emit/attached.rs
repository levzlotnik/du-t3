//! Emission for module-attached `impl Dom { ... }` blocks: the same-block
//! target diagnostic, associated `zfn` modules with the `Self` receiver sugar,
//! macros, and pass-through Rust items.

use proc_macro2::{Ident, TokenStream};
use quote::quote_spanned;

use crate::analyze::desugar_associated;
use crate::diagnostics::compile_error;
use crate::emit::macro_def::emit_macro;
use crate::emit::zfn;
use crate::syntax::{ImplBlock, ImplItem, Param, RustItem};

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
