//! `du_t3::std` — the practical, computation-focused standard library of
//! `du-t3` (enabled by the default `std` feature).
//!
//! # Domains
//!
//! | Domain | Operations |
//! |---|---|
//! | [`TBool`] | `True`, `False`; `Not`, `And`, `Or`, `Xor`, `EqBool`, `If`, `IfType`; `Reify`, `to_bool` |
//! | [`TOrdering`] | `Less`, `Equal`, `Greater`; `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
//! | [`TNat`] | `Zero`, `Succ`; `lit!`, `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
//! | [`TFin`] | `FZero`, `FSucc`; `lit!(i below n)`, `ToNat`, `Weaken`; `Reify`, `to_usize`, `bound` |
//! | [`TOption`] | `None`, `Some`; `IsSome`, `UnwrapOr`, `Map` |
//! | [`TResult`] | `Ok`, `Err`; `IsOk`, `Map`, `MapErr` |
//! | [`TPair`] | `Swap` |
//! | [`TList`] | `Nil`, `Cons`; `lit!`, `Append`, `Length`, `Snoc`, `Reverse`, `Map`, `Foldl`, `Foldr` |
//! | [`TVec`] | `VNil`, `VCons`; `lit!`, `Append`, `Head`, `Tail`, `Zip`, `Snoc`, `Reverse`, `Index`, `Map`, `Foldl`, `Foldr` |
//! | [`TFn`] / [`TFn2`] | First-class unary and binary Pi signatures (`decl zfn TFn`, `decl zfn TFn2`) |
//! | [`TNibble`] / [`TUint8`]..[`TUint4096`] | Fixed-width unsigned doubling tower (`zstruct` pairs, Karatsuba `Mul` up to `TUint2048::Mul -> TUint4096`, `lit!`, `Reify`, `ReifyHex`) |
//! | [`TByte`] / [`TStr`] | Compile-time UTF-8 byte strings (`TStr::lit!("...")`, `IsEmpty`, `Len`, `Concat`, `Snoc`, `Reverse`, `Eq`, `StartsWith`, `to_str`, `to_bytes`) |
//! | [`TBin`] / [`TNNBin`] / [`TOct`] / [`TDec`] / [`THex`] | Arbitrary-precision radix domains wired to the 8 `du-t3-builtins` radix macros, with binary `Add`/`Sub`/`Mul`/`Cmp` and `Reify` |
//!
//! # Usage
//!
//! ```
//! du_t3::setup!();
//! use du_t3::std::{TBool, TList, TNat, TOption, TStr, TUint64, TVec, reify, t_uint, to_hex};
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
//!
//!     type Greeting = TStr::Concat<TStr::lit!("hello, "), TStr::lit!("du-t3!")>;
//!     assert_eq!(TStr::to_str::<Greeting>(), "hello, du-t3!");
//!
//!     type Prod = TUint64::Mul<
//!         t_uint::lit!(0x0000_0001_0000_0002 as u64),
//!         t_uint::lit!(0x0000_0003_0000_0004 as u64),
//!     >;
//!     assert_eq!(reify::<u128, Prod>(), 0x0000_0001_0000_0002u128 * 0x0000_0003_0000_0004u128);
//!     assert_eq!(to_hex::<Prod>(), "00000000000000030000000a00000008");
//! }
//! ```
//!
//! # `OfType<T>` non-vacuity checks
//!
//! Returning a bare parameter of wrong type `OfType<U>` from a direct `OfType<T>`
//! `zfn` is rejected at definition time:
//!
//! ```compile_fail
//! du_t3::setup!();
//! du_t3::program! {
//!     zfn BadDirectBare<T: Type, U: Type, X: OfType<U>>: OfType<T> {
//!         X
//!     }
//! }
//! ```
//!
//! Returning a call to an `OfType<U>` `zfn` from a direct `OfType<T>` `zfn` is
//! rejected at definition time:
//!
//! ```compile_fail
//! du_t3::setup!();
//! du_t3::program! {
//!     zfn Id<T: Type, X: OfType<T>>: OfType<T> { X }
//!     zfn BadDirectCall<T: Type, U: Type, X: OfType<U>>: OfType<T> {
//!         Id<U, X>
//!     }
//! }
//! ```
//!
//! Returning a wrong `OfType<U>` call from a `match` arm is rejected at
//! definition time:
//!
//! ```compile_fail
//! du_t3::setup!();
//! use du_t3::std::TBool;
//! du_t3::program! {
//!     zfn Id<T: Type, X: OfType<T>>: OfType<T> { X }
//!     zfn BadMatch<T: Type, U: Type, B: TBool::Value, X: OfType<T>, Y: OfType<U>>: OfType<T> {
//!         use TBool::intro::*;
//!         match B {
//!             True => Id<T, X>,
//!             False => Id<U, Y>,
//!         }
//!     }
//! }
//! ```
//!
//! Returning a wrong `OfType<U>` call from a compute block `{ let ...; ... }`
//! is rejected at definition time:
//!
//! ```compile_fail
//! du_t3::setup!();
//! du_t3::program! {
//!     zfn Id<T: Type, X: OfType<T>>: OfType<T> { X }
//!     zfn BadBlock<T: Type, U: Type, X: OfType<U>>: OfType<T> {
//!         let Res: OfType<U> = Id<U, X>;
//!         Id<U, Res>
//!     }
//! }
//! ```
//!
//! Returning a wrong `OfType<U>` call from a `PiMotive` recursive `zfn` is
//! rejected at definition time:
//!
//! ```compile_fail
//! du_t3::setup!();
//! use du_t3::std::TNat;
//! du_t3::program! {
//!     zfn Id<T: Type, X: OfType<T>>: OfType<T> { X }
//!     zfn BadPiMotive<N: TNat::Value, T: Type, U: Type, Acc: OfType<U>>: OfType<T> {
//!         use TNat::intro::*;
//!         match N {
//!             Zero => Id<U, Acc>,
//!             Succ<K: TNat::Value> => BadPiMotive<K, T, U, Id<U, Acc>>,
//!         }
//!     }
//! }
//! ```
//!
//! Concrete false equality on `TList::Foldr` is rejected:
//!
//! ```compile_fail
//! du_t3::setup!();
//! use du_t3::std::{TFn2, TList, TNat};
//! du_t3::program! {
//!     extern TFn2 is decl zfn;
//!     use TNat::Add is zfn as NatAdd;
//!     zfn AddFn<X: TNat::Value, Y: TNat::Value>: TNat::Value {
//!         NatAdd<X, Y>
//!     }
//!     impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for AddFn<X, Y>;
//! }
//! type AddLam = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, AddFn__Lambda>;
//! fn main() {
//!     type Nums = TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
//!     type Sum = TList::Foldr<TNat::AsType, Nums, TNat::AsType, AddLam, TNat::lit!(0)>;
//!     assert_defeq::<Sum, TNat::lit!(99)>();
//! }
//! ```

