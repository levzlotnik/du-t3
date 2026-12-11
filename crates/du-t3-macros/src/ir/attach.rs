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
    /// Unique local adapter submodule name (`pi_<hash>`).
    pub pi_mod_name: Ident,
    /// Optional local handle struct name (`Name = ...`).
    pub handle: Option<Ident>,
    /// Lifetime parameters declared on `impl<'a, ...>`.
    pub lifetimes: Vec<LifetimeParam>,
    /// Interface-level parameters (all `impl` params not bound as term cells).
    pub iface_params: Vec<TypeParam>,
    /// Term-cell parameters in `Sig::Interface::Apply<...>` order.
    pub term_params: Vec<TypeParam>,
    /// All parameters (`iface_params` followed by `term_params`) for `Adapter<...>`.
    pub all_params: Vec<TypeParam>,
    /// Target `zfn` path segments (used for `adapters` module placement).
    pub zfn_segments: Vec<Ident>,
    /// Target `zfn` module path.
    pub zfn_path: TokenStream,
    /// Arguments passed to `Zfn::Call<...>` / `Zfn::CanCall<...>`.
    pub zfn_args: Vec<TokenStream>,
    /// Target `decl zfn` signature path segments (used for `adapters` placement).
    pub sig_segments: Vec<Ident>,
    /// Target `decl zfn` signature module path.
    pub sig_path: TokenStream,
    /// Lifetimes passed to `Sig::Input` / `Sig::ReturnCheck` / `Sig::Interface`.
    pub sig_lifetimes: Vec<TokenStream>,
    /// Arguments passed to `Sig::Interface<...>`, `Sig::AsType<...>`, and
    /// `Sig::ApplyAsType<...>` (`sig_lifetimes` followed by the `TypeCell = Expr`
    /// RHS expressions).
    pub sig_iface_args: Vec<TokenStream>,
    /// Assignments `type Cell = Expr;` inside `impl Sig::Input for Adapter`.
    pub sig_input_assigns: Vec<(Ident, TokenStream)>,
    /// Call obligations from `iface_params` bounds and `TypeCell = Expr` RHS
    /// expressions (ride `impl ... Sig::Interface for Target`).
    pub iface_preds: Vec<Oblig>,
    /// B4 param-bound call obligations on `all_params` plus `TypeCell = Expr`
    /// calls (ride `Adapter`, `Expr`, `InferType`, and `Sig::Input`).
    pub apply_preds: Vec<Oblig>,
    /// Term-param-dependent subset of `apply_preds` (not already in `iface_preds`)
    /// riding `type Apply<...> = Adapter<...> where ...;`.
    pub gat_apply_preds: Vec<Oblig>,
    /// User `where` obligations + `zfn_args` call obligations + `(): Zfn::CanCall<zfn_args>`
    /// (ride `impl Eval for Adapter` and `impl Sig::ReturnCheck for Adapter`).
    pub eval_preds: Vec<Oblig>,
}
