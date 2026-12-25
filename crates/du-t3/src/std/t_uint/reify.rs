//! Zero-overhead compile-time reification (`Reify<T>`) and `&'static str`
//! lowercase hexadecimal formatting (`ReifyHex<MAX>`) for the fixed-width
//! unsigned doubling tower (`TNibble`, `TUint8`..`TUint4096`).

use du_t3_core::{Eval, HasEval};

use crate::std::{TBool, TOrdering};

use super::nibble::TNibble;
use super::tower::{
    TUint8, TUint16, TUint32, TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048,
    TUint4096,
};

/// Compile-time reification of a canonical DTT normal form into a Rust `const`
/// value of type `T`.
pub trait Reify<T> {
    /// The reified compile-time constant value.
    const VALUE: T;
}

/// Reify any evaluating DTT term `X` into a `const` value of type `T`.
pub const fn reify<T, X: HasEval>() -> T
where
    Eval<X>: Reify<T>,
{
    <Eval<X> as Reify<T>>::VALUE
}

/// Lowercase ASCII hex digit for a 4-bit nibble (`0..=15`).
pub const fn hex_char(n: u8) -> u8 {
    const TABLE: &[u8; 16] = b"0123456789abcdef";
    TABLE[(n & 0x0f) as usize]
}

/// Concatenate two little-endian `u64` limb arrays (`lo` first, then `hi`).
pub const fn concat_limbs<const HALF: usize, const FULL: usize>(
    lo: [u64; HALF],
    hi: [u64; HALF],
) -> [u64; FULL] {
    let mut out = [0u64; FULL];
    let mut i = 0;
    while i < HALF {
        out[i] = lo[i];
        out[HALF + i] = hi[i];
        i += 1;
    }
    out
}

/// Format little-endian `u64` limbs as fixed-width MSB-first lowercase ASCII
/// hex digits (`N * 16` bytes) into a scratch buffer of capacity `MAX`.
pub const fn limbs_to_hex_buf<const N: usize, const MAX: usize>(
    limbs: [u64; N],
) -> ([u8; MAX], usize) {
    let mut buf = [0u8; MAX];
    let total = N * 16;
    let mut idx = 0;
    while idx < N {
        let word = limbs[N - 1 - idx];
        let mut nib = 0;
        while nib < 16 {
            let shift = (15 - nib) * 4;
            buf[idx * 16 + nib] = hex_char(((word >> shift) & 0x0f) as u8);
            nib += 1;
        }
        idx += 1;
    }
    (buf, total)
}

/// Format a small integer (`u8`..`u128`) as fixed-width MSB-first lowercase hex.
const fn small_to_hex_buf<const DIGITS: usize, const MAX: usize>(val: u128) -> ([u8; MAX], usize) {
    let mut buf = [0u8; MAX];
    let mut i = 0;
    while i < DIGITS {
        let shift = (DIGITS - 1 - i) * 4;
        buf[i] = hex_char(((val >> shift) & 0x0f) as u8);
        i += 1;
    }
    (buf, DIGITS)
}

/// Compile-time fixed-width lowercase hexadecimal string reification
/// (`const HEX: &'static str`), with default capacity `1024` (covering up to a
/// full 4096-bit `TUint4096`).
pub trait ReifyHex<const MAX: usize = 1024> {
    /// `(buffer, byte_len)` filled with MSB-first lowercase ASCII hex digits.
    const HEX_BUF: ([u8; MAX], usize);

    /// Exact-length `&'static str` slice of `HEX_BUF` computed at compile time.
    const HEX: &'static str = match core::str::from_utf8(Self::HEX_BUF.0.split_at(Self::HEX_BUF.1).0)
    {
        Ok(s) => s,
        Err(_) => panic!("non-UTF-8 hex buffer"),
    };
}

/// Reify any evaluating DTT term `X` into its compile-time `&'static str`
/// fixed-width lowercase hexadecimal representation.
pub const fn to_hex<X: HasEval>() -> &'static str
where
    Eval<X>: ReifyHex<1024>,
{
    <Eval<X> as ReifyHex<1024>>::HEX
}

impl Reify<bool> for TBool::True {
    const VALUE: bool = true;
}

impl Reify<bool> for TBool::False {
    const VALUE: bool = false;
}

impl Reify<core::cmp::Ordering> for TOrdering::Less {
    const VALUE: core::cmp::Ordering = core::cmp::Ordering::Less;
}

impl Reify<core::cmp::Ordering> for TOrdering::Equal {
    const VALUE: core::cmp::Ordering = core::cmp::Ordering::Equal;
}

impl Reify<core::cmp::Ordering> for TOrdering::Greater {
    const VALUE: core::cmp::Ordering = core::cmp::Ordering::Greater;
}

impl<B0: Reify<bool>, B1: Reify<bool>, B2: Reify<bool>, B3: Reify<bool>> Reify<u8>
    for TNibble::Data<B0, B1, B2, B3>
{
    const VALUE: u8 = (B0::VALUE as u8)
        | ((B1::VALUE as u8) << 1)
        | ((B2::VALUE as u8) << 2)
        | ((B3::VALUE as u8) << 3);
}

