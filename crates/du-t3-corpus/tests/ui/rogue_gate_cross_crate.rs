//! Cross-crate closure / sealing: rogue `impl Gate` for a foreign `zenum`
//! and `zstruct` fail with `E0119` (blanket `impl<T: Sealed> Gate for T`) and
//! `E0277` (`Sealed` is not satisfied).
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Sealed

use du_t3_corpus::{Config, Nat};

pub struct Rogue;

impl Nat::formation::Gate for Rogue {}
impl Config::formation::Gate for Rogue {}
