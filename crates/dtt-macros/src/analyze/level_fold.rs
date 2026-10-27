//! The argument parse rules (some_thoughts.md) → the raw `Max`/`Succ` tree —
//! NEVER normalized in the emission; rustc reduces it (p16 §7e ruling 1:
//! `InU<U, T> = Max<U, OfType<List::AsType<U, T>>>` normalizes through the
//! domain's `InferUniv` onto the reflexive `LMax` blanket). The bounds
//! ledger (law 3 / law 8) is computed per surviving node of the
//! LEDGER-normalized tree — the analysis; the emitted alias stays RAW.
//!
//! ## The parse rules (some_thoughts.md, verbatim semantics)
//!
//! | surface piece | contribution |
//! |---|---|
//! | `x: Univ` | `x` |
//! | `x: Type<W>` | `W` — **the COORD rule** (the T binder is a coordinate, like `List<U, T>`; the old bound-binder `Succ<W>` rule is DEAD — p16 ruling 1; no `Succ` node in the coord fold, hence zero `LSucc` anywhere) |
//! | `x: D::AsTrait<Arg1 = Val1, ..>` | `OfType<D::AsType<Val1, ..>>` |
//! | `x: TypeCheck<Expr>` (a term-arg bound) | `OfType<Expr>` |
//! | anything else | skip |
//! | return `D::AsTrait<..>` | `OfType<D::AsType<..>>` |
//! | return `A = B` (the Eq sugar) | nothing — the Prop tier |
//!
//! Dedup identical expressions, fold the list into the `Max`/`Succ` tree.
//!
//! ## The bounds ledger (emission law 3 + law 8)
//!
//! The LEDGER normalizes (idempotence `a ⊔ a = a`, subsumption
//! `a ⊔ lsuc a = lsuc a`, distribution `lsuc (a ⊔ b) = lsuc a ⊔ lsuc b`) —
//! the emitted fold does not. Per surviving node:
//!
//! - a `Max<A, B>` node whose `B: LMax<A>` obligation rustc cannot
//!   discharge → the bound `B: LMax<A>`. Needed exactly when `B` is a level
//!   ATOM (a parameter or a constant) distinct from `A`, or a fold subtree:
//!   two distinct abstract atoms never unify. **NOT needed when `B` is an
//!   `OfType<..>` projection** — rustc normalizes it through the domain's
//!   `InferUniv` onto the reflexive row (`U: LMax<U>`), the p16 kernel
//!   ruling (FINDINGS §1: the reflexive blanket is load-bearing); nor for
//!   two constants (the concrete rows). This is the ledger's declared
//!   boundary: an `OfType` child over a *foreign* level (one that reduces
//!   to a different parameter) would surface as E0277 at the emitted impl —
//!   rustc-as-kernel refusing an under-specified telescope; the full
//!   cross-projection analysis is driver-era work.
//! - a `Succ<W>` node → the bound `W: LSucc` (assumed where abstract —
//!   the mixed form `Succ<Max<U, V>>` carries `V: LMax<U>` **plus** the
//!   assumed `Max<U, V>: LSucc`, the p14 two-bound relocation; the cap
//!   holds at the Max node).
//!
//! The `Succ`/mixed rules are the legacy bound-binder fold's law-8
//! machinery (p12's single collapse, p14's mixed telescope) — pinned by the
//! unit tests against the exact artifact shapes; the T5 parse rules mint
//! no `Succ` pieces, so every T5 emission carries zero `LSucc`.

use crate::plan::decl_zfn::{LevelFold, LevelTree, LevelBound};

/// Dedup the pieces by canonical key ("dedup identical expressions"),
/// preserving first-occurrence order, and fold the survivors into the raw
/// tree: the two-piece fold is `Max<A, B>` (the golden's shape), longer
/// lists fold right-leaning (`Max<A, Max<B, C>>`), a lone piece is itself.
/// The bounds ledger is computed on the normalized tree (law 8).
pub fn fold(pieces: Vec<LevelTree>) -> LevelFold {
    let mut deduped: Vec<LevelTree> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for p in pieces {
        let key = p.key();
        if !seen.contains(&key) {
            seen.push(key);
            deduped.push(p);
        }
    }
    let tree = match deduped.len() {
        0 => unreachable!("the analysis rejects an empty fold before this point"),
        1 => deduped.into_iter().next().unwrap(),
        _ => {
            // right-leaning fold: Max<p0, Max<p1, ..>>
            let mut iter = deduped.into_iter().rev();
            let mut acc = iter.next().unwrap();
            for p in iter {
                acc = LevelTree::Max(Box::new(p), Box::new(acc));
            }
            acc
        }
    };
    let bounds = bounds(&tree);
    LevelFold { tree, bounds }
}

