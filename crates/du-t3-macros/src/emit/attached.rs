//! Emission for module-attached `impl Dom { ... }` blocks: the same-block
//! target diagnostic, associated `zfn`s with the `Self` receiver sugar,
//! macros, and pass-through Rust items.

use proc_macro2::{Ident, TokenStream};
use quote::quote_spanned;

use crate::analyze::desugar_associated;
use crate::diagnostics::compile_error;
use crate::emit::cascade::emit_zfn;
use crate::emit::macro_def::emit_macro;
use crate::ir::DomainIndexTable;
use crate::lower::lower_zfn_in;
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

/// The spanned `compile_error!` for a kind-tagged `impl zenum|zstruct Dom`
/// block whose `Dom` is declared with the opposite kind in the same `program!`
/// block (`impl zenum` on a `zstruct`, or `impl zstruct` on a `zenum`).
pub fn kind_mismatch(
    span: proc_macro2::Span,
    kind: crate::syntax::ImplKind,
    target: &Ident,
) -> TokenStream {
    let (written, expected) = match kind {
        crate::syntax::ImplKind::Zenum => ("zenum", "zstruct"),
        crate::syntax::ImplKind::Zstruct => ("zstruct", "zenum"),
    };
    compile_error(
        span,
        &format!(
            "`impl {written} {target}` cannot attach to a `{expected}`: `{target}` is declared with the opposite kind tag; write `impl {expected} {target}`"
        ),
    )
}

/// Lower every item of one `impl zenum|zstruct Dom { ... }` block into the items emitted
/// inside `pub mod Dom`, in declaration order.
pub fn emit_impl_block(
    blk: &ImplBlock,
    indices: &[Param],
    domain_table: &DomainIndexTable,
) -> TokenStream {
    let mut inside = TokenStream::new();
    for item in &blk.items {
        match item {
            ImplItem::Macro(m) => inside.extend(emit_macro(&blk.target, m)),
            ImplItem::Zfn(f) => {
                let mut f = f.clone();
                match desugar_associated(&mut f, blk, indices)
                    .and_then(|()| lower_zfn_in(&f, &blk.target, domain_table))
                {
                    Ok(spec) => inside.extend(emit_zfn(&spec, domain_table)),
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
