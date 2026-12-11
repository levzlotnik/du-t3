//! IR for ad-hoc signature attachments:
//! `impl<...> [Name =] Zfn<...> as Sig<'a..., TypeCell = Expr>(TermCell, ...) [where ...];`

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::common::TypeParam;
use crate::syntax::LifetimeParam;

/// Complete lowered IR of one ad-hoc signature attachment.
pub struct AttachSpec {
    /// Leading surface attributes (doc comments included).
    pub attrs: TokenStream,
    /// Span of the `impl` keyword.
    pub span: Span,
    /// Unique local adapter struct name (`_Attach_<Zfn>_<Sig>_<hash>`).
    pub adapter_name: Ident,
    /// Optional local handle struct name (`Name = ...`).
    pub handle: Option<Ident>,
    /// Lifetime parameters declared on `impl<'a, ...>`.
    pub lifetimes: Vec<LifetimeParam>,
    /// Interface-level parameters (all `impl` params not bound as term cells).
    pub iface_params: Vec<TypeParam>,
    /// Term-cell parameters in `Sig::Interface::Apply<...>` order.
    pub term_params: Vec<TypeParam>,
    /// All parameters (`iface_params` followed by `term_params`) for `_Attach<...>`.
    pub all_params: Vec<TypeParam>,
    /// Target `zfn` module path.
    pub zfn_path: TokenStream,
    /// Arguments passed to `Zfn::Call<...>` / `Zfn::CanCall<...>`.
    pub zfn_args: Vec<TokenStream>,
    /// Target `decl zfn` signature module path.
    pub sig_path: TokenStream,
    /// Lifetimes passed to `Sig::Input` / `Sig::ReturnCheck` / `Sig::Interface`.
    pub sig_lifetimes: Vec<TokenStream>,
    /// Arguments passed to `Sig::Interface<...>` and `Sig::ApplyAsType<...>`
    /// (`sig_lifetimes` followed by the `TypeCell = Expr` RHS expressions).
    pub sig_iface_args: Vec<TokenStream>,
    /// Assignments `type Cell = Expr;` inside `impl Sig::Input for _Attach`.
    pub sig_input_assigns: Vec<(Ident, TokenStream)>,
    /// B4 param-bound call obligations on `all_params` (ride `_Attach`,
    /// `Expr`/`InferType`/`Input`, and `Interface::Apply`).
    pub apply_preds: Vec<Oblig>,
    /// User `where` obligations + `zfn_args` call obligations + `(): Zfn::CanCall<zfn_args>`
    /// (ride `impl Eval for _Attach` and `impl Sig::ReturnCheck for _Attach`).
    pub eval_preds: Vec<Oblig>,
}
