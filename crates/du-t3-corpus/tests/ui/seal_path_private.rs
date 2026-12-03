//! Seal privacy: naming `formation::seal::Sealed` from downstream fails at
//! resolution with `E0603`.
//! EXPECT_ERROR: E0603
//! EXPECT_SUBSTRING: module `seal` is private

use du_t3_corpus::Nat;

pub struct Rogue;

impl Nat::formation::seal::Sealed for Rogue {}
