//! `dtt` — the foundation crate: the hand-written kernel, never macro-emitted.
//!
//! Ported from `tmp/probe-16/base.rs` (the idempotent kernel: `LSucc`/`LMax`
//! with the reflexive blanket + 6 cross rows, the judgement machinery, and the
//! foundational Eq module) and reorganized per `full_project.md` §`dtt`:
//!
//! ```text
//! src/
//! ├── lib.rs          # this prelude re-exports
//! ├── univ/
//! │   ├── mod.rs      # Univ (sealed), L0/L1/L2, Type<W>, Prop, InferUniv,
//! │   │               # InferType/TypeCheck, InferProp/PropCheck (+ blankets),
//! │   │               # TypeFamily, PropFamily, Assert
//! │   └── algebra.rs  # LSucc (the Girard cap), LMax (cross rows + reflexive
//! │                   # blanket), seals, Max/Succ, OfTerm/OfType
//! ├── eq.rs           # Eq: Prop-tier formation, Refl + the UIP implant,
//! │                   # the promotion blanket, the PropFamily elim hook
//! └── teeth.rs        # the kernel regression teeth as compile-time assertions
//! ```
//!
//! `List` and all zfn/Pi machinery are NOT here by design — they are emitted
//! by `dtt-macros` (T3+); the kernel stays minimal.

pub mod univ;

// `Eq` is the kernel's domain-module spelling (`Eq::AsTrait`, `Eq::Refl`, …
// downstream); the file layout spells the file lowercase.
#[path = "eq.rs"]
#[allow(non_snake_case)]
pub mod Eq;

mod teeth;

pub use univ::{
    Assert, InferProp, InferType, InferUniv, L0, L1, L2, LMax, LSucc, Max, OfTerm, OfType, Prop,
    PropCheck, PropFamily, Succ, Type, TypeCheck, TypeFamily, Univ,
};
