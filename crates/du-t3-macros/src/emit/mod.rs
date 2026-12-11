//! Token emission from the surface AST / IR to the uniform DTT Rust ABI.

mod attach;
mod attached;
pub mod cascade;
mod domain;
mod macro_def;
pub mod meta;
pub mod oblig;
pub mod render;

use std::collections::{HashMap, HashSet};

use proc_macro2::{Ident, TokenStream};

use crate::ir::DomainIndexTable;
use crate::lower::{build_domain_index_table, lower_attach, lower_pi, lower_zfn};
use crate::syntax::{ImplItem, Item, Param};

/// Expand every parsed surface item into Rust module tokens. An empty item
/// slice expands to an empty `TokenStream`.
///
/// Each `zenum` / `zstruct` module is followed by the items of every
/// `impl Dom { ... }` block targeting it in the same `program!` block, merged
/// in declaration order. An `impl` block whose target is not declared in the
/// same block lowers to a spanned `compile_error!`.
///
/// Ad-hoc signature attachment adapters (`pub mod adapters { pub mod pi_<hash> { ... } }`)
/// are placed inside `Sig` when `Sig` is declared in this `program!` block,
/// else inside `Zfn` when `Zfn` is declared in this `program!` block, else at
/// the `program!` block root (while named attachment handles always stay at the
/// `program!` block root).
pub fn expand(items: &[Item]) -> TokenStream {
    let domain_table = build_domain_index_table(items);

    let local_sigs: HashSet<String> = items
        .iter()
        .filter_map(|item| match item {
            Item::DeclZfn(d) => Some(d.name.to_string()),
            _ => None,
        })
        .collect();
    let local_zfns: HashSet<String> = items
        .iter()
        .filter_map(|item| match item {
            Item::Zfn(f) => Some(f.name.to_string()),
            _ => None,
        })
        .collect();
    let mut local_dom_zfns: HashSet<(String, String)> = HashSet::new();
    for item in items {
        if let Item::Impl(blk) = item {
            if domain_of(items, &blk.target).is_some() {
                let dom_str = blk.target.to_string();
                for inner in &blk.items {
                    if let ImplItem::Zfn(f) = inner {
                        local_dom_zfns.insert((dom_str.clone(), f.name.to_string()));
                    }
                }
            }
        }
    }

    let mut sig_adapters: HashMap<String, Vec<TokenStream>> = HashMap::new();
    let mut zfn_adapters: HashMap<String, Vec<TokenStream>> = HashMap::new();
    let mut dom_zfn_adapters: HashMap<(String, String), Vec<TokenStream>> = HashMap::new();
    let mut root_adapters: Vec<TokenStream> = Vec::new();
    let mut attach_root_tokens: Vec<TokenStream> = Vec::new();

    for item in items {
        if let Item::Attach(a) = item {
            match lower_attach(a) {
                Ok(spec) => {
                    let handle = attach::emit_attach_handle(&spec);
                    if !handle.is_empty() {
                        attach_root_tokens.push(handle);
                    }
                    if spec.sig_segments.len() == 1
                        && local_sigs.contains(&spec.sig_segments[0].to_string())
                    {
                        let key = spec.sig_segments[0].to_string();
                        sig_adapters
                            .entry(key)
                            .or_default()
                            .push(attach::emit_attach_pi_mod(&spec, 3));
                    } else if spec.zfn_segments.len() == 1
                        && local_zfns.contains(&spec.zfn_segments[0].to_string())
                    {
                        let key = spec.zfn_segments[0].to_string();
                        zfn_adapters
                            .entry(key)
                            .or_default()
                            .push(attach::emit_attach_pi_mod(&spec, 3));
                    } else if spec.zfn_segments.len() == 2
                        && local_dom_zfns.contains(&(
                            spec.zfn_segments[0].to_string(),
                            spec.zfn_segments[1].to_string(),
                        ))
                    {
                        let key = (
                            spec.zfn_segments[0].to_string(),
                            spec.zfn_segments[1].to_string(),
                        );
                        dom_zfn_adapters
                            .entry(key)
                            .or_default()
                            .push(attach::emit_attach_pi_mod(&spec, 4));
                    } else {
                        root_adapters.push(attach::emit_attach_pi_mod(&spec, 2));
                    }
                }
                Err(e) => attach_root_tokens.push(e.into_compile_error()),
            }
        }
    }

    let mut out = TokenStream::new();
    for item in items {
        match item {
            Item::Zenum(z) => {
                out.extend(domain::emit_zenum(
                    z,
                    &attached_items(items, &z.name, &domain_table, &dom_zfn_adapters),
                ));
            }
            Item::Zstruct(s) => {
                out.extend(domain::emit_zstruct(
                    s,
                    &attached_items(items, &s.name, &domain_table, &dom_zfn_adapters),
                ));
            }
            Item::DeclZfn(d) => match lower_pi(d) {
                Ok(spec) => {
                    let adapters = sig_adapters
                        .get(&d.name.to_string())
                        .map(|mods| attach::emit_adapters_mod(mods))
                        .unwrap_or_default();
                    out.extend(domain::emit_pi(&spec, &adapters));
                }
                Err(e) => out.extend(e.into_compile_error()),
            },
            Item::Zfn(f) => match lower_zfn(f, &domain_table) {
                Ok(spec) => {
                    let adapters = zfn_adapters
                        .get(&f.name.to_string())
                        .map(|mods| attach::emit_adapters_mod(mods))
                        .unwrap_or_default();
                    out.extend(cascade::emit_zfn(&spec, &adapters));
                }
                Err(e) => out.extend(e.into_compile_error()),
            },
            Item::Impl(block) => {
                if domain_of(items, &block.target).is_none() {
                    out.extend(attached::unknown_target(&block.target));
                }
            }
            Item::Attach(_) => {}
        }
    }
    for tok in attach_root_tokens {
        out.extend(tok);
    }
    out.extend(attach::emit_adapters_mod(&root_adapters));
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
fn attached_items(
    items: &[Item],
    dom: &Ident,
    domain_table: &DomainIndexTable,
    dom_zfn_adapters: &HashMap<(String, String), Vec<TokenStream>>,
) -> TokenStream {
    let indices: Vec<Param> = match domain_of(items, dom) {
        Some(Item::Zenum(z)) => z.indices.clone(),
        _ => Vec::new(),
    };
    let mut attached = TokenStream::new();
    for item in items {
        if let Item::Impl(block) = item {
            if block.target == *dom {
                attached.extend(attached::emit_impl_block(
                    block,
                    &indices,
                    domain_table,
                    dom_zfn_adapters,
                ));
            }
        }
    }
    attached
}
