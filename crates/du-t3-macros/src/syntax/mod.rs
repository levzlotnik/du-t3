//! The surface AST for `program!`: `zenum`, `zstruct`, `decl zfn`, `zfn`,
//! Pi signature attachments (`impl zfn Sig { ... } for ...;`), and
//! module-attached `impl Dom { ... }` blocks.

mod attach;
mod attached;
mod domain;
mod params;
mod use_item;
mod zfn;

pub use attach::Attach;
pub use attached::{ImplBlock, ImplItem, ImplKind, MacroDef, RustFn, RustImpl, RustItem};
pub use domain::{Ctor, CtorField, DeclZfn, StructItem, Zenum, Zstruct};
pub use params::{Arg, LifetimeParam, Param};
pub use use_item::{ExternItem, UseItem, UseKind, UseLeaf};
pub use zfn::{Arm, Body, Let, LitItem, Match, StructLit, Zfn};

/// A top-level item inside a `program! { ... }` block.
#[derive(Clone)]
pub enum Item {
    /// A kind-tagged import: `[pub] use <tree>;` with `is zfn|ctor|zenum|zstruct|decl zfn`.
    Use(UseItem),
    /// A kind-tagged external declaration: `extern <tree>;` with `is zfn|zstruct|decl zfn`.
    Extern(ExternItem),
    /// An inductive domain: `zenum Name<T: Type> { Ctors }`.
    Zenum(Zenum),
    /// A record domain: `zstruct Name<T: Type> { items }`.
    Zstruct(Zstruct),
    /// A declared function signature: `decl zfn Name<Args>: Ret;`.
    DeclZfn(DeclZfn),
    /// A standalone clause-function: `zfn Name<Args>: Ret { body }`.
    Zfn(Zfn),
    /// A module-attached block: `impl[<...>] zenum|zstruct Dom<Args...> { items }`,
    /// merged into the `zenum` / `zstruct` of the matching kind declared in the
    /// same `program!` block.
    Impl(ImplBlock),
    /// A Pi attachment: `impl[<...>] zfn Sig { ... } for TargetExpr;`.
    Attach(Attach),
    /// A regular Rust `impl` block: `[unsafe] impl[<...>] Header { body }` with no
    /// `zenum` / `zstruct` / `zfn` kind tag.
    RustImpl(RustImpl),
    /// A regular Rust free function: `fn name<Args>(..) -> Ret where .. { body }`.
    RustFn(RustFn),
}
