//! Seal privacy: naming `formation::seal::Sealed` from downstream fails at
//! resolution with `E0603`.
//! EXPECT_ERROR: E0603
//! EXPECT_SUBSTRING: module `seal` is private

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt_corpus::Nat;

pub struct Rogue;

impl Nat::formation::seal::Sealed for Rogue {}
