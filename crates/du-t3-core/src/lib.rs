//! `du_t3_core` — the minimal hand-written kernel of `du-t3` (never
//! macro-emitted).
//!
//! Rustc's trait solver is the entire type checker. This crate defines the
//! foundational syntax/evaluation and typing judgements (`Expr`, `HasEval`,
//! [`Eval`], `IsDefEq`, `Normalizes`, `Type`, `InferType`, `OfType`), the uniform
//! `Unit` domain (carrying the exact expanded `zenum Unit { Tt }` MLTT ABI so
//! match-exhaustiveness witnesses need no special case), the empty `Void`
//! domain with ex falso quodlibet, the self-hosted `Dtt` meta-domain
//! (`ExprKind`) for O(1) cross-crate discovery, and the `prelude` re-export
//! module that emitted modules and downstream crates import.
//!
//! # Usage
//!
//! ```
//! use du_t3_core::prelude::*;
//!
//! /// `Unit::AsType` is a type and `Unit::Tt` has type `Unit::AsType`.
//! fn unit_term_checks()
//! where
//!     Unit::AsType: Type,
//!     Unit::Tt: OfType<Unit::AsType> + Unit::Value + Unit::Expr,
//! {
//! }
//!
//! /// `Void::Absurd` eliminates any void value into any type (checked for an
//! /// abstract `V`, since no void value can be constructed).
//! fn ex_falso<T: Type, V: Void::Value>()
//! where
//!     Void::Absurd<T, V>: OfType<T>,
//! {
//! }
//!
//! /// The `Dtt::ExprKind` tags are canonical values of the meta-domain.
//! fn expr_kinds_check()
//! where
//!     Dtt::ExprKind::Zenum: Dtt::ExprKind::Value
//!         + Dtt::ExprKind::Expr
//!         + Dtt::ExprKind::IsDomainKind
//!         + OfType<Dtt::ExprKind::AsType>,
//! {
//! }
//!
//! fn main() {
//!     unit_term_checks();
//!     expr_kinds_check();
//! }
//! ```

#![no_std]
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

#[cfg(test)]
mod teeth;

/// Syntax: every canonical value, type former, unevaluated application,
/// match arm, attachment, and hole is an `Expr` carrying its syntactic
/// `Dtt::ExprKind`.
pub trait Expr {
    /// The syntactic expression kind (queryable before evaluation).
    type __DttExprKind: Dtt::ExprKind::Value;
}

/// Tier-0 evaluation: reduces an `Expr` to its output `__NF` (unbounded, so
/// bare Rust types like `u32` or `T: Clone` normalize cleanly too).
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not satisfy `HasEval`: this expression has no normal form (`__NF`)",
    label = "`{Self}` is not evaluable (`HasEval`)",
    note = "if `{Self}` is a named typed hole (`?name`), the program is unfinished: inspect it with `cargo du-t3 list-holes` and refine it with `cargo du-t3 fill-holes --fill <name>=<expr>`"
)]
pub trait HasEval: Expr {
    /// The evaluated output of `Self`.
    type __NF;
}

/// The evaluation projection alias: the evaluated output of `X`.
#[allow(type_alias_bounds)]
pub type Eval<X: HasEval> = <X as HasEval>::__NF;

/// Definitional equality: `Self: IsDefEq<Rhs>` holds iff both sides reduce
/// under `HasEval` to the same type, and exposes
/// `<Self as HasEval>::__NF == Eval<Rhs>` as an elaborated supertrait
/// equality.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not definitionally equal to `{Rhs}`: `IsDefEq` failed after normalization under `HasEval`",
    label = "`{Self}` does not satisfy `IsDefEq<{Rhs}>`",
    note = "both sides must reduce under `HasEval` to the same normal form; if either side is a named typed hole (`?name`), the program is unfinished: inspect it with `cargo du-t3 list-holes` and refine it with `cargo du-t3 fill-holes --fill <name>=<expr>`"
)]
pub trait IsDefEq<Rhs: HasEval>: HasEval<__NF = Eval<Rhs>> {}

/// The blanket witness: two evaluable expressions with equal outputs are
/// definitionally equal.
impl<L: HasEval, R: HasEval<__NF = Eval<L>>> IsDefEq<R> for L {}

/// Compile-time definitional equality assertion: compiles iff `L` and `R`
/// normalize to the same normal form under `HasEval`.
pub const fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

/// The sort of types: every type evaluates under `HasEval`. Open: any crate
/// may form types.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not satisfy `Type`: this expression is not a type former",
    label = "`{Self}` is not a type (`Type`)",
    note = "types are formed by domain `AsType` formers, `zenum` / `zstruct` / `decl zfn` signatures, and `Type`-bounded generics"
)]
pub trait Type: HasEval {}

