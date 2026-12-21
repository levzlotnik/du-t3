//! Syntax AST for Pi signature attachments:
//! `impl[<Generics...>] zfn SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgNames...>] for [Adapter =] TargetExpr [where ...];`

use proc_macro2::{Ident, Span, TokenStream};

use super::params::{LifetimeParam, Param};

/// One Pi signature attachment.
#[derive(Clone)]
pub struct Attach {
    /// Leading attributes (doc comments included).
    pub attrs: TokenStream,
    /// Span of the `impl` keyword.
    pub span: Span,
    /// Generic lifetime parameters on `impl<...>`.
    pub lifetimes: Vec<LifetimeParam>,
    /// Generic type parameters on `impl<...>`.
    pub params: Vec<Param>,
    /// Target Pi signature path (`TFn`, `du_t3::std::TFn`, `AppendSig`, ...).
    pub sig_path: Vec<Ident>,
    /// Signature `{ TArg = Expr, ... }` assignments (in positional order of `TArgs`).
    pub sig_targs: Vec<(Option<Ident>, TokenStream)>,
    /// Optional `: <Idx = Expr, ...>` assignments for indexed Pi signatures.
    pub sig_indices: Vec<(Ident, TokenStream)>,
    /// Applied argument names `<X, ...>` bound by `type Apply<...>`.
    pub iarg_names: Vec<Ident>,
    /// Optional named adapter handle (`Adapter = Expr`) for partial application / local adapters.
    pub adapter: Option<Ident>,
    /// Leading path of the target expression (`Double`, `TVec::Append`, ...).
    pub target_path: Vec<Ident>,
    /// Full target expression tokens (e.g. `Double<X>`, `TVec::Append<T, V1, V2>`, `TNat::Add<TNat::lit!(1), N>`).
    pub target_expr: TokenStream,
    /// Optional trailing `where` predicates.
    pub where_preds: Vec<TokenStream>,
}
