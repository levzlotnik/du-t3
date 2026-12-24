//! Token emission from the surface AST / IR to the MLTT + NbE Rust ABI.

mod attach;
mod attached;
pub mod cascade;
mod domain;
mod macro_def;
pub mod oblig;
pub mod render;

use proc_macro2::{Ident, TokenStream};

use crate::convention::names as abi;
use crate::ir::DomainIndexTable;
use crate::lower::{build_domain_index_table, lower_zfn};
use crate::syntax::{ImplKind, Item, Param, UseItem, UseKind};
use quote::{format_ident, quote, quote_spanned};

/// Emit Rust `use` statements for one kind-tagged `program!` import.
fn emit_use_item(u: &UseItem) -> TokenStream {
    let vis = if u.is_pub {
        quote! { pub }
    } else {
        TokenStream::new()
    };
    let mut out = TokenStream::new();
    for leaf in &u.leaves {
        if leaf.alias.as_ref().is_some_and(|a| a == "_") {
            continue;
        }
        if leaf.prefix.is_empty() && !leaf.leading_colon {
            continue;
        }
        let leading = if leaf.leading_colon {
            quote! { :: }
        } else {
            TokenStream::new()
        };
        let prefix = &leaf.prefix;
        let path_prefix = if prefix.is_empty() {
            leading
        } else {
            quote! { #leading #(#prefix)::* :: }
        };
        let name = &leaf.name;
        let sp = u.span;
        match u.kind {
            UseKind::Zfn => {
                let cc = format_ident!("{}{}", name, abi::CAN_CALL_SUFFIX);
                let le = format_ident!("{}{}", name, abi::LOCAL_EVAL_SUFFIX);
                let lam = format_ident!("{}{}", name, abi::LAMBDA_SUFFIX);
                if let Some(alias) = &leaf.alias {
                    let acc = format_ident!("{}{}", alias, abi::CAN_CALL_SUFFIX);
                    let ale = format_ident!("{}{}", alias, abi::LOCAL_EVAL_SUFFIX);
                    let alam = format_ident!("{}{}", alias, abi::LAMBDA_SUFFIX);
                    out.extend(quote_spanned! { sp =>
                        #[allow(unused_imports)]
                        #vis use #path_prefix {#name as #alias, #cc as #acc, #le as #ale, #lam as #alam};
                    });
                } else {
                    out.extend(quote_spanned! { sp =>
                        #[allow(unused_imports)]
                        #vis use #path_prefix {#name, #cc, #le, #lam};
                    });
                }
            }
            UseKind::Ctor => {
                let cc = format_ident!("{}{}", name, abi::CAN_CALL_SUFFIX);
                let lam = format_ident!("{}{}", name, abi::LAMBDA_SUFFIX);
                if let Some(alias) = &leaf.alias {
                    let acc = format_ident!("{}{}", alias, abi::CAN_CALL_SUFFIX);
                    let alam = format_ident!("{}{}", alias, abi::LAMBDA_SUFFIX);
                    out.extend(quote_spanned! { sp =>
                        #[allow(unused_imports)]
                        #vis use #path_prefix {#name as #alias, #cc as #acc, #lam as #alam};
                    });
                } else {
                    out.extend(quote_spanned! { sp =>
                        #[allow(unused_imports)]
                        #vis use #path_prefix {#name, #cc, #lam};
                    });
                }
            }
            UseKind::Zenum | UseKind::Zstruct | UseKind::DeclZfn => {
                if let Some(alias) = &leaf.alias {
                    out.extend(quote_spanned! { sp =>
                        #[allow(unused_imports)]
                        #vis use #path_prefix #name as #alias;
                    });
                } else {
                    out.extend(quote_spanned! { sp =>
                        #[allow(unused_imports)]
                        #vis use #path_prefix #name;
                    });
                }
            }
        }
    }
    out
}

/// Expand every parsed surface item into Rust module tokens. An empty item
/// slice expands to an empty `TokenStream`.
pub fn expand(items: &[Item]) -> TokenStream {
    let domain_table = build_domain_index_table(items);

    let mut out = TokenStream::new();
    for item in items {
        match item {
            Item::Use(u) => {
                out.extend(emit_use_item(u));
            }
            Item::Zenum(z) => {
                out.extend(domain::emit_zenum(
                    z,
                    &attached_items(items, &z.name, ImplKind::Zenum, &domain_table),
                    &domain_table,
                ));
            }
            Item::Zstruct(s) => {
                out.extend(domain::emit_zstruct(
                    s,
                    &attached_items(items, &s.name, ImplKind::Zstruct, &domain_table),
                    &domain_table,
                ));
            }
            Item::DeclZfn(d) => {
                out.extend(domain::emit_decl_zfn(d, &domain_table));
            }
            Item::Zfn(f) => match lower_zfn(f, &domain_table) {
                Ok(spec) => out.extend(cascade::emit_zfn(&spec, &domain_table)),
                Err(e) => out.extend(e.into_compile_error()),
            },
            Item::Impl(block) => match domain_of(items, &block.target) {
                None => out.extend(attached::unknown_target(&block.target)),
                Some(Item::Zstruct(_)) if block.kind == ImplKind::Zenum => {
                    out.extend(attached::kind_mismatch(block.span, block.kind, &block.target));
                }
                Some(Item::Zenum(_)) if block.kind == ImplKind::Zstruct => {
                    out.extend(attached::kind_mismatch(block.span, block.kind, &block.target));
                }
                Some(_) => {}
            },
            Item::Attach(a) => {
                out.extend(attach::emit_attach(a, items, &domain_table));
            }
            Item::RustImpl(ri) => {
                let attrs = &ri.attrs;
                let header = &ri.header;
                let body = &ri.body;
                let full: TokenStream =
                    quote_spanned! { ri.span => #attrs impl #header { #body } };
                out.extend(crate::analyze::rewrite_rust_item(full, &domain_table));
            }
            Item::RustFn(rf) => {
                let attrs = &rf.attrs;
                let header = &rf.header;
                let body = &rf.body;
                let full: TokenStream = quote_spanned! { rf.span => #attrs #header { #body } };
                out.extend(crate::analyze::rewrite_rust_item(full, &domain_table));
            }
        }
    }
    out
}

/// The `zenum` / `zstruct` declared in this `program!` block under the name `dom`, if any.
fn domain_of<'a>(items: &'a [Item], dom: &Ident) -> Option<&'a Item> {
    items.iter().find(|other| match other {
        Item::Zenum(z) => z.name == *dom,
        Item::Zstruct(s) => s.name == *dom,
        _ => false,
    })
}

/// Lower every `impl zenum|zstruct Dom { ... }` block of this `program!` block
/// that targets the domain `dom` with the matching kind tag, in declaration
/// order, into the items emitted inside `pub mod Dom`.
fn attached_items(
    items: &[Item],
    dom: &Ident,
    kind: ImplKind,
    domain_table: &DomainIndexTable,
) -> TokenStream {
    let indices: Vec<Param> = match domain_of(items, dom) {
        Some(Item::Zenum(z)) => z.indices.clone(),
        _ => Vec::new(),
    };
    let mut attached = TokenStream::new();
    for item in items {
        if let Item::Impl(block) = item {
            if block.target == *dom && block.kind == kind {
                attached.extend(attached::emit_impl_block(block, &indices, domain_table));
            }
        }
    }
    attached
}
