//! `du_t3::std` — the practical, computation-focused standard library of
//! `du-t3` (enabled by the default `std` feature).
//!
//! # Domains
//!
//! | Domain | Operations |
//! |---|---|
//! | [`TBool`] | `True`, `False`; `Not`, `And`, `Or`, `If`, `IfType`; `Reify`, `to_bool` |
//! | [`TOrdering`] | `Less`, `Equal`, `Greater`; `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
//! | [`TNat`] | `Zero`, `Succ`; `lit!`, `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
//! | [`TFin`] | `FZero`, `FSucc`; `lit!(i below n)`; `Reify`, `to_usize`, `bound` |
//! | [`TOption`] | `None`, `Some`; `IsSome`, `UnwrapOr`, `Map` |
//! | [`TResult`] | `Ok`, `Err`; `IsOk`, `Map`, `MapErr` |
//! | [`TPair`] | `Swap` |
//! | [`TList`] | `Nil`, `Cons`; `lit!`, `Append`, `Length`, `Snoc`, `Reverse`, `Map` |
//! | [`TVec`] | `VNil`, `VCons`; `lit!`, `Append`, `Head`, `Tail`, `Zip`, `Snoc`, `Reverse`, `Index`, `Map` |
//! | [`TFn`] | First-class unary Pi signature (`decl zfn TFn { A, B } <X: OfType<A>> -> OfType<B>`) |
//!
//! # Usage
//!
//! ```
//! du_t3::setup!();
//! use du_t3::std::{TBool, TList, TNat, TOption, TVec};
//!
//! fn literals_need_no_imports() {
//!     assert_defeq::<du_t3::std::TNat::lit!(2), TNat::Succ<TNat::Succ<TNat::Zero>>>();
//!     fn check_fin<I: du_t3::std::TFin::Value<N = TNat::lit!(5)>>() {}
//!     check_fin::<du_t3::std::TFin::lit!(2 below 5)>();
//! }
//!
//! fn main() {
//!     literals_need_no_imports();
//!
//!     type Two = TNat::lit!(2);
//!     type Three = TNat::lit!(3);
//!     type Five = TNat::lit!(5);
//!     assert_defeq::<TNat::Add<Two, Three>, Five>();
//!     assert_defeq::<TNat::Mul<Two, Three>, TNat::lit!(6)>();
//!     assert_defeq::<TNat::Sub<Five, Two>, Three>();
//!     assert_defeq::<TNat::Sub<Two, Five>, TNat::Zero>();
//!     assert_defeq::<TNat::EqNat<Two, Two>, TBool::True>();
//!     assert_defeq::<TNat::Lt<Two, Three>, TBool::True>();
//!
//!     type Evens = TList::lit![TNat::AsType; TNat::Zero, Two];
//!     type Fours = TList::lit![TNat::AsType; TNat::lit!(4), TNat::lit!(4)];
//!     assert_defeq::<
//!         TList::Append<TNat::AsType, Evens, Evens>,
//!         TList::lit![TNat::AsType; TNat::Zero, Two, TNat::Zero, Two],
//!     >();
//!     assert_defeq::<TList::Length<TNat::AsType, Fours>, Two>();
//!
//!     type Ab = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8)];
//!     assert_defeq::<
//!         TVec::Append<TNat::AsType, Ab, Ab>,
//!         TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8), TNat::lit!(9), TNat::lit!(8)],
//!     >();
//!     assert_defeq::<TVec::Reverse<TNat::AsType, Ab>, TVec::lit![TNat::AsType; TNat::lit!(8), TNat::lit!(9)]>();
//!     assert_defeq::<
//!         TVec::Index<TNat::AsType, Ab, du_t3::std::TFin::lit!(1 below 2)>,
//!         TNat::lit!(8),
//!     >();
//!
//!     assert_defeq::<TOption::IsSome<TNat::AsType, TOption::Some<TNat::AsType, Two>>, TBool::True>();
//!     assert_defeq::<TOption::UnwrapOr<TNat::AsType, TOption::None<TNat::AsType>, Two>, Two>();
//! }
//! ```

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
