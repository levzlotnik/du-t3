//! Telescope classification: which parameters are kernel `Type` arguments,
//! which carries a `Type` value, and how a telescope splits into its type
//! parameters and everything else.

use proc_macro2::{Delimiter, Ident, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::capture::token_occurs;
use crate::convention::names;
use crate::syntax::{Arg, Telescope};
use crate::tokens::{
    angle_end, is_lifetime, leading_path, single_ident, split_commas, trailing_angle_start,
};

/// Whether a parameter bound is the kernel sort `Type`.
pub fn is_type_bound(bound: &TokenStream) -> bool {
    single_ident(bound).is_some_and(|id| id == names::TYPE)
}

/// Whether a single argument expression denotes a `Type`: an in-scope
/// identifier bound by `Type`, or a path whose final segment (ignoring a
/// trailing `<...>`) is `AsType`.
pub fn is_type_arg(arg: &TokenStream, scope: &[(Ident, TokenStream)]) -> bool {
    if is_lifetime(arg) {
        return true;
    }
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

/// The receiver kind of a record `fn` item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Receiver {
    /// A receiverless associated `fn`.
    None,
    /// `&self` / `&'a self`.
    Ref,
    /// `&mut self` / `&'a mut self`.
    RefMut,
    /// `self` / `mut self`.
    Value,
}

impl Receiver {
    /// Whether the receiver is by shared/mutable reference (dyn-compatible for
    /// a record method).
    pub fn is_ref(self) -> bool {
        matches!(self, Receiver::Ref | Receiver::RefMut)
    }
}

/// Whether `toks[i]` starts a lifetime token (`'a`, `'static`).
fn lifetime_at(toks: &[TokenTree], i: usize) -> bool {
    matches!(toks.get(i), Some(TokenTree::Punct(p)) if p.as_char() == '\'')
        && matches!(toks.get(i + 1), Some(TokenTree::Ident(_)))
}

/// Classify one comma fragment of a record `fn` parameter list as a receiver.
pub fn receiver_of(toks: &[TokenTree]) -> Option<Receiver> {
    match toks.first() {
        Some(TokenTree::Punct(p)) if p.as_char() == '&' => {
            let mut i = 1;
            if lifetime_at(toks, i) {
                i += 2;
            }
            let mutable = matches!(toks.get(i), Some(TokenTree::Ident(id)) if id == "mut");
            if mutable {
                i += 1;
            }
            if matches!(toks.get(i), Some(TokenTree::Ident(id)) if id == "self")
                && toks.len() == i + 1
            {
                return Some(if mutable { Receiver::RefMut } else { Receiver::Ref });
            }
            None
        }
        Some(TokenTree::Ident(id)) if id == "self" && toks.len() == 1 => Some(Receiver::Value),
        Some(TokenTree::Ident(id)) if id == "mut" && toks.len() == 2 => {
            matches!(&toks[1], TokenTree::Ident(s) if s == "self").then_some(Receiver::Value)
        }
        _ => None,
    }
}

/// Extract the receiver kind and the non-receiver parameter names from a
/// `zstruct` runtime `fn` signature, for forwarding through `self.0.name(...)`
/// or `I::name(...)`.
pub fn fn_forward(sig: &TokenStream) -> Result<(Receiver, Vec<TokenStream>), String> {
    for t in sig.clone() {
        if let TokenTree::Group(g) = t {
            if g.delimiter() == Delimiter::Parenthesis {
                let mut receiver = Receiver::None;
                let mut out = Vec::new();
                for frag in split_commas(&g.stream()) {
                    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
                    if toks.is_empty() {
                        continue;
                    }
                    if let Some(r) = receiver_of(&toks) {
                        receiver = r;
                        continue;
                    }
                    let mut i = 0;
                    while matches!(toks.get(i), Some(TokenTree::Ident(id)) if id == "mut" || id == "ref")
                    {
                        i += 1;
                    }
                    match toks.get(i) {
                        Some(TokenTree::Ident(id)) => out.push(quote! { #id }),
                        _ => {
                            return Err(
                                "du_t3::program!: fn parameters must be named for forwarding"
                                    .to_string(),
                            )
                        }
                    }
                }
                return Ok((receiver, out));
            }
        }
    }
    Err("du_t3::program!: fn items require a parameter list".to_string())
}

/// Whether a record `fn` signature declares generic parameters (`fn f<T>(...)`).
pub fn fn_has_generics(sig: &TokenStream) -> bool {
    matches!(
        sig.clone().into_iter().next(),
        Some(TokenTree::Punct(p)) if p.as_char() == '<'
    )
}

/// Whether a record `fn` signature mentions the identifier `Self` (which makes
/// it non-dyn-compatible).
pub fn fn_mentions_self(sig: &TokenStream) -> bool {
    token_occurs("Self", sig)
}

/// The generic parameters of a record `fn` signature, rendered for a
/// forwarding turbofish (`'a, T, U`); empty when the signature is not generic.
pub fn fn_generic_params(sig: &TokenStream) -> Vec<TokenStream> {
    if !fn_has_generics(sig) {
        return Vec::new();
    }
    let toks: Vec<TokenTree> = sig.clone().into_iter().collect();
    let Some(end) = angle_end(&toks, 0) else {
        return Vec::new();
    };
    let inner: TokenStream = toks[1..end - 1].iter().cloned().collect();
    split_commas(&inner)
        .into_iter()
        .filter_map(|frag| {
            let ft: Vec<TokenTree> = frag.into_iter().collect();
            if matches!(ft.first(), Some(TokenTree::Punct(p)) if p.as_char() == '\'') {
                let TokenTree::Ident(name) = ft.get(1)? else {
                    return None;
                };
                let mut ts = TokenStream::new();
                ts.extend([
                    TokenTree::Punct(proc_macro2::Punct::new(
                        '\'',
                        proc_macro2::Spacing::Joint,
                    )),
                    TokenTree::Ident(name.clone()),
                ]);
                return Some(ts);
            }
            match ft.first() {
                Some(TokenTree::Ident(id)) => Some(quote! { #id }),
                _ => None,
            }
        })
        .collect()
}
