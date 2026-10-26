//! PHASE 3 — plan → TokenStream (proc-macro2 + quote). A pure function of
//! the plan: `shared.rs` holds the convention staples and the plan
//! printers, `spans.rs` the span discipline (every minted item carries its
//! node's surface span — day one). T3 populated the zstruct emitter, T4 the
//! zenum emitter, T5 the decl zfn emitter, T6 the zfn emitter (the match
//! lowering — the Concat subscription); T7+ populate theirs.

pub mod decl_zfn;
pub mod proof;
pub mod shared;
pub mod spans;
pub mod zenum;
pub mod zfn;
pub mod zstruct;

use proc_macro2::TokenStream;

use crate::plan::NodePlan;

/// Emit one analyzed node — a pure `plan -> TokenStream`.
pub(crate) fn emit_node(plan: &NodePlan) -> TokenStream {
    match plan {
        NodePlan::Zstruct(p) => zstruct::emit(p),
        NodePlan::Zenum(p) => zenum::emit(p),
        NodePlan::DeclZfn(p) => decl_zfn::emit(p),
        NodePlan::Zfn(p) => zfn::emit(p),
    }
}
