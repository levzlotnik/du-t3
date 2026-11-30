//! Cross-crate closure / sealing: rogue `impl Gate` for a foreign `zenum`,
//! `zstruct`, and `decl zfn` all fail with `E0277` (`Sealed` is not
//! satisfied).
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Sealed

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt_corpus::{Config, ListBinOp, Nat};

pub struct Rogue;

impl Nat::formation::Gate for Rogue {}
impl Config::formation::Gate for Rogue {}
impl ListBinOp::formation::Gate for Rogue {}