/// The inference judgement (term-level): every typed expression carries its
/// `Type` syntactically without forcing evaluation of `Self`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not satisfy `InferType`: this expression carries no inferable type",
    label = "`{Self}` has no inferable type (`InferType`)",
    note = "if `{Self}` is a named typed hole (`?name`), the program is unfinished: inspect it with `cargo du-t3 list-holes` and refine it with `cargo du-t3 fill-holes --fill <name>=<expr>`"
)]
pub trait InferType: Expr {
    /// The type of `Self`.
    type Type: Type;
}

/// Tier-1 typed normalization: `Self` infers a `Type` and evaluates under
/// `HasEval` to a typed, idempotent normal form (`Eval<Eval<Self>> == Eval<Self>`).
/// Subject reduction (`Eval<Self>::Type == T == Self::Type`) is enforced by
/// [`OfType<T>`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not satisfy `Normalizes`: this expression does not infer a type and evaluate to a typed idempotent normal form",
    label = "`{Self}` does not normalize cleanly (`Normalizes`)",
    note = "a normalizing expression infers a type and evaluates to a typed idempotent normal form"
)]
pub trait Normalizes:
    InferType + HasEval<__NF: InferType + HasEval<__NF = Eval<Self>>>
{
}

/// Blanket witness for `Normalizes`.
impl<X> Normalizes for X where
    X: InferType + HasEval<__NF: InferType + HasEval<__NF = Eval<X>>>
{
}

/// The polymorphic value judgement: `Self` is a normalizing term whose
/// syntactic type and evaluated normal form's type are both definitionally
/// equal to `T` (subject reduction).
///
/// # Subject-reduction non-vacuity
///
/// A hand-written [`Expr`] whose syntactic [`InferType::Type`] is
/// `Unit::AsType` but whose [`HasEval::__NF`] has type `Void::AsType` must NOT
/// satisfy `OfType<Unit::AsType>`:
///
/// ```compile_fail
/// use du_t3_core::prelude::*;
///
/// struct BadNf;
/// impl Expr for BadNf {
///     type __DttExprKind = Dtt::ExprKind::ZenumCtor<Void::AsType>;
/// }
/// impl HasEval for BadNf {
///     type __NF = Self;
/// }
/// impl InferType for BadNf {
///     type Type = Void::AsType;
/// }
///
/// struct BadTerm;
/// impl Expr for BadTerm {
///     type __DttExprKind = Dtt::ExprKind::ZenumCtor<Unit::AsType>;
/// }
/// impl HasEval for BadTerm {
///     type __NF = BadNf;
/// }
/// impl InferType for BadTerm {
///     type Type = Unit::AsType;
/// }
///
/// fn require<X: OfType<Unit::AsType>>() {}
/// fn main() {
///     require::<BadTerm>();
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not satisfy `OfType`: the inferred type of this expression is not the target type",
    label = "`{Self}` does not inhabit the target type (`OfType`)",
    note = "check that the inferred type of the term and its normal form both reduce to the same normal form as the target type"
)]
pub trait OfType<T: Type>:
    Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>
{
}

/// Every normalizing term whose inferred type and normal form's inferred type
/// are both definitionally equal to `T` satisfies `OfType<T>`.
impl<X: Normalizes, T: Type> OfType<T> for X
where
    X::Type: IsDefEq<T>,
    <X::__NF as InferType>::Type: IsDefEq<T>,
{
}

/// The unit domain: the motive of match-exhaustiveness witnesses, carried
/// through the full expanded `zenum Unit { Tt }` MLTT ABI so the kernel itself
/// exhibits the domain contract emitted by `program!`.
#[path = "unit.rs"]
pub mod Unit;

/// The empty domain: full expanded `zenum Void {}` MLTT ABI plus ex falso
/// quodlibet (`Void::Absurd<T, V>`). `intro` has no constructors, `conv` is
/// empty, `Matcher` carries zero constructor arms, and `Value` / `Expr`
/// are uninhabited.
#[path = "void.rs"]
pub mod Void;

/// The boolean kernel domain (`zenum TBool { True, False }` MLTT ABI plus
/// logical connectives, conditionals, and `const` reification).
#[path = "t_bool/mod.rs"]
pub mod TBool;

/// The self-hosted DTT meta-domain: hand-written relational `ExprKind`
/// (`zenum`) and the core judgement re-exports.
#[path = "dtt/mod.rs"]
pub mod Dtt;

/// The kernel prelude: the single import every emitted module and user crate
/// relies on, so emitted bounds spell the judgement names bare and match
/// witnesses reach `Unit`, `Void`, and `Dtt`.
pub mod prelude {
    pub use crate::{
        Dtt, Eval, Expr, HasEval, InferType, IsDefEq, Normalizes, OfType, TBool, Type, Unit, Void,
        assert_defeq,
    };
}
