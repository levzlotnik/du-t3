//! PHASE 3 — plan → TokenStream (proc-macro2 + quote). A pure function of
//! the plan: `shared.rs` holds the convention staples, `spans.rs` the span
//! discipline (every minted item carries its node's surface span — day one).
//! T2 ships the skeleton only; T3+ populate the files.

pub mod decl_zfn;
pub mod proof;
pub mod shared;
pub mod spans;
pub mod zenum;
pub mod zfn;
pub mod zstruct;
