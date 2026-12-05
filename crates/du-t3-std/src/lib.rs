//! `du_t3_std` — the practical, computation-focused standard library of
//! `du-t3`, re-exported by the `du-t3` facade as `du_t3::std` (behind the
//! default `std` feature).
//!
//! Every domain here is written in `du_t3_macros::program!` over the
//! hand-written kernel of `du-t3-core`, so rustc's trait solver checks all of
//! it: the operations are associated `zfn`s attached to their domain through
//! `impl Dom { ... }` (the receiver is `Self`), and the literal macros are
//! module-attached `pub macro_rules!` whose bodies spell every path with
//! `$crate`, so `Nat::lit!(4)`, `Fin::lit!(2 below 5)`, `List::lit![T; a, b]`,
//! and `Vec::lit![T; a, b]` expand correctly from any crate without importing
//! the constructors.
//!
//! # Domains
//!
//! | Domain | Operations |
//! |---|---|
//! | [`Bool`] | `True`, `False`; `Not`, `And`, `Or`, `If`, `IfType`; `Reify`, `to_bool` |
//! | [`Ordering`] | `Less`, `Equal`, `Greater`; `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
//! | [`Nat`] | `Zero`, `Succ`; `lit!`, `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
//! | [`Fin`] | `FZero`, `FSucc`; `lit!(i below n)`; `Reify`, `to_usize`, `bound` |
//! | [`Option`] | `None`, `Some`; `IsSome`, `Map`, `UnwrapOr` |
//! | [`Result`] | `Ok`, `Err`; `IsOk`, `Map`, `MapErr` |
//! | [`Pair`] | `Swap` |
//! | [`List`] | `Nil`, `Cons`; `lit!`, `Append`, `Length`, `Map`, `Snoc`, `Reverse` |
//! | [`Vec`] | `VNil`, `VCons`; `lit!`, `Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`, `Index` |
//! | [`Fn1`] | the shared signature of unary type-level functions |
//!
//! The library is purely computational: it defines no propositional equality
//! and no logical connectives.
//!
//! # Usage
//!
//! ```
//! du_t3::setup!();
//! use du_t3::std::{Bool, List, Nat, Option, Vec};
//!
//! /// Definitional equality assertion.
//! fn assert_defeq<L: AssertEq<R>, R>() {}
//!
//! /// The literal macros need nothing in scope: every path is `$crate`-relative.
//! fn literals_need_no_imports() {
//!     assert_defeq::<du_t3::std::Nat::lit!(2), Nat::Succ<Nat::Succ<Nat::Zero>>>();
//!     fn check_fin<I: du_t3::std::Fin::AsTrait<N = Nat::lit!(5)>>() {}
//!     check_fin::<du_t3::std::Fin::lit!(2 below 5)>();
//! }
//!
//! fn main() {
//!     literals_need_no_imports();
//!
//!     type Two = Nat::lit!(2);
//!     type Three = Nat::lit!(3);
//!     type Five = Nat::lit!(5);
//!     assert_defeq::<Nat::Add::Call<Two, Three>, Five>();
//!     assert_defeq::<Nat::Mul::Call<Two, Three>, Nat::lit!(6)>();
//!     assert_defeq::<Nat::Sub::Call<Five, Two>, Three>();
//!     assert_defeq::<Nat::Sub::Call<Two, Five>, Nat::Zero>();
//!     assert_defeq::<Nat::EqNat::Call<Two, Two>, Bool::True>();
//!     assert_defeq::<Nat::Lt::Call<Two, Three>, Bool::True>();
//!
//!     type Evens = List::lit![Nat::AsType; Nat::Zero, Two];
//!     type Fours = List::lit![Nat::AsType; Nat::lit!(4), Nat::lit!(4)];
//!     assert_defeq::<
//!         List::Append::Call<Nat::AsType, Evens, Evens>,
//!         List::lit![Nat::AsType; Nat::Zero, Two, Nat::Zero, Two],
//!     >();
//!     assert_defeq::<List::Length::Call<Nat::AsType, Fours>, Two>();
//!
//!     type Ab = Vec::lit![Nat::AsType; Nat::lit!(9), Nat::lit!(8)];
//!     assert_defeq::<Vec::Append::Call<Nat::AsType, Ab, Ab>, Vec::lit![Nat::AsType; Nat::lit!(9), Nat::lit!(8), Nat::lit!(9), Nat::lit!(8)]>();
//!     assert_defeq::<Vec::Reverse::Call<Nat::AsType, Ab>, Vec::lit![Nat::AsType; Nat::lit!(8), Nat::lit!(9)]>();
//!     assert_defeq::<
//!         Vec::Index::Call<Nat::AsType, Ab, du_t3::std::Fin::lit!(1 below 2)>,
//!         Nat::lit!(8),
//!     >();
//!
//!     assert_defeq::<Option::IsSome::Call<Nat::AsType, Option::Some<Nat::AsType, Two>>, Bool::True>();
//!     assert_defeq::<Option::UnwrapOr::Call<Nat::AsType, Option::None<Nat::AsType>, Two>, Two>();
//! }
//! ```
//!
//! # Writing Calls
//!
//! * **Telescope order.** Every associated `zfn` takes its domain's type
//!   parameters first, then the receiver, then its own parameters:
//!   `Nat::Add::Call<Self, M>`, `List::Map::Call<T, U, F, Self>`,
//!   `Vec::Append::Call<T, Self, V2>`, and
//!   `Vec::Index::Call<T, Self, I>`. The `: Type` parameters of an operation
//!   precede every term argument, so `Vec::Zip::Call<T, U, V2, Self>` names
//!   `U` and the second vector before the receiver.
//! * **Bind literals to aliases.** rustc's parser rejects a type-level macro
//!   invocation followed directly by `>` inside another type's generic
//!   arguments: `Vec::lit![T; a, b]` written as the last argument of
//!   `Other<...>` does not parse, while `type V = Vec::lit![T; a, b];`
//!   followed by `Other<V>` does. A literal as the last argument of a call's
//!   own `::<...>` list, or of a bound such as `Fin::AsTrait<N = Nat::lit!(5)>`,
//!   is fine.
//! * **Checking results.** `Bool::If` and the `zstruct` projections
//!   (`Pair::Fst`, `Pair::Snd`) produce terms of the checking judgement
//!   `TypeCheck<T>`, not the point judgement of a domain. A function whose
//!   result must satisfy `Dom::AsTrait<...>` therefore matches on its
//!   scrutinee instead of routing the result through `If` or a projection.
//! * **Prelude names.** `Vec`, `Option`, and `Result` shadow the prelude
//!   names. Inside a top-level `zfn` of a downstream crate, import their
//!   constructors by the qualified path (`use du_t3::std::Vec::intro::*;`);
//!   a bare `use Vec::intro::*;` is ambiguous there.
//! * **Functions for `Map`.** A `Map` takes its function at the shared `Fn1`
//!   signature. A term of `Fn1<A, B>` is a `Fn1::Lambda<A, B, I>` over a
//!   witness `I` implementing `Fn1::Interface<A, B>` and
//!   `Fn1::Eval<A, B, X>` for every `X: TypeCheck<A>`, written in plain
//!   Rust; a direct call in that impl carries its callee obligation along.

#[doc(hidden)]
pub use du_t3_builtins as __du_t3_builtins;

mod bool;
mod fin;
mod fn1;
mod list;
mod nat;
mod option;
mod ordering;
mod pair;
mod result;
mod vec;

pub use bool::Bool;
pub use fin::Fin;
pub use fn1::Fn1;
pub use list::List;
pub use nat::Nat;
pub use option::Option;
pub use ordering::Ordering;
pub use pair::Pair;
pub use result::Result;
pub use vec::{IfSuccOr, Vec};
