//! Token emission from the surface AST to the uniform DTT Rust ABI.

mod attached;
mod domain;
mod macro_def;
mod oblig;
mod render;
pub mod zfn;

use proc_macro2::{Ident, TokenStream};

use crate::syntax::{Item, Param};

/// Expand every parsed surface item into Rust module tokens. An empty item
/// slice expands to an empty `TokenStream`.
///
/// Each `zenum` / `zstruct` module is followed by the items of every
/// `impl Dom { ... }` block targeting it in the same `program!` block, merged
/// in declaration order. An `impl` block whose target is not declared in the
/// same block lowers to a spanned `compile_error!`.
pub fn expand(items: &[Item]) -> TokenStream {
    let mut out = TokenStream::new();
    for item in items {
        match item {
            Item::Zenum(z) => {
                out.extend(domain::emit_zenum(z, &attached_items(items, &z.name)));
            }
            Item::Zstruct(s) => {
                out.extend(domain::emit_zstruct(s, &attached_items(items, &s.name)));
            }
            Item::DeclZfn(d) => out.extend(domain::emit_decl_zfn(d)),
            Item::Zfn(f) => out.extend(zfn::emit_zfn(f)),
            Item::Impl(block) => {
                if domain_of(items, &block.target).is_none() {
                    out.extend(attached::unknown_target(&block.target));
                }
            }
        }
    }
    out
}

/// The `zenum` / `zstruct` declared in this `program!` block under the name
/// `dom`, if any.
fn domain_of<'a>(items: &'a [Item], dom: &Ident) -> Option<&'a Item> {
    items.iter().find(|other| match other {
        Item::Zenum(z) => z.name == *dom,
        Item::Zstruct(s) => s.name == *dom,
        _ => false,
    })
}

/// Lower every `impl Dom { ... }` block of this `program!` block that
/// targets the domain `dom`, in declaration order, into the items emitted
/// inside `pub mod Dom`.
fn attached_items(items: &[Item], dom: &Ident) -> TokenStream {
    let indices: Vec<Param> = match domain_of(items, dom) {
        Some(Item::Zenum(z)) => z.indices.clone(),
        _ => Vec::new(),
    };
    let mut attached = TokenStream::new();
    for item in items {
        if let Item::Impl(block) = item {
            if block.target == *dom {
                attached.extend(attached::emit_impl_block(block, &indices));
            }
        }
    }
    attached
}
