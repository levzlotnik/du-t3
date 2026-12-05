//! Module-attached `impl Dom { ... }` blocks: the block itself, the macro and
//! `zfn` items it can carry, and pass-through Rust items.

use proc_macro2::{Ident, Span, TokenStream};

use super::params::{LifetimeParam, Param};
use super::zfn::Zfn;

/// A module-attached `impl Dom { ... }` block. Its items merge into the
/// `pub mod Dom` of the `zenum` or `zstruct` declared in the same
/// `program!` block, in declaration order.
#[derive(Clone)]
pub struct ImplBlock {
    /// Span of the `impl` keyword.
    pub span: Span,
    /// Impl-level lifetime parameters (`impl<'a, ...>`), prepended to the
    /// lifetime list of every associated `zfn`.
    pub lifetimes: Vec<LifetimeParam>,
    /// Impl-level parameters (`impl<T: Type, ...>`), prepended to the
    /// telescope of every associated `zfn`.
    pub params: Vec<Param>,
    /// The target domain name.
    pub target: Ident,
    /// Domain arguments written after the target (`impl Vec<T, N = K>` gives
    /// `[T, N = K]`); they instantiate the receiver bound of `Self`.
    pub target_args: Vec<TokenStream>,
    /// The block's items, in declaration order.
    pub items: Vec<ImplItem>,
}

/// One item inside an `impl Dom { ... }` block.
#[derive(Clone)]
pub enum ImplItem {
    /// A module-attached `[pub] macro_rules! name { ... }`.
    Macro(MacroDef),
    /// An associated clause-function (`zfn` / `zfn as Sig`).
    Zfn(Zfn),
    /// An ordinary Rust item, passed through verbatim into `pub mod Dom`.
    Rust(RustItem),
}

/// A `[pub] macro_rules! name { rules }` inside `impl Dom { ... }`.
#[derive(Clone)]
pub struct MacroDef {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// Whether the macro is declared `pub` (re-exported from `Dom` and
    /// usable from other crates).
    pub is_pub: bool,
    /// The macro name.
    pub name: Ident,
    /// The rule body inside the braces, verbatim.
    pub body: TokenStream,
}

/// An ordinary Rust item inside `impl Dom { ... }`, emitted verbatim.
#[derive(Clone)]
pub struct RustItem {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// The item tokens from its first keyword through its body or `;`.
    pub tokens: TokenStream,
}
