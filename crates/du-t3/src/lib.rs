//! `du_t3` — the single entry point for `du-t3`: the re-exported hand-written
//! kernel (from `du-t3-core`, never macro-emitted), the builtin literal
//! proc-macros (from `du-t3-builtins`), the practical standard library
//! (`du_t3::std`), and the re-exported `program!` proc-macro
//! (from `du-t3-macros`).
//!
//! Rustc's trait solver is the entire type checker. The kernel defines only
//! the seven judgement traits (`Expr`, `HasEval`, `IsDefEq`, `Type`,
//! `InferType`, `Normalizes`, `OfType`, plus `Eval<X>`), the uniform `Unit`
//! domain, the empty `Void` domain, the self-hosted `Dtt` meta-domain
//! (`ExprKind`), and the `prelude` re-export module that emitted modules and
//! downstream crates import.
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
//!         Succ<N: Nat::Value>,
//!     }
//! }
//!
//! fn main() {
//!     assert_defeq::<Nat::Succ<Nat::Zero>, Nat::Succ<Nat::Zero>>();
//! }
//! ```
//!
//! # Attached items: `impl zenum|zstruct Dom { ... }`
//!
//! A `zenum` or `zstruct` declared in a `program!` block also collects the
//! items of every `impl zenum Dom { ... }` / `impl zstruct Dom { ... }` block
//! written in that same block: `[pub] macro_rules!` macros, associated `zfn`s
//! (where `Self` names the receiver), and ordinary Rust items that pass
//! straight through into the domain's module. (Untagged `impl` blocks inside
//! `program!` are regular Rust `impl`s with pure `::Value` bound rewriting.)
//!
//! ```
//! du_t3::setup!();
//!
//! du_t3::program! {
//!     zenum Nat {
//!         Zero,
//!         Succ<N: Nat::Value>,
//!     }
//!
//!     impl zenum Nat {
//!         /// Peano literal: `Nat::lit!(3)` is `Succ<Succ<Succ<Zero>>>`.
//!         pub macro_rules! lit {
//!             ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
//!         }
//!
//!         /// Addition with the receiver as the left operand.
//!         zfn Add<Self, M: Nat::Value>: Nat::Value {
//!             use Nat::intro::*;
//!             match Self {
//!                 Zero => M,
//!                 Succ<K: Nat::Value> => Succ<Add<K, M>>,
//!             }
//!         }
//!     }
//! }
//!
//! fn main() {
//!     type Two = Nat::lit!(2);
//!     type Three = Nat::lit!(3);
//!     type Five = Nat::lit!(5);
//!     assert_defeq::<Nat::Add<Two, Three>, Five>();
//! }
//! ```

#![no_std]

/// The hand-written kernel, re-exported wholesale from `du-t3-core`.
pub use du_t3_core::*;

#[cfg(feature = "std")]
pub mod std;

/// The builtin literal proc-macros, re-exported wholesale from `du-t3-builtins`.
pub use du_t3_builtins::*;

/// The surface-syntax compiler, re-exported from `du-t3-macros`.
pub use du_t3_macros::program;

/// Evaluate a type-level expression inline as a Rust type.
///
/// Expands directly to `$crate::Eval<...>`, keeping call sites readable in
/// type aliases, `where` clauses, and function signatures:
///
/// ```
/// du_t3::setup!();
///
/// du_t3::program! {
///     zenum Nat {
///         Zero,
///         Succ<N: Nat::Value>,
///     }
///
///     zfn Inc<N: Nat::Value>: Nat::Value {
///         Nat::Succ<N>
///     }
/// }
///
/// fn main() {
///     type One = du_t3::eval!(Inc<Nat::Zero>);
///     assert_defeq::<One, Nat::Succ<Nat::Zero>>();
/// }
/// ```
#[macro_export]
macro_rules! eval {
    ($($expr:tt)*) => {
        $crate::Eval<$($expr)*>
    };
}

/// Import the `du_t3` prelude with one line.
///
/// Expands to `use $crate::prelude::*;`, bringing `Expr`, `HasEval`, `Eval`,
/// `Normalizes`, `IsDefEq`, `assert_defeq`, `Type`, `InferType`, `OfType`,
/// `Unit`, `Void`, and `Dtt` into scope.
///
/// # Examples
///
/// ```
/// du_t3::setup!();
///
/// fn check<T: Type, X: OfType<T>>() {}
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
///         Succ<N: Nat::Value>,
///     }
/// }
///
/// fn main() {
///     assert_defeq::<Nat::Zero, Nat::Zero>();
/// }
/// ```
#[cfg(not(feature = "require-driver"))]
#[macro_export]
macro_rules! setup {
    () => {
        use $crate::prelude::*;
    };
}

/// Import the `du_t3` prelude with one line, requiring `du-t3-driver`.
#[cfg(feature = "require-driver")]
#[macro_export]
macro_rules! setup {
    () => {
        use $crate::prelude::*;
        #[allow(unexpected_cfgs)]
        #[cfg(not(du_t3_driver))]
        ::core::compile_error!(
            "du-t3 feature `require-driver` is enabled, but `cargo-du-t3` is not active. \
             Run via `cargo du-t3 check` / `cargo du-t3 test` or configure \
             `[build] rustc-workspace-wrapper = \"cargo-du-t3\"` in `.cargo/config.toml`."
        );
    };
}
