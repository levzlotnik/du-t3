//! Token emission from the surface AST / IR to the uniform DTT Rust ABI.

mod attach;
mod attached;
pub mod cascade;
mod domain;
mod macro_def;
pub mod meta;
pub mod oblig;
pub mod render;

use proc_macro2::{Ident, TokenStream};

use crate::ir::DomainIndexTable;
use crate::lower::{build_domain_index_table, lower_attach, lower_pi, lower_zfn};
use crate::syntax::{Item, Param};

/// Expand every parsed surface item into Rust module tokens. An empty item
/// slice expands to an empty `TokenStream`.
///
/// Each `zenum` / `zstruct` module is followed by the items of every
/// `impl Dom { ... }` block targeting it in the same `program!` block, merged
/// in declaration order. An `impl` block whose target is not declared in the
/// same block lowers to a spanned `compile_error!`.
pub fn expand(items: &[Item]) -> TokenStream {
    let domain_table = build_domain_index_table(items);
    let mut out = TokenStream::new();
    for item in items {
        match item {
            Item::Zenum(z) => {
                out.extend(domain::emit_zenum(
                    z,
                    &attached_items(items, &z.name, &domain_table),
                ));
            }
            Item::Zstruct(s) => {
                out.extend(domain::emit_zstruct(
                    s,
                    &attached_items(items, &s.name, &domain_table),
                ));
            }
            Item::DeclZfn(d) => match lower_pi(d) {
                Ok(spec) => out.extend(domain::emit_pi(&spec)),
                Err(e) => out.extend(e.into_compile_error()),
            },
            Item::Zfn(f) => match lower_zfn(f, &domain_table) {
                Ok(spec) => out.extend(cascade::emit_zfn(&spec)),
                Err(e) => out.extend(e.into_compile_error()),
            },
            Item::Impl(block) => {
                if domain_of(items, &block.target).is_none() {
                    out.extend(attached::unknown_target(&block.target));
                }
            }
            Item::Attach(a) => match lower_attach(a) {
                Ok(spec) => out.extend(attach::emit_attach(&spec)),
                Err(e) => out.extend(e.into_compile_error()),
            },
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
fn attached_items(items: &[Item], dom: &Ident, domain_table: &DomainIndexTable) -> TokenStream {
    let indices: Vec<Param> = match domain_of(items, dom) {
        Some(Item::Zenum(z)) => z.indices.clone(),
        _ => Vec::new(),
    };
    let mut attached = TokenStream::new();
    for item in items {
        if let Item::Impl(block) = item {
            if block.target == *dom {
                attached.extend(attached::emit_impl_block(block, &indices, domain_table));
            }
        }
    }
    attached
}
