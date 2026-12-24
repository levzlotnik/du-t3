//! Tier-2 Eval B6: Multi-failure DTT debugging & repair (`fix` workflow).

pub mod gadt_and_records;
pub mod recursion;
pub mod runtime;

pub use gadt_and_records::{NonEmptyHead, PairBox, Wrap, vec_len_at_sum};
pub use recursion::{DoubleNat, Half, SumTriple};
pub use runtime::{Meter, SimpleMeter, double_plus_usize, read_and_consume};
