//! Kind-tagged `use` and `extern` items inside `du_t3::program!`
//! (`[pub] use <tree>;` and `extern <tree>;` with `is zfn|ctor|zenum|zstruct|decl zfn`).

use proc_macro2::{Ident, Span};

/// Item kind tag on a `program!` `use` or `extern` leaf.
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

impl UseKind {
    /// Surface spelling of this kind tag for diagnostics.
    pub fn display_name(self) -> &'static str {
        match self {
            UseKind::Zfn => "zfn",
            UseKind::Ctor => "ctor",
            UseKind::DeclZfn => "decl zfn",
            UseKind::Zenum => "zenum",
            UseKind::Zstruct => "zstruct",
        }
    }
}

/// One flattened leaf of a kind-tagged `use` or `extern` tree.
#[derive(Clone)]
pub struct UseLeaf {
    /// Whether the path began with a leading `::`.
    pub leading_colon: bool,
    /// Module path segments preceding the referenced item name.
    pub prefix: Vec<Ident>,
    /// Referenced item name.
    pub name: Ident,
    /// Item kind tag (`zfn`, `ctor`, `decl zfn`, `zenum`, `zstruct`).
    pub kind: UseKind,
    /// Optional alias (`as Foo`); always `None` on `extern` items.
    pub alias: Option<Ident>,
    /// Span of this leaf item for diagnostics.
    pub span: Span,
}

/// A top-level `[pub] use <tree>;` import inside `program!`.
#[derive(Clone)]
pub struct UseItem {
    /// Whether `pub` was written before `use`.
    pub is_pub: bool,
    /// Flattened imported leaves in declaration order.
    pub leaves: Vec<UseLeaf>,
}

/// A top-level `extern <tree>;` declaration inside `program!`, registering
/// already-in-scope `zfn`, `zstruct`, or `decl zfn` paths without emitting
/// any Rust `use` statements.
#[derive(Clone)]
pub struct ExternItem {
    /// Flattened external leaves in declaration order.
    pub leaves: Vec<UseLeaf>,
}
