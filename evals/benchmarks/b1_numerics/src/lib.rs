//! Compile-time fixed-width unsigned integer arithmetic (`TUint8`..`TUint2048`)
//! built over a 4-bit [`nibble::TNibble`] core under `du-t3`'s MLTT + NbE ABI,
//! scaling all the way to compile-time `TUint1024::Mul<A, B>: TUint2048::Value`
//! with zero-dependency `#![no_std]` reification to `[u64; N]` and `&'static str`.

#![no_std]

pub mod fixed;
pub mod nibble;
pub mod reify;

pub use reify::{Reify, ReifyHex, reify, to_hex};
