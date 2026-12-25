//! `du_t3::std::uint`: fixed-width unsigned integer doubling tower
//! (`TNibble`, `TUint8`..`TUint4096`) built on `zstruct` records and
//! Karatsuba multiplication.
//!
//! - `TNibble` (4-bit `zenum`) provides 1-bit full adder/subtractor/comparator
//!   and 4-bit add, subtract, compare, multiply, and bitwise operations.
//! - `TUint8` and `TUint16` use schoolbook multiplication; `TUint32`..`TUint2048`
//!   use 3-multiplication additive Karatsuba widening multiplication over
//!   `_Let_d` diamond DAGs so `TUint2048::Mul<A, B>: TUint4096::Value` evaluates
//!   at compile time within `rustc`'s default `recursion_limit = 128`.
//! - Every width provides a `$crate`-relative `TUint<W>::lit!(...)` macro
//!   (decimal, `0x`, `0o`, or `0b` up to `W` bits) expanding directly to a
//!   canonical `TUint<W>::Value`, plus zero-overhead `const` reification
//!   (`Reify<T>`, `reify`, `ReifyHex`, `to_hex`).

mod nibble;
mod reify;
mod tower;

pub use nibble::{
    NibbleZero, TAddNibble, TBitDiff, TBitSum, TMulNibble, TNibble, TSubNibble,
};
pub use reify::{Reify, ReifyHex, concat_limbs, hex_char, limbs_to_hex_buf, reify, to_hex};
pub use tower::{
    TAdd8, TAdd16, TAdd32, TAdd64, TAdd128, TAdd256, TAdd512, TAdd1024, TAdd2048, TAdd4096, TSub8,
    TSub16, TSub32, TSub64, TSub128, TSub256, TSub512, TSub1024, TSub2048, TSub4096, TUint8,
    TUint16, TUint32, TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048, TUint4096, U8,
    U16, U32, U64, U128, U256, U512, U1024, U2048, U4096,
};

/// Unified fixed-width unsigned integer literal macro:
/// `t_uint::lit!(<number> as u{4,8,16,32,64,128,256,512,1024,2048,4096})`.
///
/// Accepts decimal, `0x`, `0o`, and `0b` literals (with `_` separators),
/// expanding directly to a canonical `TNibble::Value` (`u4`) or
/// `TUint<W>::Value` (`u8`..`u4096`) with zero `Eval` overhead. Every path is
/// `$crate`-relative so the macro works from any crate without extra imports.
#[doc(hidden)]
#[macro_export]
macro_rules! __du_t3_t_uint_lit {
    ($n:literal as u4) => { $crate::std::TNibble::lit!($n) };
    ($n:literal as u8) => { $crate::std::TUint8::lit!($n) };
    ($n:literal as u16) => { $crate::std::TUint16::lit!($n) };
    ($n:literal as u32) => { $crate::std::TUint32::lit!($n) };
    ($n:literal as u64) => { $crate::std::TUint64::lit!($n) };
    ($n:literal as u128) => { $crate::std::TUint128::lit!($n) };
    ($n:literal as u256) => { $crate::std::TUint256::lit!($n) };
    ($n:literal as u512) => { $crate::std::TUint512::lit!($n) };
    ($n:literal as u1024) => { $crate::std::TUint1024::lit!($n) };
    ($n:literal as u2048) => { $crate::std::TUint2048::lit!($n) };
    ($n:literal as u4096) => { $crate::std::TUint4096::lit!($n) };
}

/// Unified fixed-width unsigned integer literal macro:
/// `t_uint::lit!(<number> as u{4,8,16,32,64,128,256,512,1024,2048,4096})`.
///
/// # Example
///
/// ```
/// du_t3::setup!();
/// use du_t3::std::{TUint32, reify, t_uint};
///
/// type A = t_uint::lit!(0xDEAD_BEEF as u32);
/// type B = t_uint::lit!(42 as u32);
/// assert_eq!(reify::<u64, TUint32::Mul<A, B>>(), 0xDEAD_BEEFu64 * 42);
/// ```
#[doc(inline)]
pub use crate::__du_t3_t_uint_lit as lit;
