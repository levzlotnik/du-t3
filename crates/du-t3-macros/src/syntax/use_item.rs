//! Kind-tagged `use` items inside `du_t3::program!` (`[pub] use zfn|ctor|zenum|zstruct|(decl zfn) ...;`).

use proc_macro2::{Ident, Span};

/// Item kind tag on a `program!` import.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UseKind {
    /// A clause-function (`zfn`), re-exporting `{Name, Name__CanCall, Name__LocalEval, Name__Lambda}`.
    Zfn,
    /// A domain constructor (`ctor`), re-exporting `{Name, Name__CanCall, Name__Lambda}`.
    Ctor,
    /// A declared Pi signature (`decl zfn`).
    DeclZfn,
    /// An inductive domain (`zenum`).
    Zenum,
    /// A record domain (`zstruct`).
    Zstruct,
}

/// One flattened leaf of a kind-tagged `use` tree.
#[derive(Clone)]
pub struct UseLeaf {
    /// Whether the path began with a leading `::`.
    pub leading_colon: bool,
    /// Module path segments preceding the imported item name.
    pub prefix: Vec<Ident>,
    /// Imported item name.
    pub name: Ident,
    /// Optional alias (`as Foo` or `as _`).
    pub alias: Option<Ident>,
}

/// A top-level `[pub] use <kind> <tree>;` item inside `program!`.
#[derive(Clone)]
pub struct UseItem {
    /// Whether `pub` was written before `use`.
    pub is_pub: bool,
    /// Kind tag (`zfn`, `ctor`, `decl zfn`, `zenum`, `zstruct`).
    pub kind: UseKind,
    /// Flattened imported leaves in declaration order.
    pub leaves: Vec<UseLeaf>,
    /// Span of the `use` keyword.
    pub span: Span,
}
