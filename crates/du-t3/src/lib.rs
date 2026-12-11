//! `du_t3` — the single entry point for `du-t3`: the re-exported hand-written
//! kernel (from `du-t3-core`, never macro-emitted), the builtin literal
//! proc-macros (from `du-t3-builtins`), the practical standard library (from
//! `du-t3-std`, as `du_t3::std`), and the re-exported `program!` proc-macro
//! (from `du-t3-macros`).
//!
//! Rustc's trait solver is the entire type checker. The kernel defines only
//! the six judgement traits (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`,
//! `TypeCheck`), the uniform `Unit` domain (carrying the exact expanded
//! `zenum Unit { Tt }` ABI so match-exhaustiveness witnesses need no special
//! case), the empty `Void` domain, the self-hosted `Dtt` meta-domain
//! (`ExprKind`, `MetaKind`, `Meta`, `IsDtt`, `IsDttTerm`) for O(1) cross-crate
//! discovery in `du-t3-driver`, and the `prelude` re-export module that
//! emitted modules and downstream crates import. Everything the kernel exports
//! is re-exported here verbatim, so `du_t3::Type`, `du_t3::prelude::*`,
//! `du_t3::Unit`, `du_t3::Void`, and `du_t3::Dtt` are spelled exactly as
//! before the kernel moved to `du-t3-core`.
//!
//! # Usage
//!
//! Add `du-t3` as the only dependency, open each file with
//! [`du_t3::setup!()`](macro@setup), and write programs with
//! [`du_t3::program!`](macro@program). Every emitted module carries its own
//! lint allowances, so no crate-level `#![allow(...)]` is needed:
//!
//! ```
//! du_t3::setup!();
//!
//! du_t3::program! {
//!     /// Peano natural numbers.
//!     zenum Nat {
//!         Zero,
//!         Succ<N: Nat::AsTrait>,
//!     }
//! }
//!
//! fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
//!
//! fn main() {
//!     assert_defeq::<Nat::Succ<Nat::Zero>, Nat::Succ<Nat::Zero>>();
//! }
//! ```
//!
//! # Attached items: `impl Dom { ... }`
//!
//! A `zenum` or `zstruct` declared in a `program!` block also collects the
//! items of every `impl Dom { ... }` block written in that same block:
//! `[pub] macro_rules!` macros, associated `zfn`s (where `Self` names the
//! receiver), and ordinary Rust items that pass straight through into the
//! domain's module.
//!
//! ```
//! du_t3::setup!();
//!
//! du_t3::program! {
//!     zenum Nat {
//!         Zero,
//!         Succ<N: Nat::AsTrait>,
//!     }
//!
//!     impl Nat {
//!         /// Peano literal: `Nat::lit!(3)` is `Succ<Succ<Succ<Zero>>>`.
//!         pub macro_rules! lit {
//!             ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
//!         }
//!
//!         /// Addition with the receiver as the left operand.
//!         zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
//!             use Nat::intro::*;
//!             match Self {
//!                 Zero => M,
//!                 Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
//!             }
//!         }
//!     }
//! }
//!
//! fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
//!
//! fn main() {
//!     type Two = Nat::lit!(2);
//!     type Three = Nat::lit!(3);
//!     type Five = Nat::lit!(5);
//!     assert_defeq::<Nat::Add::Call<Two, Three>, Five>();
//! }
//! ```

/// The hand-written kernel, re-exported wholesale from `du-t3-core` so users
/// depend on the `du-t3` facade alone and every kernel name keeps its
/// `du_t3::` path (`du_t3::Type`, `du_t3::prelude`, `du_t3::Unit`,
/// `du_t3::Void`, `du_t3::Dtt`, ...).
pub use du_t3_core::*;

