//! Token emission from the surface AST to the uniform DTT Rust ABI.

mod decl_zfn;
mod impl_block;
mod zenum;
mod zfn;
mod zstruct;

use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

use crate::analyze::{angle_end, app, dedup_obligs, leading_path, Oblig};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::parse::split_commas;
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
                out.extend(zenum::emit_zenum(z, &attached_items(items, &z.name)));
            }
            Item::Zstruct(s) => {
                out.extend(zstruct::emit_zstruct(s, &attached_items(items, &s.name)));
            }
            Item::DeclZfn(d) => out.extend(decl_zfn::emit_decl_zfn(d)),
            Item::Zfn(f) => out.extend(zfn::emit_zfn(f)),
            Item::Impl(block) => {
                if domain_of(items, &block.target).is_none() {
                    out.extend(impl_block::unknown_target(&block.target));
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
                attached.extend(impl_block::emit_impl_block(block, &indices));
            }
        }
    }
    attached
}

/// Render a `where`-clause from pre-rendered obligations.
pub(crate) fn where_ts(obligs: &[Oblig]) -> TokenStream {
    if obligs.is_empty() {
        return TokenStream::new();
    }
    let preds: Vec<&TokenStream> = obligs.iter().map(|o| &o.pred).collect();
    quote! { where #(#preds),* }
}

/// Render a generic parameter list as `<...>` or empty.
pub(crate) fn angle(decl: &TokenStream) -> TokenStream {
    if decl.is_empty() {
        TokenStream::new()
    } else {
        quote! { <#decl> }
    }
}

/// Render one associated type declaration anchored at `span`: `type Name: Bound;`
/// when the bound is non-empty, else the bare `type Name;`. An unbounded
/// parameter (empty `bound`) must never be spelled with a dangling `: ;`.
pub(crate) fn assoc_type_decl(name: &Ident, bound: &TokenStream, span: Span) -> TokenStream {
    if bound.is_empty() {
        quote_spanned! { span => type #name; }
    } else {
        quote_spanned! { span => type #name: #bound; }
    }
}

/// Render `(name, bound)` pairs as `Name: Bound, ...`; an empty bound renders
/// as the bare parameter name `Name`.
pub(crate) fn ts_decls(entries: &[(Ident, TokenStream)]) -> TokenStream {
    let frags: Vec<TokenStream> = entries
        .iter()
        .map(|(n, b)| {
            if b.is_empty() {
                quote! { #n }
            } else {
                quote! { #n: #b }
            }
        })
        .collect();
    quote! { #(#frags),* }
}

/// Render `impl` or `impl<...>` anchored at `span`.
pub(crate) fn impl_head_spanned(decl: &TokenStream, span: Span) -> TokenStream {
    if decl.is_empty() {
        quote_spanned! { span => impl }
    } else {
        quote_spanned! { span => impl<#decl> }
    }
}

/// Render `impl` or `impl<...>`.
pub(crate) fn impl_head(decl: &TokenStream) -> TokenStream {
    impl_head_spanned(decl, Span::call_site())
}

/// Whether a predicate has a top-level (depth-zero) single `:` subject
/// separator, i.e. is already in `Subject: Bound` form.
fn has_subject_colon(toks: &[TokenTree]) -> bool {
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p)
                if p.as_char() == ':' && depth == 0
                    && !matches!(toks.get(i + 1), Some(TokenTree::Punct(q)) if q.as_char() == ':')
                    && !matches!(i.checked_sub(1).map(|j| &toks[j]), Some(TokenTree::Punct(q)) if q.as_char() == ':') =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Normalize one explicit `where` predicate into `Subject: Bound` form. Rust
/// `where` clauses require a subject, so a bare kernel judgement
/// `AssertEq<L, R>` — whose subject is unambiguously its first type argument —
/// is sugar for `L: AssertEq<R>`; any other subjectless predicate is rejected.
/// Empty argument fragments (a trailing comma, as in `AssertEq<A, B,>`) are
/// ignored when pairing the two arguments.
pub(crate) fn normalize_where_pred(pred: &TokenStream) -> Result<TokenStream, Error> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let span = toks.first().map(|t| t.span()).unwrap_or_else(Span::call_site);
    if has_subject_colon(&toks) {
        return Ok(pred.clone());
    }
    let bare = (|| {
        let (segs, idx) = leading_path(&toks)?;
        if segs.last()? != names::ASSERT_EQ {
            return None;
        }
        if angle_end(&toks, idx)? != toks.len() {
            return None;
        }
        let inner: TokenStream = toks[idx + 1..toks.len() - 1].iter().cloned().collect();
        let mut args: Vec<TokenStream> = split_commas(&inner)
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect();
        if args.len() != 2 {
            return None;
        }
        let rhs = args.pop()?;
        let lhs = args.pop()?;
        let path: TokenStream = toks[..idx].iter().cloned().collect();
        Some(quote! { #lhs: #path<#rhs> })
    })();
    bare.ok_or_else(|| {
        Error::new(
            span,
            "du_t3::program!: `where` predicates need a subject: write `Subject: Bound` (a bare `AssertEq<L, R>` is accepted as `L: AssertEq<R>`)",
        )
    })
}

/// Render explicit `where` predicates as (normalized) obligations.
pub(crate) fn where_obligs(preds: &[TokenStream]) -> Result<Vec<Oblig>, Error> {
    let mut out = Vec::new();
    for p in preds {
        out.push(Oblig {
            pred: normalize_where_pred(p)?,
        });
    }
    Ok(dedup_obligs(out))
}

/// Render the `PhantomData` tuple payload: `()` for 0 args, `a` for 1 arg,
/// `(a, b, ...)` otherwise.
pub(crate) fn phantom_tuple(args: &[TokenStream]) -> TokenStream {
    match args.len() {
        0 => quote! { () },
        1 => args[0].clone(),
        _ => quote! { (#(#args),*) },
    }
}

/// The lint allowances stamped on every emitted module, so `du_t3::program!`
/// definitions compile warning-free without crate-level `#![allow(...)]`:
/// DTT domain module names (`Nat`, `List`) are not snake case, emitted
/// associated items and generic parameters are not necessarily CamelCase, and
/// the public `Call` / projection aliases carry bounds. Lint levels are
/// inherited lexically, so every nested submodule (`formation`, `intro`,
/// `elim`, `conv`, `_match_k`, `_block_k`, `_struct_k`) is covered too.
pub(crate) fn module_allow() -> TokenStream {
    quote! { #[allow(non_snake_case, non_camel_case_types, type_alias_bounds)] }
}

/// Emit the uniform `pub mod formation` submodule shared by `zenum`,
/// `zstruct`, and `decl zfn`, including the `Dtt::Meta::Interface` and
/// `Dtt::IsDtt<Dtt::MetaKind::{Kind}>` registrations on `AsType`;
/// `where_clause` (empty or `where ...`) rides on the type former and its
/// impls.
pub(crate) fn emit_formation_mod(
    dom_str: &str,
    dom_span: Span,
    member_kind: &str,
    meta_kind: &str,
    decl: &TokenStream,
    names: &[TokenStream],
    where_clause: &TokenStream,
) -> TokenStream {
    let as_type = app(quote! { AsType }, names);
    let head = impl_head(decl);
    let kind_ident = Ident::new(meta_kind, dom_span);
    let as_type_struct = if names.is_empty() {
        quote_spanned! { dom_span =>
            #[doc = "The type former."]
            pub struct AsType #where_clause;
        }
    } else {
        let tuple = phantom_tuple(names);
        quote_spanned! { dom_span =>
            #[doc = "The type former, parameterized by the domain type parameters."]
            pub struct AsType<#decl>(::core::marker::PhantomData<fn() -> #tuple>) #where_clause;
        }
    };
    let as_type_impl = quote_spanned! { dom_span =>
        #[doc = "The former is a type."]
        #head Type for #as_type #where_clause {}

        #[doc = "The former carries its DTT meta-kind."]
        #head Dtt::Meta::Interface for #as_type #where_clause {
            type Kind = Dtt::MetaKind::#kind_ident;
        }

        #[doc = "The former registers with the uniform DTT discovery trait."]
        #head Dtt::IsDtt<Dtt::MetaKind::#kind_ident> for #as_type #where_clause {}
    };
    let formation_doc = format!(
        "The formation position of {dom_str}: the seal, the gate, and the type former."
    );
    let seal_mod_doc = format!("The domain seal — AsTrait points are exactly the {member_kind}.");
    let seal_trait_doc =
        format!("The seal trait: implemented only by this domain's {member_kind}.");
    quote_spanned! { dom_span =>
        #[doc = #formation_doc]
        pub mod formation {
            use super::*;

            #[doc = #seal_mod_doc]
            pub(super) mod seal {
                #[doc = #seal_trait_doc]
                pub trait Sealed {}
            }

            #[doc = "The pub+sealed gate: public to name, sealed to implement."]
            pub trait Gate: seal::Sealed {}

            #as_type_struct
            #as_type_impl
        }
    }
}
