//! PHASE 2 — syntax → plan; THE EMISSION LAWS LIVE HERE (full_project
//! §`dtt-macros`). T3 populated the zstruct slice (`telescope.rs`), T4 the
//! zenum slice (`zenum.rs`), T5 the decl zfn slice (`telescope.rs` +
//! `level_fold.rs`), T6 the zfn slice (`r#match.rs` — the match lowering),
//! T7 the theorem-statement desugar (`statement.rs`). The not-yet kinds
//! still report themselves (one spanned error per node) — the theorem's
//! statement now DESUGARS first (its own spanned errors surface ahead of
//! the generic report).

pub mod checks;
pub mod level_fold;
pub mod r#match;
pub mod statement;
pub mod telescope;
pub mod zenum;

use crate::diagnostics::{Error, ErrorKind};
use crate::plan::NodePlan;
use crate::plan::zenum::InferTypePolicy;
use crate::syntax::{DttBlock, Node};

/// Analyze one node into its plan — or the spanned error that replaces it
/// in the expansion (a parse-time shape the pipeline rejects, a not-yet
/// kind, or an emission-law violation).
pub fn plan_node(node: &Node) -> Result<NodePlan, Error> {
    match node {
        Node::Zstruct(def) => Ok(NodePlan::Zstruct(telescope::plan_zstruct(def)?)),
        Node::Zenum(def) => Ok(NodePlan::Zenum(zenum::plan_zenum(def)?)),
        Node::DeclZfn(def) => Ok(NodePlan::DeclZfn(telescope::plan_decl_zfn(def)?)),
        Node::Zfn(def) => Ok(NodePlan::Zfn(r#match::plan_zfn(def)?)),
        Node::Theorem(def) => {
            // T7: the statement desugar runs — `A = B` ↝ the kernel Eq's
            // four coordinates (plan/statement.rs), with the statement's
            // own spanned errors surfacing. Emission is T9's (the Forall +
            // proof-body emitters): a well-formed theorem still reports
            // itself as not yet emitted; the plan is T9's emit input.
            let _plan = statement::plan_theorem(def)?;
            Err(Error {
                inner: ErrorKind::NotYetEmitted(node.kind()),
                span: node.span(),
            })
        }
        other => Err(Error {
            inner: ErrorKind::NotYetEmitted(other.kind()),
            span: other.span(),
        }),
    }
}

/// Analyze the whole block — the per-node plans plus the BLOCK-LEVEL
/// emission laws. Law 5 (FINDINGS §2/§9): at most ONE domain-wide
/// `InferType` promotion blanket per crate — two param-headed blankets
/// over two privately-sealed AsTraits are E0119 (coherence cannot refute
/// `L: A::AsTrait ∧ L: B::AsTrait`); the second blanket's node is replaced
/// by its spanned error. Per-ctor implants (the Nat form) coexist with any
/// blanket, as do concrete-headed ones (the zstruct `Data<I>`).
pub fn plan_block(block: &DttBlock) -> Vec<Result<NodePlan, Error>> {
    let mut plans: Vec<Result<NodePlan, Error>> = block.nodes.iter().map(plan_node).collect();
    let mut blanket_owner: Option<String> = None;
    for (node, plan) in block.nodes.iter().zip(plans.iter_mut()) {
        let Node::Zenum(def) = node else { continue };
        let Ok(NodePlan::Zenum(p)) = plan else { continue };
        if !matches!(p.infer_type, InferTypePolicy::DomainBlanket) {
            continue;
        }
        if let Some(owner) = &blanket_owner {
            *plan = Err(Error {
                inner: ErrorKind::Analyze {
                    msg: format!(
                        "emission law 5: at most ONE domain-wide `InferType` promotion \
                         blanket per crate — `{owner}` already holds it (a second \
                         param-headed blanket is E0119: coherence cannot refute a type being \
                         a member of both privately-sealed AsTraits); give `{}` per-ctor \
                         implants instead",
                        def.name
                    ),
                },
                span: def.span,
            });
        } else {
            blanket_owner = Some(def.name.to_string());
        }
    }
    plans
}