/// The practical standard library, re-exported from `du-t3-std` behind the
/// default `std` feature: the computation-focused domains `TBool`,
/// `TOrdering`, `TNat`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`,
/// `TVec`, and `TFn`, their operations as associated `zfn`s (`TNat::Add`,
/// `TList::Map`, `TVec::Index`, ...), and their `$crate`-relative literal
/// macros (`TNat::lit!(4)`, `TFin::lit!(2 below 5)`,
/// `TList::lit![T; a, b]`, `TVec::lit![T; a, b]`).
/// Every domain is written in [`program!`](macro@program) over the kernel, so
/// rustc's trait solver checks the library exactly as it checks user code. The
/// `T*` prefix keeps `use du_t3::std::*;` from shadowing Rust's prelude `Vec`,
/// `Option`, `Result`, or `Ordering`, and the literal macros spell every path
/// with `$crate`, so they work from any crate without importing the
/// constructors:
///
/// ```
/// du_t3::setup!();
/// use du_t3::std::{TBool, TList, TNat, TOption, TResult, TVec};
///
/// fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
///
/// fn main() {
///     type Two = TNat::lit!(2);
///     type Three = TNat::lit!(3);
///     type Five = TNat::lit!(5);
///     assert_defeq::<TNat::Add::Call<Two, Three>, Five>();
///     assert_defeq::<TNat::EqNat::Call<Two, Two>, TBool::True>();
///
///     type Evens = TList::lit![TNat::AsType; TNat::Zero, Two];
///     type EvensReversed = TList::lit![TNat::AsType; Two, TNat::Zero];
///     assert_defeq::<TList::Length::Call<TNat::AsType, Evens>, Two>();
///     assert_defeq::<TList::Reverse::Call<TNat::AsType, Evens>, EvensReversed>();
///
///     type Ab = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8)];
///     type Ba = TVec::lit![TNat::AsType; TNat::lit!(8), TNat::lit!(9)];
///     type Abba = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8), TNat::lit!(8), TNat::lit!(9)];
///     assert_defeq::<TVec::Append::Call<TNat::AsType, Ab, Ba>, Abba>();
///     assert_defeq::<TVec::Reverse::Call<TNat::AsType, Ab>, Ba>();
///     assert_defeq::<TVec::Index::Call<TNat::AsType, Ab, du_t3::std::TFin::lit!(1 below 2)>, TNat::lit!(8)>();
///
///     type Some = TOption::Some<TNat::AsType, Two>;
///     assert_defeq::<TOption::IsSome::Call<TNat::AsType, Some>, TBool::True>();
///     assert_defeq::<TOption::UnwrapOr::Call<TNat::AsType, TOption::None<TNat::AsType>, Two>, Two>();
///     type OkTwo = TResult::Ok<TNat::AsType, TNat::AsType, Two>;
///     assert_defeq::<TResult::IsOk::Call<TNat::AsType, TNat::AsType, OkTwo>, TBool::True>();
/// }
/// ```
#[cfg(feature = "std")]
pub use du_t3_std as std;

/// The builtin literal proc-macros, re-exported from `du-t3-builtins`:
/// [`builtin_nat_lit!(n, Zero, Succ)`](macro@builtin_nat_lit) expands `n`
/// Peano `Succ` layers, and
/// [`builtin_fin_lit!(i below n, FZero, FSucc, Zero, Succ)`](macro@builtin_fin_lit)
/// expands the `Fin` literal `i` of bound `n` (rejecting `i >= n`).
pub use du_t3_builtins::{builtin_fin_lit, builtin_nat_lit};

/// The surface-syntax compiler, re-exported from `du-t3-macros` so users
/// depend on `du-t3` alone and invoke `du_t3::program! { ... }`.
pub use du_t3_macros::program;

/// Import the `du_t3` prelude with one line.
///
/// Expands to `use $crate::prelude::*;` (spelled with `$crate`, so it also
/// works when the `du-t3` dependency is renamed in `Cargo.toml`, and inside
/// `du_t3` itself), bringing `Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`,
/// `TypeCheck`, `Unit`, `Void`, and `Dtt` into scope. `du_t3::...` paths (such
/// as `du_t3::program!`) already resolve through the extern prelude, so
/// `setup!` deliberately does not bind the name `du_t3` itself: it never
/// conflicts with an explicit `use du_t3;`, and it is safe to invoke more than
/// once in the same module.
///
/// # Examples
///
/// `du_t3::setup!();` alone makes the judgement traits available:
///
/// ```
/// du_t3::setup!();
///
/// fn check<T: Type, X: TypeCheck<T>>() {}
/// check::<Unit::AsType, Unit::Tt>();
/// ```
///
/// It composes with an explicit `use du_t3;` and with `du_t3::program!`:
///
/// ```
/// use du_t3;
/// du_t3::setup!();
///
/// du_t3::program! {
///     zenum Nat {
///         Zero,
///         Succ<N: Nat::AsTrait>,
///     }
/// }
///
/// fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
///
/// fn main() {
///     assert_defeq::<Nat::Zero, Nat::Zero>();
/// }
/// ```
///
/// When the opt-in `require-driver` feature is enabled, `setup!` additionally
/// emits a `compile_error!` unless the crate is compiled under
/// `du-t3-driver` (recognized by the `du_t3_driver` cfg). Plain stable
/// `cargo build` keeps working because the feature is off by default.
#[cfg(not(feature = "require-driver"))]
#[macro_export]
macro_rules! setup {
    () => {
        use $crate::prelude::*;
    };
}

/// Import the `du_t3` prelude with one line, requiring `du-t3-driver`.
///
/// This is the `require-driver` variant of [`setup!`](macro@setup): it imports
/// exactly the same prelude, and additionally emits a `compile_error!` unless
/// the crate is compiled under `du-t3-driver` (the `du_t3_driver` cfg). Run via
/// `cargo du-t3 check` / `cargo du-t3 test`, or configure
/// `[build] rustc-workspace-wrapper = "du-t3-driver"` in `.cargo/config.toml`.
///
/// The diagnostic expands to no item name, so `setup!` remains safe to invoke
/// more than once in the same module.
#[cfg(feature = "require-driver")]
#[macro_export]
macro_rules! setup {
    () => {
        use $crate::prelude::*;
        #[allow(unexpected_cfgs)]
        #[cfg(not(du_t3_driver))]
        ::core::compile_error!(
            "du-t3 feature `require-driver` is enabled, but `du-t3-driver` is not active. \
             Run via `cargo du-t3 check` / `cargo du-t3 test` or configure \
             `[build] rustc-workspace-wrapper = \"du-t3-driver\"` in `.cargo/config.toml`."
        );
    };
}
