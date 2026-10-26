//! The IR — one plan type per node kind; all decisions made here (the plan
//! layer makes the emitter dumb; full_project §`dtt-macros`). T3 populated
//! the zstruct plan; T4 the zenum plan; T5 the decl zfn plan; T6 the zfn
//! plan; T7 the theorem-statement desugar (`statement.rs` — the proof-body
//! plan stays reserved for T9).

pub mod decl_zfn;
pub mod proof;
pub mod statement;
pub mod zenum;
pub mod zfn;
pub mod zstruct;

use decl_zfn::DeclZfnPlan;
use zenum::ZenumPlan;
use zfn::ZfnPlan;
use zstruct::ZstructPlan;

/// A fully-analyzed node — the emit input (a pure `plan -> TokenStream`).
pub enum NodePlan {
    /// The zstruct slice (T3) — the p10 emission.
    Zstruct(ZstructPlan),
    /// The zenum slice (T4) — the probe-07 emission + the motive machinery.
    Zenum(ZenumPlan),
    /// The decl zfn slice (T5) — the probe-16 ListBinOp emission (the
    /// coord-scheme Pi).
    DeclZfn(DeclZfnPlan),
    /// The zfn slice (T6) — the probe-16 Concat subscription (the match
    /// lowering: arms, TMD mirrors, the capture motive, Body/Fn/Apply).
    Zfn(ZfnPlan),
}
