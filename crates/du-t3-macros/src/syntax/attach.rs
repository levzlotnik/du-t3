//! Syntax AST for ad-hoc signature attachments:
//! `impl<...> [Name =] Zfn<...> as Sig<'a..., TypeCell = Expr>(TermCell, ...) [where ...];`

use proc_macro2::{Ident, Span, TokenStream};

use super::params::{LifetimeParam, Param};

/// One `TypeCell = Expr` binding in `as Sig<TypeCell = Expr>(...)`.
#[derive(Clone)]
pub struct TypeCellBinding {
    /// Name of the `: Type` cell in `Sig::Input`.
    pub cell: Ident,
    /// Expression bound to that cell.
    pub expr: TokenStream,
}

/// One term cell entry in `as Sig<...>(TermCell [= Param], ...)`.
#[derive(Clone)]
pub struct TermCellBinding {
    /// Name of the term cell in `Sig::Input`.
    pub cell: Ident,
    /// Parameter name in `impl<...>` assigned to this cell.
    pub param: Ident,
}

/// An ad-hoc attachment wiring a standalone `zfn` (or partial application) to
/// a `decl zfn` signature.
#[derive(Clone)]
pub struct Attach {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// Span of the `impl` keyword.
    pub span: Span,
    /// Lifetime parameters declared on `impl<'a, ...>`.
    pub lifetimes: Vec<LifetimeParam>,
    /// Type/term parameters declared on `impl<...>`.
    pub params: Vec<Param>,
    /// Optional local handle struct name (`Name = ...`) for partial
    /// application or upstream-to-upstream orphan-safe attachments.
    pub handle: Option<Ident>,
    /// Target `zfn` path segments.
    pub zfn_path: Vec<Ident>,
    /// Arguments passed to `Zfn::Call<...>` / `Zfn::CanCall<...>`.
    pub zfn_args: Vec<TokenStream>,
    /// Target `decl zfn` signature path segments.
    pub sig_path: Vec<Ident>,
    /// Lifetimes passed to `Sig<'a..., ...>`.
    pub sig_lifetimes: Vec<TokenStream>,
    /// `TypeCell = Expr` bindings on `Sig`.
    pub type_bindings: Vec<TypeCellBinding>,
    /// Term cell bindings in `(...)` matching `Sig::Interface::Apply<...>` order.
    pub term_bindings: Vec<TermCellBinding>,
    /// Explicit trailing `where` predicates.
    pub where_preds: Vec<TokenStream>,
}
