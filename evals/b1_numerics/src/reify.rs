//! Compile-time reification (`Reify<T>`) and `&'static str` hex formatting
//! (`ReifyHex<MAX>`) for DTT terms.

use du_t3::std::{TBool, TOrdering};
use du_t3::{Eval, HasEval};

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

/// Compile-time lowercase hexadecimal string reification (`const HEX: &'static str`)
/// with a configurable fixed scratch buffer capacity `MAX` (default `512`, enough
/// for a full 2048-bit `TUint2048` = 512 hex digits).
pub trait ReifyHex<const MAX: usize = 512> {
    /// `(buffer, byte_len)` filled with ASCII hex digits (MSB first).
    const HEX_BUF: ([u8; MAX], usize);

    /// Exact-length `&'static str` slice of `HEX_BUF` computed at compile time.
    const HEX: &'static str = match core::str::from_utf8(Self::HEX_BUF.0.split_at(Self::HEX_BUF.1).0)
    {
        Ok(s) => s,
        Err(_) => panic!("non-UTF-8 hex buffer"),
    };
}

/// Reify any evaluating DTT term `X` into its compile-time `&'static str`
/// hexadecimal representation.
pub const fn to_hex<X: HasEval>() -> &'static str
where
    Eval<X>: ReifyHex<512>,
{
    <Eval<X> as ReifyHex<512>>::HEX
}

/// Lowercase ASCII hex digit for a 4-bit nibble (`0..=15`).
pub const fn hex_char(n: u8) -> u8 {
    const TABLE: &[u8; 16] = b"0123456789abcdef";
    TABLE[(n & 0x0f) as usize]
}

/// Concatenate two `(buf, len)` ASCII hex buffers at compile time (`hi` followed by `lo`).
pub const fn concat_hex<const MAX: usize>(
    hi: ([u8; MAX], usize),
    lo: ([u8; MAX], usize),
) -> ([u8; MAX], usize) {
    let mut out = [0u8; MAX];
    let mut i = 0;
    while i < hi.1 {
        out[i] = hi.0[i];
        i += 1;
    }
    let mut j = 0;
    while j < lo.1 {
        out[hi.1 + j] = lo.0[j];
        j += 1;
    }
    (out, hi.1 + lo.1)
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