/// The law-8 normalization — the LEDGER's macro-time analysis (Agda level
/// laws; never applied to the emitted tree): idempotence, subsumption, and
/// `lsuc (a ⊔ b) = lsuc a ⊔ lsuc b` (which relocates `Succ` evidence onto
/// the Max projection — p14's falsified single-bound prediction).
pub fn normalize(tree: &LevelTree) -> LevelTree {
    match tree {
        LevelTree::Max(a, b) => {
            let a = normalize(a);
            let b = normalize(b);
            // idempotence: a ⊔ a = a
            if a.key() == b.key() {
                return a;
            }
            match (&a, &b) {
                // distribution: Succ<A> ⊔ Succ<B> ↝ Succ<Max<A, B>>
                (LevelTree::Succ(x), LevelTree::Succ(y)) => {
                    let inner = normalize(&LevelTree::Max(x.clone(), y.clone()));
                    LevelTree::Succ(Box::new(inner))
                }
                // subsumption: a ⊔ lsuc a = lsuc a (both orders — the
                // lsuc side survives)
                (LevelTree::Succ(x), _) if x.key() == b.key() => a,
                (_, LevelTree::Succ(y)) if a.key() == y.key() => b,
                _ => LevelTree::Max(Box::new(a), Box::new(b)),
            }
        }
        LevelTree::Succ(a) => LevelTree::Succ(Box::new(normalize(a))),
        leaf => leaf.clone(),
    }
}

/// The bounds ledger — law 3's per-surviving-node obligations, computed over
/// the LEDGER-normalized tree. Empty for the coord-scheme folds (the
/// ListBinOp shape: a single `Max` node whose right child is an `OfType`
/// projection — discharged by normalization + the reflexive blanket).
pub fn bounds(tree: &LevelTree) -> Vec<LevelBound> {
    let mut out = Vec::new();
    walk(&normalize(tree), &mut out);
    out
}

fn walk(tree: &LevelTree, out: &mut Vec<LevelBound>) {
    match tree {
        LevelTree::Max(a, b) => {
            push_max_bound(a, b, out);
            walk(a, out);
            walk(b, out);
        }
        LevelTree::Succ(of) => match &**of {
            // the mixed two-bound form (`Succ<Max<U, V>>`, p14): the inner
            // Max node's own projection bound FIRST (the artifact's order,
            // mixed.rs:75), then the **assumed** Succ evidence
            // (`Max<U, V>: LSucc`, mixed.rs:76).
            LevelTree::Max(a, b) => {
                push_max_bound(a, b, out);
                out.push(LevelBound::LSucc {
                    of: (**of).clone(),
                    span: of.span(),
                });
            }
            // a concrete child discharges through the LSucc rows (and L2
            // refuses — the Girard cap, correctly); no bound.
            LevelTree::Const { .. } => {}
            // an abstract child: the assumed evidence bound.
            other => out.push(LevelBound::LSucc {
                of: other.clone(),
                span: other.span(),
            }),
        },
        LevelTree::Param { .. } | LevelTree::Const { .. } | LevelTree::OfType { .. } => {}
    }
}

/// Push the `Max<A, B>` node's `B: LMax<A>` obligation if rustc cannot
/// discharge it.
fn push_max_bound(a: &LevelTree, b: &LevelTree, out: &mut Vec<LevelBound>) {
    if max_bound_needed(a, b) {
        out.push(LevelBound::LMax {
            lhs: a.clone(),
            rhs: b.clone(),
            span: b.span(),
        });
    }
}

/// Does the `Max<A, B>` node's `B: LMax<A>` obligation need a bound? Only
/// when rustc cannot discharge it: an `OfType` right child normalizes
/// through the domain's `InferUniv` onto the reflexive row (the p16 kernel
/// ruling — the golden's zero bounds); two constants hit the concrete rows;
/// everything else (param-vs-param, param-vs-const, a subtree as the right
/// child) is an abstract obligation that never unifies.
fn max_bound_needed(a: &LevelTree, b: &LevelTree) -> bool {
    if matches!(b, LevelTree::OfType { .. }) {
        return false;
    }
    if matches!(a, LevelTree::Const { .. }) && matches!(b, LevelTree::Const { .. }) {
        return false;
    }
    true
}

/// A convenience constructor for the legacy bound-binder piece —
/// `Succ<W>` — the DEAD rule's contribution, kept for the ledger's law-8
/// unit tests (the p12/p14 artifact shapes). The T5 parse rules never call
/// this.
#[allow(dead_code)]
pub fn legacy_succ(of: LevelTree) -> LevelTree {
    LevelTree::Succ(Box::new(of))
}
