//! Emission for module-attached `impl Dom { ... }` blocks: the same-block
//! target diagnostic, associated `zfn` modules with the `Self` receiver sugar,
//! macros, and pass-through Rust items.

use std::collections::HashMap;

use proc_macro2::{Ident, TokenStream};
use quote::quote_spanned;

use crate::analyze::desugar_associated;
use crate::diagnostics::compile_error;
use crate::emit::attach::emit_adapters_mod;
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

/// Lower every item of one `impl Dom { ... }` block into the items emitted
/// inside `pub mod Dom`, in declaration order. `indices` are the ATB indices
/// the target `zenum` declares (empty for a `zstruct`); their bounds
/// complete the index bindings of a refined receiver's scrutinee type.
pub fn emit_impl_block(
    blk: &ImplBlock,
    indices: &[Param],
    domain_table: &DomainIndexTable,
    dom_zfn_adapters: &HashMap<(String, String), Vec<TokenStream>>,
) -> TokenStream {
    let mut inside = TokenStream::new();
    let dom_str = blk.target.to_string();
    for item in &blk.items {
        match item {
            ImplItem::Macro(m) => inside.extend(emit_macro(&blk.target, m)),
            ImplItem::Zfn(f) => {
                let mut f = f.clone();
                let adapters = dom_zfn_adapters
                    .get(&(dom_str.clone(), f.name.to_string()))
                    .map(|mods| emit_adapters_mod(mods))
                    .unwrap_or_default();
                match desugar_associated(&mut f, blk, indices)
                    .and_then(|()| lower_zfn_in(&f, &blk.target, domain_table))
                {
                    Ok(spec) => inside.extend(emit_zfn(&spec, &adapters)),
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
