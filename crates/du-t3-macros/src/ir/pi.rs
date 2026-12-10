//! First-class function-signature (`decl zfn`) and implementation (`zfn as Sig`)
//! IR under the `Eval`-free positional-`Input` + `CanCall` ABI.

use proc_macro2::{Ident, Span, TokenStream};

use crate::analyze::Oblig;
use crate::ir::cascade::{CascadeBody, ChildMod, RetSpec};
use crate::ir::common::{ScopeNesting, TypeParam};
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
    /// Non-`Type` term parameters (parameterize `Interface::InputArgs<...>`).
    pub term_params: Vec<TypeParam>,
    /// All parameters in declaration order (mapped to `_0, _1, ...` on `Input`).
    pub all_params: Vec<TypeParam>,
    /// Positional `Input` associated type bounds in `Self::_i` form.
    pub self_input_bounds: Vec<Option<TokenStream>>,
    /// Return bound in `Self::_i` form.
    pub self_ret: TokenStream,
    /// Signature obligations in `Self::_i` form (for `Input` and `Domain`).
    pub self_preds: Vec<Oblig>,
    /// Signature obligations in plain form (for `InInput`, `InDomain`, `Interface`, `AsTrait`, `Apply`).
    pub plain_preds: Vec<Oblig>,
}

/// Complete IR of one `zfn as Sig[<Args...>]` module.
pub struct PiImplSpec {
    /// Leading surface attributes (doc comments included).
    pub attrs: TokenStream,
    /// Module name.
    pub name: Ident,
    /// Module span.
    pub span: Span,
    /// Module nesting (top-level vs inside `impl Dom`).
    pub nesting: ScopeNesting,
    /// Leading `use ...;` items.
    pub uses: Vec<TokenStream>,
    /// `__DTT_META` string.
    pub meta: String,
    /// Signature module path (`NatOp`, `ListBinOp`, `TFn`, ...).
    pub sig_path: TokenStream,
    /// Lifetime parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// Type parameters of `impl<...> Sig::Interface<...> for Witness` and `AsTerm<...>`.
    pub iface_impl_params: Vec<TypeParam>,
    /// Arguments passed to `Sig::Interface<...>` and `Sig::Lambda<..., Witness>`
    /// (lifetimes followed by type args).
    pub sig_type_args: Vec<TokenStream>,
    /// Pinned positional `Sig::Input` equalities (`_i = TypeArg`) on local
    /// `ImplCompute: Sig::Input<...>` (populated for specialized `zfn as Sig<A, B>`).
    pub pinned_sig_args: Vec<(Ident, TokenStream)>,
    /// Term parameters of `Sig::Interface::InputArgs<...>`.
    pub term_params: Vec<TypeParam>,
    /// All type parameters of the local `InputArgs<...>`, `Carrier<...>`,
    /// `CanCall<...>`, and `Call<...>`.
    pub input_args_params: Vec<TypeParam>,
    /// Positional assignments `type _i = ...;` inside `impl Sig::Input for InputArgs`.
    pub sig_input_assigns: Vec<(Ident, TokenStream)>,
    /// Positional equalities `_i = ...` inside `CanCall`'s `Carrier<..., In: Sig::Domain<...>>`.
    pub sig_domain_eqs: Vec<(Ident, TokenStream)>,
    /// Full argument list for `Sig::InDomain<...>` (lifetimes + all positional args).
    pub sig_in_domain_args: Vec<TokenStream>,
    /// B4 input-bound call obligations in plain form (for `InputArgs`, `Sig::Input`, `Carrier`).
    pub input_plain_preds: Vec<Oblig>,
    /// Explicit user `where` predicates (plain form; ride on `ImplCompute` impl,
    /// `Sig::Domain` impl, `CanCall`, and `Call` — NEVER on `Interface::InputArgs`!).
    pub user_plain_preds: Vec<Oblig>,
    /// Return specification (self_bound in `Self::_i` form, call_bound in plain form).
    pub ret: RetSpec,
    /// Computation body (`Direct` or `Match`).
    pub body: CascadeBody,
    /// Sibling child modules (`_block_k`, `_struct_k`, nested `_match_k`).
    pub child_mods: Vec<ChildMod>,
}
