//! The single writer of the `__DTT_META` key and the DTT discovery markers on
//! lowered clause-function bodies, compute blocks, and struct-literal carriers.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote_spanned;

use crate::convention::names;
use crate::emit::zfn::ctx::Form;

/// Emit the `__DTT_META` metadata constant for one lowered module, anchored
/// at the module's span.
pub fn meta_const(span: Span, meta: &str) -> TokenStream {
    let key = Ident::new(names::DTT_META, span);
    quote_spanned! { span =>
        #[doc(hidden)]
        pub const #key: &str = #meta;
    }
}

/// Emit the uniform `Dtt::Meta::Interface` + `Dtt::IsDtt<Dtt::MetaKind::Zfn>`
/// registration on `Body` for both standalone `zfn` and `zfn as Sig`.
pub fn zfn_marker(span: Span) -> TokenStream {
    quote_spanned! { span =>
        #[doc = "The body carries its DTT meta-kind."]
        impl Dtt::Meta::Interface for Body {
            type Kind = Dtt::MetaKind::Zfn;
        }

        #[doc = "The body registers with the uniform DTT discovery trait."]
        impl Dtt::IsDtt<Dtt::MetaKind::Zfn> for Body {}
    }
}

/// Format the `__DTT_META` string for a top-level `zfn` or `zfn as Sig`.
pub fn top_zfn_meta(form: &Form, scrut_slot: Option<usize>, atb_names: &[String]) -> String {
    let mut s = match form.sig() {
        Some(segs) => {
            let p = segs
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join("::");
            format!("kind=zfn_as;sig={p}")
        }
        None => "kind=zfn".to_string(),
    };
    if let Some(slot) = scrut_slot {
        s.push_str(&format!(";scrut_slot={slot}"));
    }
    s.push_str(&atb_suffix(atb_names));
    s
}

/// The `;atbs=a,b` metadata suffix for an index-binding set, or empty.
pub fn atb_suffix(atb_names: &[String]) -> String {
    if atb_names.is_empty() {
        String::new()
    } else {
        format!(";atbs={}", atb_names.join(","))
    }
}

/// The metadata of a nested `_match_k` whose scrutinee is an ambient
/// identifier.
pub fn nested_match_meta(scrut: &str, slot: usize, atb_names: &[String]) -> String {
    format!(
        "kind=match;mode=nested;scrut={scrut};scrut_slot={slot}{}",
        atb_suffix(atb_names)
    )
}

/// The metadata of a nested `_match_k` whose scrutinee is an arbitrary
/// expression.
pub fn expr_match_meta(scrut: &str, slot: usize, atb_names: &[String]) -> String {
    format!(
        "kind=match;mode=expr_scrut;scrut={scrut};scrut_slot={slot}{}",
        atb_suffix(atb_names)
    )
}

/// The metadata of a `_block_k` compute block.
pub fn block_meta(let_names: &[Ident]) -> String {
    let csv = let_names
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    format!("kind=block;lets={csv}")
}

/// The metadata of a `_struct_k` struct-literal carrier.
pub fn struct_lit_meta(dom_str: &str) -> String {
    format!("kind=struct_lit;dom={dom_str}")
}
