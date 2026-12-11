//! `du_t3_std` — the practical, computation-focused standard library of
//! `du-t3`, re-exported by the `du-t3` facade as `du_t3::std` (behind the
//! default `std` feature).
//!
//! Every domain here is written in `du_t3_macros::program!` over the
//! hand-written kernel of `du-t3-core`, so rustc's trait solver checks all of
//! it: the operations are associated `zfn`s attached to their domain through
//! `impl Dom { ... }` (the receiver is `Self`), and the literal macros are
//! module-attached `pub macro_rules!` whose bodies spell every path with
//! `$crate`, so `TNat::lit!(4)`, `TFin::lit!(2 below 5)`,
//! `TList::lit![T; a, b]`, and `TVec::lit![T; a, b]` expand correctly from any
//! crate without importing the constructors.
//!
//! # Domains
//!
//! | Domain | Operations |
//! |---|---|
//! | [`TBool`] | `True`, `False`; `Not`, `And`, `Or`, `If`, `IfType`; `Reify`, `to_bool` |
//! | [`TOrdering`] | `Less`, `Equal`, `Greater`; `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
//! | [`TNat`] | `Zero`, `Succ`; `lit!`, `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
//! | [`TFin`] | `FZero`, `FSucc`; `lit!(i below n)`; `Reify`, `to_usize`, `bound` |
//! | [`TOption`] | `None`, `Some`; `IsSome`, `Map`, `UnwrapOr` |
//! | [`TResult`] | `Ok`, `Err`; `IsOk`, `Map`, `MapErr` |
//! | [`TPair`] | `Swap` |
//! | [`TList`] | `Nil`, `Cons`; `lit!`, `Append`, `Length`, `Map`, `Snoc`, `Reverse` |
//! | [`TVec`] | `VNil`, `VCons`; `lit!`, `Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`, `Index` |
//! | [`TFn`] | the shared signature of unary type-level functions |
//!
//! The library is purely computational: it defines no propositional equality
//! and no logical connectives.
//!
//! # Usage
//!
//! ```
//! du_t3::setup!();
//! use du_t3::std::{TBool, TList, TNat, TOption, TVec};
//!
//! /// Definitional equality assertion.
//! fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
//!
//! /// The literal macros need nothing in scope: every path is `$crate`-relative.
//! fn literals_need_no_imports() {
//!     assert_defeq::<du_t3::std::TNat::lit!(2), TNat::Succ<TNat::Succ<TNat::Zero>>>();
//!     fn check_fin<I: du_t3::std::TFin::AsTrait<N = TNat::lit!(5)>>() {}
//!     check_fin::<du_t3::std::TFin::lit!(2 below 5)>();
//! }
//!
//! fn main() {
//!     literals_need_no_imports();
//!
//!     type Two = TNat::lit!(2);
//!     type Three = TNat::lit!(3);
//!     type Five = TNat::lit!(5);
//!     assert_defeq::<TNat::Add::Call<Two, Three>, Five>();
//!     assert_defeq::<TNat::Mul::Call<Two, Three>, TNat::lit!(6)>();
//!     assert_defeq::<TNat::Sub::Call<Five, Two>, Three>();
//!     assert_defeq::<TNat::Sub::Call<Two, Five>, TNat::Zero>();
//!     assert_defeq::<TNat::EqNat::Call<Two, Two>, TBool::True>();
//!     assert_defeq::<TNat::Lt::Call<Two, Three>, TBool::True>();
//!
//!     type Evens = TList::lit![TNat::AsType; TNat::Zero, Two];
//!     type Fours = TList::lit![TNat::AsType; TNat::lit!(4), TNat::lit!(4)];
//!     assert_defeq::<
//!         TList::Append::Call<TNat::AsType, Evens, Evens>,
//!         TList::lit![TNat::AsType; TNat::Zero, Two, TNat::Zero, Two],
//!     >();
//!     assert_defeq::<TList::Length::Call<TNat::AsType, Fours>, Two>();
//!
//!     type Ab = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8)];
//!     assert_defeq::<TVec::Append::Call<TNat::AsType, Ab, Ab>, TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8), TNat::lit!(9), TNat::lit!(8)]>();
//!     assert_defeq::<TVec::Reverse::Call<TNat::AsType, Ab>, TVec::lit![TNat::AsType; TNat::lit!(8), TNat::lit!(9)]>();
//!     assert_defeq::<
//!         TVec::Index::Call<TNat::AsType, Ab, du_t3::std::TFin::lit!(1 below 2)>,
//!         TNat::lit!(8),
//!     >();
//!
//!     assert_defeq::<TOption::IsSome::Call<TNat::AsType, TOption::Some<TNat::AsType, Two>>, TBool::True>();
//!     assert_defeq::<TOption::UnwrapOr::Call<TNat::AsType, TOption::None<TNat::AsType>, Two>, Two>();
//! }
//! ```
//!
//! # Writing Calls
//!
//! * **Telescope order.** Every associated `zfn` takes its domain's type
//!   parameters first, then the receiver, then its own parameters:
//!   `TNat::Add::Call<Self, M>`, `TList::Map::Call<T, U, F, Self>`,
//!   `TVec::Append::Call<T, Self, V2>`, and
//!   `TVec::Index::Call<T, Self, I>`. The `: Type` parameters of an operation
//!   precede every term argument, so `TVec::Zip::Call<T, U, V2, Self>` names
//!   `U` and the second vector before the receiver.
//! * **Bind literals to aliases.** rustc's parser rejects a type-level macro
//!   invocation followed directly by `>` inside another type's generic
//!   arguments: `TVec::lit![T; a, b]` written as the last argument of
//!   `Other<...>` does not parse, while `type V = TVec::lit![T; a, b];`
//!   followed by `Other<V>` does. A literal as the last argument of a call's
//!   own `::<...>` list, or of a bound such as `TFin::AsTrait<N = TNat::lit!(5)>`,
//!   is fine.
//! * **Checking results.** `TBool::If` and the `zstruct` projections
//!   (`TPair::Fst`, `TPair::Snd`) produce terms of the checking judgement
//!   `TypeCheck<T>`, not the point judgement of a domain. A function whose
//!   result must satisfy `Dom::AsTrait<...>` therefore matches on its
//!   scrutinee instead of routing the result through `If` or a projection.
//! * **`T*` prefixes avoid prelude shadowing.** Every domain carries the
//!   uniform `T*` prefix (`TBool`, `TNat`, `TOrdering`, `TFin`, `TOption`,
//!   `TResult`, `TPair`, `TList`, `TVec`, `TFn`), so `use du_t3::std::*;`
//!   never shadows Rust's prelude `Vec`, `Option`, `Result`, or `Ordering`.
//!   Inside a top-level `zfn` of a downstream crate, import upstream
//!   constructors by the qualified path (`use du_t3::std::TVec::intro::*;`)
//!   when a bare `use` would be ambiguous with a local domain.
//! * **Functions for `Map`.** A `Map` takes its function at the shared `TFn`
//!   signature. A term of `TFn<A, B>` is authored directly with
//!   `impl<X: TypeCheck<A>> Name<X> as TFn<A = A, B = B>(X) [where ...];` (producing
//!   `TFn::Lambda<A, B, Name::AsTerm>`), or in plain Rust as `TFn::Lambda<A, B, Witness>` over a
//!   witness implementing `TFn::Interface<A, B>` with an adapter implementing
//!   `TFn::Input`, `Eval`, and `TFn::ReturnCheck`.

#[doc(hidden)]
pub use du_t3_builtins as __du_t3_builtins;

mod tbool;
mod tfin;
mod tfn;
mod tlist;
mod tnat;
mod toption;
mod tordering;
mod tpair;
mod tresult;
mod tvec;

pub use tbool::TBool;
pub use tfin::TFin;
pub use tfn::TFn;
pub use tlist::TList;
pub use tnat::TNat;
pub use toption::TOption;
pub use tordering::TOrdering;
pub use tpair::TPair;
pub use tresult::TResult;
pub use tvec::TVec;
