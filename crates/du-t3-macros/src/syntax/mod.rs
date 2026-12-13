//! The surface AST for `program!`: `zenum`, `zstruct`, `decl zfn`, `zfn`,
//! ad-hoc signature attachments (`impl<...> [Name =] Zfn<...> as Sig...;`),
//! and module-attached `impl Dom { ... }` blocks.

mod attach;
mod attached;
mod domain;
mod params;
mod zfn;

pub use attach::{Attach, TermCellBinding, TypeCellBinding};
pub use attached::{ImplBlock, ImplItem, MacroDef, RustItem};
pub use domain::{Ctor, CtorField, DeclZfn, StructItem, Zenum, Zstruct};
pub use params::{Arg, LifetimeParam, Param, Telescope};
pub use zfn::{Arm, Body, Let, LitItem, Match, StructLit, Zfn};

/// A top-level item inside a `program! { ... }` block.
#[derive(Clone)]
pub enum Item {
    /// An inductive domain: `zenum Name<T: Type> { Ctors }`.
    Zenum(Zenum),
    /// A record domain: `zstruct Name<T: Type> { items }`.
    Zstruct(Zstruct),
    /// A declared function signature: `decl zfn Name<Args>: Ret;`.
    DeclZfn(DeclZfn),
    /// A standalone clause-function: `zfn Name<Args>: Ret { body }`.
    Zfn(Zfn),
    /// A module-attached block: `impl<Params...> Dom<Args...> { items }`,
    /// merged into the `zenum` / `zstruct` of the same name.
    Impl(ImplBlock),
    /// An ad-hoc attachment: `impl<...> [Name =] Zfn<...> as Sig<...>(...) [where ...];`.
    Attach(Attach),
}
