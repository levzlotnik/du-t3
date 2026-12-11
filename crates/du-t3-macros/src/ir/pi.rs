//! First-class function-signature (`decl zfn`) IR under the `Expr` / `Eval`
//! + `HasElim<ApplyMatcher>` + `CanCall` ABI.

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::RetSpec;
use crate::ir::common::TypeParam;
use crate::syntax::LifetimeParam;

/// Complete IR of one `decl zfn` signature module.
pub struct PiSigSpec {
    /// Signature module name.
    pub name: Ident,
    /// Signature span.
    pub span: Span,
    /// Lifetime parameters, emitted before type parameters on every item.
    pub lifetimes: Vec<LifetimeParam>,
    /// `: Type` parameters (parameterize `AsType`, `Interface`, `AsTrait`, `Lambda`).
    pub type_params: Vec<TypeParam>,
    /// Non-`Type` term parameters (parameterize `Interface::Apply<...>`).
    pub term_params: Vec<TypeParam>,
    /// All parameters in declaration order (real names on `Input`).
    pub all_params: Vec<TypeParam>,
    /// Real-named `Input` associated type bounds in `Self::Name` form
    /// (omitting call-bearing param bounds per `selfify_param_bounds`).
    pub self_input_bounds: Vec<Option<TokenStream>>,
    /// Signature input obligations (B4 param-bound calls + user `where`) in
    /// plain form.
    pub input_plain_preds: Vec<Oblig>,
    /// Signature user `where` obligations in `Self::Name` form (for `ReturnCheck`).
    pub self_user_preds: Vec<Oblig>,
    /// Return specification (including any return-bound `CanCall` preconditions).
    pub ret: RetSpec,
}
