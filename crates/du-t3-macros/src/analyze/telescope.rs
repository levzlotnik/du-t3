//! Telescope classification: which parameters are kernel `Type` arguments,
//! which carries a `Type` value, and how a telescope splits into its type
//! parameters and everything else.

use proc_macro2::{Delimiter, Ident, TokenStream, TokenTree};
use quote::quote;

use crate::convention::names;
use crate::syntax::{Arg, Telescope};
use crate::tokens::{leading_path, single_ident, split_commas, trailing_angle_start};

/// Whether a parameter bound is the kernel sort `Type`.
pub fn is_type_bound(bound: &TokenStream) -> bool {
    single_ident(bound).is_some_and(|id| id == names::TYPE)
}

/// Whether a single argument expression denotes a `Type`: an in-scope
/// identifier bound by `Type`, or a path whose final segment (ignoring a
/// trailing `<...>`) is `AsType`.
pub fn is_type_arg(arg: &TokenStream, scope: &[(Ident, TokenStream)]) -> bool {
    let toks: Vec<TokenTree> = arg.clone().into_iter().collect();
    if toks.len() == 1 {
        if let TokenTree::Ident(id) = &toks[0] {
            let name = id.to_string();
            if let Some((_, bound)) = scope.iter().find(|(n, _)| n == &name) {
                return is_type_bound(bound);
            }
            return false;
        }
        return false;
    }
    matches!(final_path_segment(&toks).as_deref(), Some(names::AS_TYPE))
}

/// Final identifier segment of a path with an optional trailing `<...>`
/// argument list, when `toks` has exactly that shape.
fn final_path_segment(toks: &[TokenTree]) -> Option<String> {
    let end = trailing_angle_start(toks)?;
    let (segs, consumed) = leading_path(&toks[..end])?;
    if consumed == end {
        segs.last().map(|s| s.to_string())
    } else {
        None
    }
}

/// Split a telescope into its `Type`-bound parameter names and the remaining
/// `(name, bound)` entries, in declaration order.
pub fn partition_telescope(telescope: &Telescope) -> (Vec<Ident>, Telescope) {
    let type_params = telescope
        .iter()
        .filter(|(_, bound)| is_type_bound(bound))
        .map(|(name, _)| name.clone())
        .collect();
    let others = telescope
        .iter()
        .filter(|(_, bound)| !is_type_bound(bound))
        .cloned()
        .collect();
    (type_params, others)
}

/// Split pattern arguments into bare token expressions and typed `(name,
/// bound)` pairs.
pub fn split_pat_args(args: &[Arg]) -> (Vec<TokenStream>, Vec<(Ident, TokenStream)>) {
    let mut bare = Vec::new();
    let mut typed = Vec::new();
    for a in args {
        match a {
            Arg::Bare { tokens } => bare.push(tokens.clone()),
            Arg::Typed { name, bound } => typed.push((name.clone(), bound.clone())),
        }
    }
    (bare, typed)
}

/// Extract parameter names from a `zstruct` runtime `fn` signature for
/// forwarding through `I::name(...)`.
pub fn fn_param_names(sig: &TokenStream) -> Result<Vec<TokenStream>, String> {
    for t in sig.clone() {
        if let TokenTree::Group(g) = t {
            if g.delimiter() == Delimiter::Parenthesis {
                let mut out = Vec::new();
                for frag in split_commas(&g.stream()) {
                    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
                    if toks.is_empty() {
                        continue;
                    }
                    match &toks[0] {
                        TokenTree::Ident(id) => out.push(quote! { #id }),
                        _ => {
                            return Err(
                                "du_t3::program!: fn parameters must be named for forwarding".to_string()
                            )
                        }
                    }
                }
                return Ok(out);
            }
        }
    }
    Err("du_t3::program!: fn items require a parameter list".to_string())
}