impl<const MAX: usize, B0: Reify<bool>, B1: Reify<bool>, B2: Reify<bool>, B3: Reify<bool>>
    ReifyHex<MAX> for TNibble::Data<B0, B1, B2, B3>
{
    const HEX_BUF: ([u8; MAX], usize) = small_to_hex_buf::<1, MAX>(<Self as Reify<u8>>::VALUE as u128);
}

impl<I: TUint8::Interface> Reify<u8> for TUint8::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u8>,
    Eval<I::Lo>: Reify<u8>,
{
    const VALUE: u8 = (<Eval<I::Hi> as Reify<u8>>::VALUE << 4) | <Eval<I::Lo> as Reify<u8>>::VALUE;
}

impl<const MAX: usize, I: TUint8::Interface> ReifyHex<MAX> for TUint8::Data<I>
where
    Self: Reify<u8>,
{
    const HEX_BUF: ([u8; MAX], usize) = small_to_hex_buf::<2, MAX>(<Self as Reify<u8>>::VALUE as u128);
}

impl<I: TUint16::Interface> Reify<u16> for TUint16::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u8>,
    Eval<I::Lo>: Reify<u8>,
{
    const VALUE: u16 = ((<Eval<I::Hi> as Reify<u8>>::VALUE as u16) << 8)
        | (<Eval<I::Lo> as Reify<u8>>::VALUE as u16);
}

impl<const MAX: usize, I: TUint16::Interface> ReifyHex<MAX> for TUint16::Data<I>
where
    Self: Reify<u16>,
{
    const HEX_BUF: ([u8; MAX], usize) =
        small_to_hex_buf::<4, MAX>(<Self as Reify<u16>>::VALUE as u128);
}

impl<I: TUint32::Interface> Reify<u32> for TUint32::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u16>,
    Eval<I::Lo>: Reify<u16>,
{
    const VALUE: u32 = ((<Eval<I::Hi> as Reify<u16>>::VALUE as u32) << 16)
        | (<Eval<I::Lo> as Reify<u16>>::VALUE as u32);
}

impl<const MAX: usize, I: TUint32::Interface> ReifyHex<MAX> for TUint32::Data<I>
where
    Self: Reify<u32>,
{
    const HEX_BUF: ([u8; MAX], usize) =
        small_to_hex_buf::<8, MAX>(<Self as Reify<u32>>::VALUE as u128);
}

impl<I: TUint64::Interface> Reify<u64> for TUint64::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u32>,
    Eval<I::Lo>: Reify<u32>,
{
    const VALUE: u64 = ((<Eval<I::Hi> as Reify<u32>>::VALUE as u64) << 32)
        | (<Eval<I::Lo> as Reify<u32>>::VALUE as u64);
}

impl<const MAX: usize, I: TUint64::Interface> ReifyHex<MAX> for TUint64::Data<I>
where
    Self: Reify<u64>,
{
    const HEX_BUF: ([u8; MAX], usize) =
        small_to_hex_buf::<16, MAX>(<Self as Reify<u64>>::VALUE as u128);
}

impl<I: TUint128::Interface> Reify<u128> for TUint128::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u64>,
    Eval<I::Lo>: Reify<u64>,
{
    const VALUE: u128 = ((<Eval<I::Hi> as Reify<u64>>::VALUE as u128) << 64)
        | (<Eval<I::Lo> as Reify<u64>>::VALUE as u128);
}

impl<I: TUint128::Interface> Reify<[u64; 2]> for TUint128::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u64>,
    Eval<I::Lo>: Reify<u64>,
{
    const VALUE: [u64; 2] = [
        <Eval<I::Lo> as Reify<u64>>::VALUE,
        <Eval<I::Hi> as Reify<u64>>::VALUE,
    ];
}

impl<const MAX: usize, I: TUint128::Interface> ReifyHex<MAX> for TUint128::Data<I>
where
    Self: Reify<u128>,
{
    const HEX_BUF: ([u8; MAX], usize) = small_to_hex_buf::<32, MAX>(<Self as Reify<u128>>::VALUE);
}

macro_rules! impl_reify_limbs_and_hex {
    ($Name:ident, $half:literal, $full:literal) => {
        impl<I: $Name::Interface> Reify<[u64; $full]> for $Name::Data<I>
        where
            I::Hi: HasEval,
            I::Lo: HasEval,
            Eval<I::Hi>: Reify<[u64; $half]>,
            Eval<I::Lo>: Reify<[u64; $half]>,
        {
            const VALUE: [u64; $full] = concat_limbs::<$half, $full>(
                <Eval<I::Lo> as Reify<[u64; $half]>>::VALUE,
                <Eval<I::Hi> as Reify<[u64; $half]>>::VALUE,
            );
        }

        impl<const MAX: usize, I: $Name::Interface> ReifyHex<MAX> for $Name::Data<I>
        where
            Self: Reify<[u64; $full]>,
        {
            const HEX_BUF: ([u8; MAX], usize) =
                limbs_to_hex_buf::<$full, MAX>(<Self as Reify<[u64; $full]>>::VALUE);
        }
    };
}

impl_reify_limbs_and_hex!(TUint256, 2, 4);
impl_reify_limbs_and_hex!(TUint512, 4, 8);
impl_reify_limbs_and_hex!(TUint1024, 8, 16);
impl_reify_limbs_and_hex!(TUint2048, 16, 32);
impl_reify_limbs_and_hex!(TUint4096, 32, 64);
