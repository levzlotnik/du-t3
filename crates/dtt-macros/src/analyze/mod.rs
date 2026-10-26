//! PHASE 2 — syntax → plan; THE EMISSION LAWS LIVE HERE (full_project
//! §`dtt-macros`). T3 populates the zstruct slice (`telescope.rs`); T4+
//! populate theirs. The other node kinds still report themselves as not
//! yet emitted (one spanned error per node).

pub mod checks;
pub mod level_fold;
pub mod r#match;
pub mod telescope;

use crate::diagnostics::{Error, ErrorKind};
use crate::plan::NodePlan;
use crate::syntax::Node;

/// Analyze one node into its plan — or the spanned error that replaces it
/// in the expansion (a parse-time shape the pipeline rejects, a not-yet
/// kind, or an emission-law violation).
pub fn plan_node(node: &Node) -> Result<NodePlan, Error> {
    match node {
        Node::Zstruct(def) => Ok(NodePlan::Zstruct(telescope::plan_zstruct(def)?)),
        other => Err(Error {
            inner: ErrorKind::NotYetEmitted(other.kind()),
            span: other.span(),
        }),
    }
}
