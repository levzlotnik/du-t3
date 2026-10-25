//! PHASE 1 — the surface AST: a type per syntax node, one top-level type per
//! `dtt!` block (full_project §`dtt-macros`). Every type carries a
//! `proc_macro2::Span` — the span discipline: a minted item is always reported
//! at its surface node.
//!
//! Read by analyze/plan/emit from T3 onward; the T2 unit tests read it now.
#![allow(dead_code)]

pub mod decl_zfn;
pub mod expr;
pub mod proof;
pub mod telescope;
pub mod zenum;
pub mod zfn;
pub mod zstruct;

use proc_macro2::Span;

use decl_zfn::DeclZfnDef;
use proof::{ProofDef, TheoremDef};
use zenum::ZenumDef;
use zfn::ZfnDef;
use zstruct::ZstructDef;

/// The entire `dtt!` block — `dtt_block ::= "{" node* "}"` (the braces are the
/// proc-macro input; this holds the contents).
#[derive(Debug)]
pub struct DttBlock {
    pub nodes: Vec<Node>,
    pub span: Span,
}

/// `node ::= zenum | zstruct | decl zfn | zfn | theorem | proof`.
#[derive(Debug)]
pub enum Node {
    Zenum(ZenumDef),
    Zstruct(ZstructDef),
    DeclZfn(DeclZfnDef),
    Zfn(ZfnDef),
    Theorem(TheoremDef),
    Proof(ProofDef),
}

impl Node {
    /// The node-kind tag — the constant in `compile_error!("not yet emitted:
    /// <kind>")` (one per node kind, per the spec).
    pub fn kind(&self) -> &'static str {
        match self {
            Node::Zenum(_) => "zenum",
            Node::Zstruct(_) => "zstruct",
            Node::DeclZfn(_) => "decl zfn",
            Node::Zfn(_) => "zfn",
            Node::Theorem(_) => "theorem",
            Node::Proof(_) => "proof",
        }
    }

    /// The node's surface span (carried by every minted item).
    pub fn span(&self) -> Span {
        match self {
            Node::Zenum(def) => def.span,
            Node::Zstruct(def) => def.span,
            Node::DeclZfn(def) => def.span,
            Node::Zfn(def) => def.span,
            Node::Theorem(def) => def.span,
            Node::Proof(def) => def.span,
        }
    }
}
