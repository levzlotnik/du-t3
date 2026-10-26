//! The span discipline (full_project §`dtt-macros`: every minted item
//! carries its surface node's span — day one). `item` is the chokepoint:
//! items are minted through `quote_spanned!` at the span of the surface
//! node they lower (the zstruct node for the module tree, the member for
//! its ATBs/forwarders/aliases), so rustc reports emission errors at the
//! surface. Surface idents interpolated into an item keep their own, more
//! precise spans; only emitter-minted tokens (paths, punctuation) fall
//! back to the node's.

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

/// Stamp an item's tokens with the surface node's span.
pub(crate) fn item(span: Span, tokens: TokenStream) -> TokenStream {
    quote_spanned! { span => #tokens }
}
