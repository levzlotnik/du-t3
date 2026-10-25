//! The IR — one plan type per node kind; all decisions made here (the plan
//! layer makes the emitter dumb; full_project §`dtt-macros`). T2 ships the
//! skeleton only; T3+ populate the files.

pub mod decl_zfn;
pub mod proof;
pub mod zenum;
pub mod zfn;
pub mod zstruct;
