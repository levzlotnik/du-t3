//! The IR — one plan type per node kind; all decisions made here (the plan
//! layer makes the emitter dumb; full_project §`dtt-macros`). T3 populates
//! the zstruct plan; T4+ populate theirs.

pub mod decl_zfn;
pub mod proof;
pub mod zenum;
pub mod zfn;
pub mod zstruct;

use zstruct::ZstructPlan;

/// A fully-analyzed node — the emit input (a pure `plan -> TokenStream`).
pub enum NodePlan {
    /// The zstruct slice (T3) — the p10 emission.
    Zstruct(ZstructPlan),
}