mod t_bool;
mod t_fin;
mod t_fn;
mod t_list;
mod t_nat;
mod t_option;
mod t_ordering;
mod t_pair;
pub mod t_radix;
mod t_result;
mod t_str;
pub mod t_uint;
mod t_vec;

pub use t_bool::TBool;
pub use t_fin::TFin;
pub use t_fn::{TFn, TFn2};
pub use t_list::TList;
pub use t_nat::TNat;
pub use t_option::TOption;
pub use t_ordering::TOrdering;
pub use t_pair::TPair;
pub use t_radix::{
    TBin, TDec, TDecDigit, TDecNz, THex, THexDigit, THexNz, TNNBin, TNNDec, TNNHex, TNNOct, TOct,
    TOctDigit, TOctNz, TPosBin, TPosDec, TPosHex, TPosOct,
};
pub use t_result::TResult;
pub use t_str::{TByte, TStr};
pub use t_uint::{
    NibbleZero, Reify, ReifyHex, TAdd8, TAdd16, TAdd32, TAdd64, TAdd128, TAdd256, TAdd512,
    TAdd1024, TAdd2048, TAdd4096, TAddNibble, TBitDiff, TBitSum, TMulNibble, TNibble, TSub8,
    TSub16, TSub32, TSub64, TSub128, TSub256, TSub512, TSub1024, TSub2048, TSub4096, TSubNibble,
    TUint8, TUint16, TUint32, TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048,
    TUint4096, U8, U16, U32, U64, U128, U256, U512, U1024, U2048, U4096, concat_limbs, hex_char,
    limbs_to_hex_buf, reify, to_hex,
};
pub use t_vec::TVec;
