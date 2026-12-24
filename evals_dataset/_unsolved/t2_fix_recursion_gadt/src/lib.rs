//! Bug-fix suite: recursion, indexed GADTs, dependent records, and runtime
//! `zstruct` dispatch.

pub mod gadt;
pub mod recursion;
pub mod runtime;

pub use gadt::{MkPair, NonEmptyHead, PairBox, Wrap, vec_len_at_sum};
pub use recursion::{DoubleNat, Half, SumTriple};
pub use runtime::{Meter, SimpleMeter, double_plus_usize, only_zero, read_and_consume};