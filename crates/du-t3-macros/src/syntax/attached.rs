//! Module-attached `impl Dom { ... }` blocks: the block itself, the macro and
//! `zfn` items it can carry, and pass-through Rust items.

use proc_macro2::{Ident, Span, TokenStream};

use super::params::{LifetimeParam, Param};
use super::zfn::Zfn;

/// The kind tag of a DTT domain attachment block: `impl zenum Dom { ... }`
/// versus `impl zstruct Dom { ... }`. The tag is required (single-token
/// lookahead, zero heuristics): an untagged `impl ...` is always a regular
/// Rust impl (`Item::RustImpl`), never a domain attachment.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImplKind {
    /// `impl[<...>] zenum Dom[<...>] { ... }` — attaches to a `zenum`.
    Zenum,
    /// `impl[<...>] zstruct Dom[<...>] { ... }` — attaches to a `zstruct`.
    Zstruct,
}

/// A module-attached `impl zenum|zstruct Dom { ... }` block. Its items merge
/// into the `pub mod Dom` of the `zenum` or `zstruct` of the matching kind
/// declared in the same `program!` block, in declaration order.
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
    /// The kind tag (`zenum` / `zstruct`) that disambiguates the attachment.
    pub kind: ImplKind,
    /// The target domain name.
    pub target: Ident,
    /// Domain arguments written after the target (`impl zenum Vec<T, N = K>`
    /// gives `[T, N = K]`); they instantiate the receiver bound of `Self`.
    pub target_args: Vec<TokenStream>,
    /// The block's items, in declaration order.
    pub items: Vec<ImplItem>,
}

/// A regular Rust `impl` block directly inside `du_t3::program!`:
/// `impl[<...>] Header { body }` where `Header` is not preceded by a
/// `zenum` / `zstruct` / `zfn` kind tag. Its DTT surface syntax (`:=`,
/// `Eval<L> = R`, and `zfn`-call bounds/UFCS) is rewritten while all plain
/// Rust tokens pass through verbatim.
#[derive(Clone)]
pub struct RustImpl {
    /// Span of the `impl` keyword.
    pub span: Span,
    /// Leading attributes (doc comments and optional `unsafe` prefix included).
    pub attrs: TokenStream,
    /// Everything between the `impl` keyword and the `{ ... }` body, verbatim
    /// (generic list `<...>`, self type, and optional `for Target`).
    pub header: TokenStream,
    /// The body inside the braces, verbatim.
    pub body: TokenStream,
}

/// A regular Rust free function directly inside `du_t3::program!`:
/// `fn name<Args>(params) -> Ret where Preds { body }`, with any leading
/// visibility and modifiers (`pub`, `unsafe`, `async`, `const`, `extern "C"`).
/// Its DTT surface syntax (`:=`, `Eval<L> = R`, and `zfn`-call bounds/UFCS)
/// is rewritten while all plain Rust tokens pass through verbatim.
#[derive(Clone)]
pub struct RustFn {
    /// Span of the item's first token.
    pub span: Span,
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// Everything from the start of the item (visibility, modifiers, `fn`,
    /// name, generic list, parameters, return type, and `where` clause) up to
    /// the `{ ... }` body, verbatim.
    pub header: TokenStream,
    /// The body inside the braces, verbatim.
    pub body: TokenStream,
}

/// One item inside an `impl Dom { ... }` block.
#[derive(Clone)]
pub enum ImplItem {
    /// A module-attached `[pub] macro_rules! name { ... }`.
    Macro(MacroDef),
    /// An associated clause-function (`zfn`).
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
