//! `du_t3_core` — the minimal hand-written kernel of `du-t3` (never
//! macro-emitted).
//!
//! Rustc's trait solver is the entire type checker. This crate defines the
//! foundational syntax/evaluation and typing judgements (`Expr`, `Eval`,
//! `IsDefEq`, `Type`, `InferType`, `TypeCheck`), the uniform `Unit` domain
//! (carrying the exact expanded `zenum Unit { Tt }` ABI so match-exhaustiveness
//! witnesses need no special case), the empty `Void` domain with ex falso
//! quodlibet, the self-hosted `Dtt` meta-domain (`ExprKind`, `MetaKind`,
//! `Meta`, `IsDtt`, `IsDttTerm`) for O(1) cross-crate discovery in
//! `du-t3-driver`, and the `prelude` re-export module that emitted modules and
//! downstream crates import.
//!
//! # Usage
//!
//! ```
//! use du_t3_core::prelude::*;
//!
//! /// `Unit::AsType` is a type and `Unit::Tt` checks against it.
//! fn unit_term_checks()
//! where
//!     Unit::AsType: Type,
//!     Unit::Tt: TypeCheck<Unit::AsType> + Unit::AsTrait,
//! {
//! }
//!
//! /// `Void::Absurd` eliminates any void point into any type (checked for an
//! /// abstract `V`, since no void point can be constructed).
//! fn ex_falso<T: Type, V: Void::AsTrait>()
//! where
//!     Void::Absurd<T, V>: TypeCheck<T>,
//! {
//! }
//!
//! /// The `Dtt` kind tags are points of the meta-domain.
//! fn meta_kinds_check()
//! where
//!     Dtt::MetaKind::Zenum: Dtt::MetaKind::AsTrait + TypeCheck<Dtt::MetaKind::AsType>,
//! {
//! }
//!
//! fn main() {
//!     unit_term_checks();
//!     meta_kinds_check();
//! }
//! ```

#![allow(non_snake_case, type_alias_bounds)]

mod teeth;

/// Syntax: every canonical value, type former, unevaluated application,
/// match arm, attachment, and hole is an `Expr` carrying its syntactic
/// `Dtt::ExprKind`.
pub trait Expr {
    /// The syntactic expression kind (queryable before `Eval`).
    type __DttExprKind: Dtt::ExprKind::AsTrait;
}

/// Evaluation: reduces an `Expr` to its weak-head normal form `__DttEvalOut`.
/// Kept acyclic (no `: Expr` bound on `__DttEvalOut`, so functions returning
/// ordinary Rust types like `u32` or `T: Clone` normalize cleanly too).
pub trait Eval: Expr {
    /// The weak-head normal form of `Self`.
    type __DttEvalOut;
}

/// Definitional equality: `Self: IsDefEq<Rhs>` holds iff both sides normalize
/// under `Eval` to the same type, and exposes
/// `<Self as Eval>::__DttEvalOut == <Rhs as Eval>::__DttEvalOut` as an
/// elaborated supertrait equality.
pub trait IsDefEq<Rhs: Eval>: Eval<__DttEvalOut = <Rhs as Eval>::__DttEvalOut> {}

/// The blanket witness: two evaluable expressions with equal normal forms are
/// definitionally equal.
impl<L: Eval, R: Eval<__DttEvalOut = L::__DttEvalOut>> IsDefEq<R> for L {}

/// The sort of types: every type is normalizable under `Eval`. Open: any crate
/// may form types.
pub trait Type: Eval {}

/// The inference judgement: every typed expression carries its `Type`
/// syntactically (without forcing evaluation of `Self`).
pub trait InferType: Expr {
    /// The type of `Self`.
    type Type: Type;
}

/// The conversion-based checking judgement: `Self` checks against `T` iff its
/// inferred type is definitionally equal to `T`.
pub trait TypeCheck<T: Type>: InferType<Type: IsDefEq<T>> {}

/// Every inferrable term checks against any type definitionally equal to its
/// inferred type.
impl<Term: InferType, T: Type> TypeCheck<T> for Term where Term::Type: IsDefEq<T> {}

/// The unit domain: the motive of match-exhaustiveness witnesses, carried
/// through the full expanded `zenum Unit { Tt }` ABI so the kernel itself
/// exhibits the domain contract emitted by `program!`.
#[path = "unit.rs"]
pub mod Unit;

/// The empty domain: full expanded `zenum Void {}` ABI plus ex falso
/// quodlibet (`Void::Absurd<T, V>`). `intro` and `conv` are empty, `Matcher`
/// carries zero constructor arms, and `AsTrait` is sealed with zero
/// inhabitants.
#[path = "void.rs"]
pub mod Void;

/// The self-hosted DTT meta-domain: hand-written `ExprKind` (`zenum`),
/// `MetaKind` (`zenum`), `Meta` (`zstruct`), and the `IsDtt` / `IsDttTerm`
/// discovery marker traits.
#[path = "dtt/mod.rs"]
pub mod Dtt;

/// The kernel prelude: the single import every emitted module and user crate
/// relies on, so emitted bounds spell the judgement names bare and match
/// witnesses reach `Unit`, `Void`, and `Dtt`.
pub mod prelude {
    pub use crate::{Dtt, Eval, Expr, InferType, IsDefEq, Type, TypeCheck, Unit, Void};
}
