//! Unit tests over the internal pipeline (the proc-macro entry is exercised
//! through the `compile_fail`/pos doctests in `lib.rs`; the rustc-checked
//! use case lives in `dtt-corpus`; the probe-10 golden comparison in
//! `golden.rs`).
//!
//! Spans: unit tests run under the proc-macro2 fallback tokeniser, where all
//! spans compare equal — the span *discipline* (an error carries its
//! offending token's span; a minted item its node's span) is structural in
//! the cursor/parser and is exercised end-to-end through rustc by the
//! doctests.

use std::str::FromStr;

use proc_macro2::TokenStream;

use crate::convention::{members, minted, modules, traits};
use crate::diagnostics::{ErrorKind, ParseErrorKind};
use crate::parse::{parse_dtt_block, Cursor};
use crate::syntax::decl_zfn::Codomain;
use crate::syntax::expr::{AsArg, Expr, LevelExpr, Path};
use crate::syntax::telescope::BoundRhs;
use crate::syntax::zenum::CtorArg;
use crate::syntax::zfn::ZfnBody;
use crate::syntax::zstruct::Member;
use crate::syntax::{DttBlock, Node};

// ── fixtures (the surface examples from dtt_design.md and some_thoughts.md) ──

const ZENUM_LIST: &str = r#"
zenum List<U: Universe, T: Type<U>>: Type<U> {
    Nil<U, T>,
    Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
}"#;

const ZENUM_NAT: &str = r#"
zenum Nat: Type<L1> { Zero, Succ<N: Nat::AsTrait> }"#;

const ZENUM_WITH_TARGET: &str = r#"
zenum Eq2<U: Universe, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>: Type<LProp> {
    Refl<U, T, X>: Eq2::AsTrait<U, T, X, X>
}"#;

const ZSTRUCT_SCHEMA: &str = r#"
zstruct Schema: Type<L1> {
    type Entity: Entity + ?Sized;
    type Super: SuperType<Self::Entity>;
    type CSlot: CSlot;
    type V: Sense;
    type Container: Container<Self::V>;
    type Generator: GlobalGenerator<Self::Entity, Self::CSlot, V = Self::V, Container = Self::Container>;
    type Verifier: GlobalVerifier<Self::Entity, Self::CSlot, V = Self::V>;
    const GENERATOR: Self::Generator;
    const VERIFIER: Self::Verifier;
    type SomeGAT<X: XBound>: SomeGATBound<Self>;
    fn describe() -> String;
}"#;

const ZSTRUCT_WITH_TELESCOPE: &str = r#"
zstruct Rec<U: Universe, T: Type<U>>: Type<U> {
    type F: SomeTrait<U>;
    fn size(x: T) -> T;
}"#;

const DECL_ZFN_LISTBINOP: &str = r#"
decl zfn ListBinOp<
    U: Univ,
    T: Type<U>,
    L1: List::AsTrait<U = U, T = T>,
    L2: List::AsTrait<U = U, T = T>
>: List::AsTrait<U = U, T = T>;"#;

const DECL_ZFN_EQ_SUGAR: &str = r#"
decl zfn F<U: Universe>: Concat::Apply<U, U> = U;"#;

const ZFN_CONCAT: &str = r#"
zfn Concat: ListBinOp<
    U: Universe, T: Type<U>,
    L1: List::AsTrait<U = U, T = T>,
    L2: List::AsTrait<U = U, T = T>
>
{
    match L1 as List::AsTrait<U = U, T = T> {
        List::Nil<U, T> => L2,
        List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
            List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
    }
}"#;

const ZFN_CONCATCONGR: &str = r#"
zfn ConcatCongr: EqConcat<
    U: Universe, T: Type<U>,
    L: List::AsTrait<U = U, T = T>,
    L1: List::AsTrait<U = U, T = T>,
    L2: List::AsTrait<U = U, T = T>,
    H_Eq: L1 = L2
>
{
    Eq::congr!(H_Eq: L1 = L2, Z => Concat::Apply<U, T, L, Z>)
}"#;

const THEOREM_CONCATNIL: &str = r#"
theorem ConcatNil<U: Universe, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
    Concat::Apply<U, T, L, List::Nil<U, T>> = L;"#;

const PROOF_WITNESS: &str = r#"
proof ConcatNil { Eq::Refl<U, T, List::Nil<U, T>> }"#;

const PROOF_APPEAL: &str = r#"
proof ConcatNil { ConcatNil::Apply<U, T, L> }"#;

const PROOF_INDUCTION: &str = r#"
proof ConcatNil {
    match L as List::AsTrait<U = U, T = T> {
        List::Nil<U, T> => Eq::Refl<U, T, List::Nil<U, T>>,
        List::Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> => Eq::Refl<U, T, Tail>,
    }
}"#;

// ── helpers ──

fn parse_ok(src: &str) -> DttBlock {
    let ts = TokenStream::from_str(src).expect("tokenization failed");
    let mut cur = Cursor::new(ts);
    parse_dtt_block(&mut cur).expect("parse failed")
}

fn parse_err(src: &str) -> crate::diagnostics::Error {
    let ts = TokenStream::from_str(src).expect("tokenization failed");
    let mut cur = Cursor::new(ts);
    parse_dtt_block(&mut cur).expect_err("parse unexpectedly succeeded")
}

fn one_node(src: &str) -> Node {
    let block = parse_ok(src);
    assert_eq!(block.nodes.len(), 1, "expected exactly one node");
    block.nodes.into_iter().next().unwrap()
}

fn id(id: &proc_macro2::Ident) -> String {
    id.to_string()
}

fn expr_ident_str(expr: &Expr) -> String {
    match expr {
        Expr::Ident(i) => id(i),
        _ => panic!("expected a bare-ident expr, got {expr:?}"),
    }
}

// ── the empty block ──

#[test]
fn empty_block_is_ok_and_expands_to_nothing() {
    let block = parse_ok("");
    assert!(block.nodes.is_empty());
    assert!(crate::expand(TokenStream::new()).is_empty());
    // whitespace/comments only — same thing.
    let ws = TokenStream::from_str("  \n").unwrap();
    assert!(crate::expand(ws).is_empty());
}

// ── zenum ──

#[test]
fn zenum_list_parses() {
    let Node::Zenum(def) = one_node(ZENUM_LIST) else {
        panic!("not a zenum");
    };
    assert_eq!(id(&def.name), "List");
    assert_eq!(def.telescope.bounds.len(), 2);
    assert!(matches!(
        def.telescope.bounds[0].rhs,
        BoundRhs::Universe { .. }
    ));
    match &def.telescope.bounds[1].rhs {
        BoundRhs::Type(LevelExpr::Param(p)) => assert_eq!(id(p), "U"),
        other => panic!("T's bound should be Type<U>, got {other:?}"),
    }
    match &def.level {
        LevelExpr::Param(p) => assert_eq!(id(p), "U"),
        other => panic!("head level should be U, got {other:?}"),
    }
    assert_eq!(def.ctors.len(), 2);

    let nil = &def.ctors[0];
    assert_eq!(id(&nil.name), "Nil");
    assert!(nil.target.is_none());
    assert_eq!(nil.args.len(), 2);
    assert!(matches!(&nil.args[0], CtorArg::Expr(e) if id_match(e, "U")));
    assert!(matches!(&nil.args[1], CtorArg::Expr(e) if id_match(e, "T")));

    let cons = &def.ctors[1];
    assert_eq!(id(&cons.name), "Cons");
    assert!(cons.target.is_none());
    assert_eq!(cons.args.len(), 4);
    // U, T re-instantiated; Head: TypeCheck<T>; Tail: List::AsTrait<U = U, T = T>.
    assert!(matches!(&cons.args[0], CtorArg::Expr(e) if id_match(e, "U")));
    assert!(matches!(&cons.args[1], CtorArg::Expr(e) if id_match(e, "T")));
    match &cons.args[2] {
        CtorArg::Binding(b) => {
            assert_eq!(id(&b.ident), "Head");
            assert!(matches!(b.rhs, BoundRhs::TypeCheck(_)));
        }
        other => panic!("Head should be a pattern binding, got {other:?}"),
    }
    match &cons.args[3] {
        CtorArg::Binding(b) => {
            assert_eq!(id(&b.ident), "Tail");
            match &b.rhs {
                BoundRhs::AsTrait(r) => {
                    assert_eq!(id(&r.domain), "List");
                    assert_eq!(r.args.len(), 2);
                    assert!(matches!(&r.args[0], AsArg::Coord(_)));
                    assert!(matches!(&r.args[1], AsArg::Coord(_)));
                }
                other => panic!("Tail's bound should be AsTrait, got {other:?}"),
            }
        }
        other => panic!("Tail should be a pattern binding, got {other:?}"),
    }
}

#[test]
fn zenum_nat_fixed_level_no_telescope_parses() {
    let Node::Zenum(def) = one_node(ZENUM_NAT) else {
        panic!("not a zenum");
    };
    assert!(def.telescope.bounds.is_empty());
    match &def.level {
        LevelExpr::Const { level, .. } => {
            assert!(matches!(level.kind, crate::syntax::expr::LevelKind::L1));
        }
        other => panic!("Nat's level should be L1, got {other:?}"),
    }
    assert_eq!(def.ctors.len(), 2);
    let succ = &def.ctors[1];
    assert_eq!(id(&succ.name), "Succ");
    match &succ.args[0] {
        CtorArg::Binding(b) => {
            assert_eq!(id(&b.ident), "N");
            match &b.rhs {
                BoundRhs::AsTrait(r) => {
                    assert_eq!(id(&r.domain), "Nat");
                    assert!(r.args.is_empty()); // bare `Nat::AsTrait`
                }
                other => panic!("N's bound should be AsTrait, got {other:?}"),
            }
        }
        other => panic!("Succ's arg should be a binding, got {other:?}"),
    }
}

#[test]
fn zenum_ctor_target_parses() {
    let Node::Zenum(def) = one_node(ZENUM_WITH_TARGET) else {
        panic!("not a zenum");
    };
    match &def.level {
        LevelExpr::Const { level, .. } => {
            assert!(matches!(level.kind, crate::syntax::expr::LevelKind::LProp));
        }
        other => panic!("Eq2's level should be LProp, got {other:?}"),
    }
    let refl = &def.ctors[0];
    assert_eq!(id(&refl.name), "Refl");
    let target = refl.target.as_ref().expect("Refl carries a target");
    assert_eq!(id(&target.domain), "Eq2");
    assert_eq!(target.args.len(), 4);
    assert!(matches!(&target.args[0], AsArg::Expr(e) if id_match(e, "U")));
    assert!(matches!(&target.args[3], AsArg::Expr(e) if id_match(e, "X")));
}

// ── zstruct ──

#[test]
fn zstruct_schema_parses() {
    let Node::Zstruct(def) = one_node(ZSTRUCT_SCHEMA) else {
        panic!("not a zstruct");
    };
    assert_eq!(id(&def.name), "Schema");
    assert!(def.telescope.bounds.is_empty());
    match &def.level {
        LevelExpr::Const { level, .. } => {
            assert!(matches!(level.kind, crate::syntax::expr::LevelKind::L1));
        }
        other => panic!("Schema's level should be L1, got {other:?}"),
    }
    assert_eq!(def.members.len(), 11);

    // `type Entity: Entity + ?Sized;`
    match &def.members[0] {
        Member::TypeField { name, bound, .. } => {
            assert_eq!(id(name), "Entity");
            assert_eq!(bound.traits.len(), 1);
            assert_eq!(id(&bound.traits[0]), "Entity");
            assert!(bound.possibly_unsized);
        }
        other => panic!("member 0 should be a type field, got {other:?}"),
    }
    // `type Generator: GlobalGenerator<Self::Entity, Self::CSlot, V = Self::V, Container = Self::Container>;`
    match &def.members[5] {
        Member::TypeField { name, bound, .. } => {
            assert_eq!(id(name), "Generator");
            assert_eq!(bound.args.len(), 4);
            assert!(matches!(&bound.args[0], AsArg::Expr(Expr::SelfPath { .. })));
            assert!(matches!(&bound.args[2], AsArg::Coord(c) if id(&c.ident) == "V"));
            assert!(matches!(&bound.args[3], AsArg::Coord(c) if id(&c.ident) == "Container"));
        }
        other => panic!("member 5 should be a type field, got {other:?}"),
    }
    // `const GENERATOR: Self::Generator;`
    match &def.members[7] {
        Member::ConstField { name, ty, .. } => {
            assert_eq!(id(name), "GENERATOR");
            assert!(matches!(ty, Expr::SelfPath { .. }));
        }
        other => panic!("member 7 should be a const field, got {other:?}"),
    }
    // `type SomeGAT<X: XBound>: SomeGATBound<Self>;`
    match &def.members[9] {
        Member::GatMember { name, args, bound, .. } => {
            assert_eq!(id(name), "SomeGAT");
            assert_eq!(args.len(), 1);
            assert_eq!(id(&args[0].ident), "X");
            assert_eq!(id(&args[0].bound.traits[0]), "XBound");
            assert_eq!(id(&bound.traits[0]), "SomeGATBound");
            assert_eq!(bound.args.len(), 1);
        }
        other => panic!("member 9 should be a GAT member, got {other:?}"),
    }
    // `fn describe() -> String;`
    match &def.members[10] {
        Member::FnMember { name, params, ret, .. } => {
            assert_eq!(id(name), "describe");
            assert!(params.is_empty());
            assert!(matches!(ret, Expr::Ident(i) if id(i) == "String"));
        }
        other => panic!("member 10 should be a fn member, got {other:?}"),
    }
}

#[test]
fn zstruct_with_telescope_and_fn_params_parses() {
    let Node::Zstruct(def) = one_node(ZSTRUCT_WITH_TELESCOPE) else {
        panic!("not a zstruct");
    };
    assert_eq!(def.telescope.bounds.len(), 2);
    match &def.members[1] {
        Member::FnMember { params, ret, .. } => {
            assert_eq!(params.len(), 1);
            assert_eq!(id(&params[0].ident), "x");
            assert!(matches!(ret, Expr::Ident(i) if id(i) == "T"));
        }
        other => panic!("member 1 should be a fn member, got {other:?}"),
    }
}

// ── decl zfn ──

#[test]
fn decl_zfn_listbinop_parses() {
    let Node::DeclZfn(def) = one_node(DECL_ZFN_LISTBINOP) else {
        panic!("not a decl zfn");
    };
    assert_eq!(id(&def.name), "ListBinOp");
    assert_eq!(def.telescope.bounds.len(), 4);
    // the some_thoughts spelling `U: Univ` is accepted as the Universe bound
    assert!(matches!(def.telescope.bounds[0].rhs, BoundRhs::Universe { .. }));
    assert_eq!(id(&def.telescope.bounds[0].ident), "U");
    match &def.telescope.bounds[1].rhs {
        BoundRhs::Type(LevelExpr::Param(p)) => assert_eq!(id(p), "U"),
        other => panic!("T's bound should be Type<U>, got {other:?}"),
    }
    assert!(matches!(
        &def.telescope.bounds[2].rhs,
        BoundRhs::AsTrait(r) if id(&r.domain) == "List"
    ));
    match &def.codomain {
        Codomain::AsTrait(r) => {
            assert_eq!(id(&r.domain), "List");
            assert_eq!(r.args.len(), 2);
        }
        other => panic!("codomain should be AsTrait, got {other:?}"),
    }
}

#[test]
fn decl_zfn_eq_sugar_codomain_parses() {
    let Node::DeclZfn(def) = one_node(DECL_ZFN_EQ_SUGAR) else {
        panic!("not a decl zfn");
    };
    match &def.codomain {
        Codomain::EqSugar(lhs, rhs) => {
            assert!(matches!(lhs, Expr::Apply { .. })); // Concat::Apply<..>
            assert!(matches!(rhs, Expr::Ident(i) if id(i) == "U"));
        }
        other => panic!("codomain should be EqSugar, got {other:?}"),
    }
}

// ── zfn ──

#[test]
fn zfn_concat_parses() {
    let Node::Zfn(def) = one_node(ZFN_CONCAT) else {
        panic!("not a zfn");
    };
    assert_eq!(id(&def.name), "Concat");
    // the decl is referenced by name → path only (the local-macro ruling):
    assert_eq!(id(&def.decl), "ListBinOp");
    assert_eq!(def.restated_telescope.bounds.len(), 4);
    let ZfnBody::Match(m) = &def.body else {
        panic!("Concat's body should be a match");
    };
    assert_eq!(id(&m.scrutinee), "L1");
    assert_eq!(id(&m.scrutinee_ty.domain), "List");
    assert_eq!(m.arms.len(), 2);

    // Nil arm: `List::Nil<U, T> => L2`
    let nil_arm = &m.arms[0];
    assert_eq!(id(&nil_arm.pattern.name), "Nil");
    assert_eq!(id(nil_arm.pattern.domain.as_ref().unwrap()), "List");
    assert_eq!(nil_arm.pattern.args.len(), 2); // the coord re-instantiations
    assert!(matches!(&nil_arm.rhs, ZfnBody::Expr(e) if id_match(e, "L2")));

    // Cons arm: pattern with two fresh bindings (the coords omitted at the
    // surface — the ctor point inherits the scrutinee's); RHS a Cons whose
    // last arg is the recursive call `Concat::Apply<Tail, L2>` (the IH).
    let cons_arm = &m.arms[1];
    assert_eq!(id(&cons_arm.pattern.name), "Cons");
    assert_eq!(cons_arm.pattern.args.len(), 2);
    assert!(matches!(&cons_arm.pattern.args[0], CtorArg::Binding(_)));
    let ZfnBody::Expr(Expr::Qualified { path, args, .. }) = &cons_arm.rhs else {
        panic!("Cons arm's RHS should be a qualified expr");
    };
    assert_eq!(id(&path.segments[1]), "Cons");
    assert_eq!(args.len(), 4);
    let Expr::Apply { path: ih_path, args: ih_args, .. } = &args[3] else {
        panic!("the last RHS arg should be the Apply call surface");
    };
    assert_eq!(id(&ih_path.segments[0]), "Concat");
    assert_eq!(id(&ih_path.segments[1]), "Apply");
    assert_eq!(ih_args.len(), 2);
    assert_eq!(expr_ident_str(&ih_args[0]), "Tail");
    assert_eq!(expr_ident_str(&ih_args[1]), "L2");
}

#[test]
fn zfn_concatcongr_parses() {
    let Node::Zfn(def) = one_node(ZFN_CONCATCONGR) else {
        panic!("not a zfn");
    };
    assert_eq!(id(&def.name), "ConcatCongr");
    assert_eq!(id(&def.decl), "EqConcat");
    assert_eq!(def.restated_telescope.bounds.len(), 6);
    match &def.restated_telescope.bounds[5].rhs {
        BoundRhs::EqSugar(lhs, rhs) => {
            assert_eq!(expr_ident_str(lhs), "L1");
            assert_eq!(expr_ident_str(rhs), "L2");
        }
        other => panic!("H_Eq's bound should be EqSugar, got {other:?}"),
    }
    let ZfnBody::Tactic(t) = &def.body else {
        panic!("ConcatCongr's body should be the congr tactic");
    };
    assert_eq!(expr_ident_str(&t.hyp), "H_Eq");
    assert_eq!(expr_ident_str(&t.lhs), "L1");
    assert_eq!(expr_ident_str(&t.rhs), "L2");
    assert_eq!(id(&t.binder), "Z");
    assert!(matches!(t.body, Expr::Apply { .. }));
    assert!(t.ret.is_none());
}

// ── theorem / proof ──

#[test]
fn theorem_parses() {
    let Node::Theorem(def) = one_node(THEOREM_CONCATNIL) else {
        panic!("not a theorem");
    };
    assert_eq!(id(&def.name), "ConcatNil");
    assert_eq!(def.telescope.bounds.len(), 3);
    match &def.statement {
        Codomain::EqSugar(lhs, rhs) => {
            assert!(matches!(lhs, Expr::Apply { .. })); // Concat::Apply<..>
            assert_eq!(expr_ident_str(rhs), "L");
        }
        other => panic!("the statement should be EqSugar, got {other:?}"),
    }
}

#[test]
fn proof_bodies_parse() {
    let Node::Proof(witness) = one_node(PROOF_WITNESS) else {
        panic!("not a proof");
    };
    assert_eq!(id(&witness.target), "ConcatNil");
    assert!(matches!(witness.body, crate::syntax::proof::ProofBody::Witness(_)));

    let Node::Proof(appeal) = one_node(PROOF_APPEAL) else {
        panic!("not a proof");
    };
    assert!(matches!(appeal.body, crate::syntax::proof::ProofBody::Appeal(_)));

    let Node::Proof(induction) = one_node(PROOF_INDUCTION) else {
        panic!("not a proof");
    };
    match &induction.body {
        crate::syntax::proof::ProofBody::Induction(m) => {
            assert_eq!(id(&m.scrutinee), "L");
            assert_eq!(m.arms.len(), 2);
        }
        other => panic!("expected an induction body, got {other:?}"),
    }
}

// ── a full block: all six kinds at once ──

#[test]
fn all_six_kinds_in_one_block() {
    let src = format!(
        "{ZENUM_LIST} {ZSTRUCT_SCHEMA} {DECL_ZFN_LISTBINOP} {ZFN_CONCAT} {THEOREM_CONCATNIL} {PROOF_WITNESS}"
    );
    let block = parse_ok(&src);
    assert_eq!(block.nodes.len(), 6);
    let kinds: Vec<&str> = block.nodes.iter().map(|n| n.kind()).collect();
    assert_eq!(kinds, ["zenum", "zstruct", "decl zfn", "zfn", "theorem", "proof"]);
}

// ── T3: the plain user-trait telescope bound (the zstruct coords) ──

#[test]
fn plain_trait_bound_parses_in_the_telescope() {
    let src = r#"
zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L0> {
    const K: Self::V;
}"#;
    let Node::Zstruct(def) = one_node(src) else {
        panic!("not a zstruct");
    };
    assert_eq!(def.telescope.bounds.len(), 2);
    match &def.telescope.bounds[0].rhs {
        BoundRhs::Trait(tb) => {
            assert_eq!(tb.traits.len(), 1);
            assert_eq!(id(&tb.traits[0]), "Entity");
            assert!(tb.possibly_unsized);
        }
        other => panic!("E's bound should be a plain trait bound, got {other:?}"),
    }
    match &def.telescope.bounds[1].rhs {
        BoundRhs::Trait(tb) => {
            assert_eq!(id(&tb.traits[0]), "Sense");
            assert!(!tb.possibly_unsized);
        }
        other => panic!("V's bound should be a plain trait bound, got {other:?}"),
    }
    // with args, positional: `C: Container<V>`
    let src = "zstruct Rec<C: Container<V>>: Type<L0> {}";
    let Node::Zstruct(def) = one_node(src) else {
        panic!("not a zstruct");
    };
    match &def.telescope.bounds[0].rhs {
        BoundRhs::Trait(tb) => {
            assert_eq!(tb.args.len(), 1);
            assert!(matches!(&tb.args[0], AsArg::Expr(e) if id_match(e, "V")));
        }
        other => panic!("C's bound should be a plain trait bound, got {other:?}"),
    }
}

// ── T3: the zstruct emission (the pipeline, rustc-free) ──

/// The Schema surface — the corpus's `dtt!` block (see
/// `crates/dtt-corpus/src/lib.rs`); the golden structural test walks this
/// emission against `tmp/probe-10/pos.rs`.
const SCHEMA_SURFACE: &str = r#"
zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L0> {
    type Container: Container<V>;
    type Generator: Generator<E, V, Self::Container>;
    const GENERATOR: Self::Generator;
    fn describe() -> String;
    type MethodAsGAT<X: XTrait>: RetType<Self::V>;
}"#;

fn expand_str(src: &str) -> String {
    crate::expand(TokenStream::from_str(src).unwrap()).to_string()
}

#[test]
fn zstruct_emits_the_probe10_module_tree() {
    let out = expand_str(SCHEMA_SURFACE);
    assert!(!out.contains("compile_error"), "got: {out}");
    for expected in [
        "pub mod Schema",
        "mod sealed",
        "pub mod formation",
        "pub trait AsTrait",
        "pub struct AsType",
        "pub mod intro",
        "pub trait Interface",
        "pub struct Data",
        "pub mod elim",
        "pub trait TypeFamily",
        // the p10 pieces:
        "TypeCheck < AsType < Self :: E , Self :: V >>",
        "InferType for Data < I >",
        "AsType < < I as Interface > :: E , < I as Interface > :: V >",
        "< I as Interface > :: GENERATOR",
        "MethodAsGAT < X : crate :: XTrait > = < I as Interface > :: MethodAsGAT < X >",
    ] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }
}

#[test]
fn qsized_is_dropped_everywhere() {
    // p10 law 14: the surface `?Sized` is legal but never emitted.
    let out = expand_str(SCHEMA_SURFACE);
    assert!(!out.contains("? Sized"), "got: {out}");
    assert!(!out.contains("Sized"), "`?Sized` leaked into: {out}");
}

#[test]
fn gat_bound_bare_self_is_rejected() {
    // p10 law 7: GAT bounds must be ATB mentions — bare `Self` detonates
    // E0277 twice in the validated probe; analysis rejects it with the law.
    let out = expand_str(
        "zstruct S: Type<L0> { type M<X: XTrait>: RetType<Self>; }",
    );
    assert!(out.contains("compile_error"), "got: {out}");
    assert!(
        out.contains("GAT bounds must be ATB mentions"),
        "got: {out}"
    );
}

#[test]
fn cross_domain_and_eq_sugar_telescope_bounds_are_rejected() {
    let out = expand_str("zstruct S<L: List::AsTrait>: Type<L0> {}");
    assert!(out.contains("cross-domain telescope bounds"), "got: {out}");

    let out = expand_str("zstruct S<H: A = B>: Type<L0> {}");
    assert!(out.contains("Eq-sugar telescope bounds"), "got: {out}");
}

#[test]
fn prop_tier_and_bad_level_params_are_rejected() {
    let out = expand_str("zstruct S: Type<LProp> {}");
    assert!(out.contains("Prop-tier zstructs are a later slice"), "got: {out}");

    // a level parameter must name a `Universe` coordinate
    let out = expand_str("zstruct S<E: Entity>: Type<W> {}");
    assert!(out.contains("must be a `Universe` coordinate"), "got: {out}");
}

#[test]
fn fixed_name_clashes_are_rejected() {
    let out = expand_str("zstruct S: Type<L0> { type formation: Entity; }");
    assert!(out.contains("fixed name"), "got: {out}");
    let out = expand_str("zstruct S<D: Entity>: Type<L0> {}");
    assert!(out.contains("fixed name"), "got: {out}");
}

#[test]
fn the_plan_decides_the_site_spellings() {
    let ts = TokenStream::from_str(SCHEMA_SURFACE).unwrap();
    let mut cursor = crate::parse::Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let Node::Zstruct(def) = &block.nodes[0] else { panic!() };
    let plan = crate::analyze::telescope::plan_zstruct(def).unwrap();

    // coords: E, V — the AsType params and the leading ATBs.
    assert_eq!(plan.coords.len(), 2);
    assert_eq!(plan.coords[0].name.to_string(), "E");
    // the coord's two bound spellings: param (plain) vs ATB (Self-mention
    // only where a coordinate appears — `Entity` has no args, so both
    // spell `crate::Entity`).
    let render = |b: &crate::plan::zstruct::SiteBound| {
        crate::emit::shared::site_bound(b).to_string()
    };
    assert_eq!(render(&plan.coords[0].param_bound), "crate :: Entity");
    assert_eq!(render(&plan.coords[0].atb_bound), "crate :: Entity");

    // the members: Container, Generator, GENERATOR, describe, MethodAsGAT.
    assert_eq!(plan.members.len(), 5);

    // the mod-root aliases: minted UNIFORMLY from the coords' own idents —
    // `E<D>` and `V<D>`, the same rule as the member aliases (the
    // 2026-10-26 author ruling; the golden test pins the probe-10:676
    // substitution).
    assert_eq!(plan.coords[0].alias.to_string(), "E");
    assert_eq!(plan.coords[1].alias.to_string(), "V");

    // the level: constant L0, spelled `dtt::L0` at all three sites.
    for site in [&plan.level.as_type, &plan.level.data_univ, &plan.level.elim_inu] {
        assert_eq!(
            crate::emit::shared::site_expr(site).to_string(),
            "dtt :: L0"
        );
    }
}

// ── T4: the zenum emission (the pipeline, rustc-free) ──

const ZENUM_LIST_SURFACE: &str = r#"
zenum List<U: Universe, T: Type<U>>: Type<U> {
    Nil<U, T>,
    Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
}"#;

const ZENUM_NAT_SURFACE: &str = r#"
zenum Nat: Type<L1> {
    Zero,
    Succ<N: Nat::AsTrait>,
}"#;

#[test]
fn zenum_list_emits_the_probe7_module_tree() {
    let out = expand_str(ZENUM_LIST_SURFACE);
    assert!(!out.contains("compile_error"), "got: {out}");
    for expected in [
        "pub mod List",
        "mod sealed",
        "pub trait Gate : super :: sealed :: Seal",
        "pub trait AsTrait : Gate + TypeCheck < AsType < Self :: U , Self :: T > >",
        "pub struct AsType < U : Univ , T : Type < U > >",
        // the promotion blanket assumes the judgement its supertrait requires:
        "impl < I : intro :: Intro > AsTrait for I",
        "where I : dtt :: TypeCheck < AsType < < I as intro :: Intro > :: U , < I as intro :: Intro > :: T > >",
        // [T4 E0210 finding] per-ctor InferType implants stand in for the
        // orphan-blocked domain blanket:
        "impl < U : Univ , T : Type < U > > dtt :: InferType for Nil < U , T >",
        // the elim/conv machinery:
        "pub trait TypeFamily < P : super :: AsTrait > : dtt :: TypeFamily < InU = < P as super :: AsTrait > :: U >",
        "type Type : Type < Self :: OutU > ;",
        "pub trait TypeMotive < U : Univ , T : Type < U > >",
        "IH_Tail : TypeFamily < Tail >",
        "pub struct TypeInd < M , P >",
        // the double projection (p13 fix 1) + the recursion clause:
        "< < M as TypeMotive < U , T > > :: Cons < Head , Tail , TypeInd < M , Tail > > as TypeFamily < super :: Cons < U , T , Head , Tail > >> :: Type",
        "where TypeInd < M , Tail > : TypeFamily < Tail >",
    ] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }
}

#[test]
fn zenum_nat_emits_the_probe7_module_tree() {
    let out = expand_str(ZENUM_NAT_SURFACE);
    assert!(!out.contains("compile_error"), "got: {out}");
    for expected in [
        "pub mod Nat",
        "impl dtt :: Type < dtt :: L1 > for AsType { }",
        "pub trait AsTrait : Gate + TypeCheck < AsType >",
        "where I : dtt :: TypeCheck < AsType >",
        // the per-ctor InferType implants (the golden's shape):
        "impl dtt :: InferType for Zero",
        "impl < N : crate :: Nat :: AsTrait > dtt :: InferType for Succ < N >",
        // the telescope-less motive: no trait params, the bounded Ind
        // (p13:585's spelling):
        "pub trait TypeMotive {",
        "pub struct TypeInd < M : TypeMotive , P : super :: AsTrait >",
        "< < M as TypeMotive > :: Succ < N , TypeInd < M , N > > as TypeFamily < super :: Succ < N > >> :: Type",
        "where TypeInd < M , N > : TypeFamily < N >",
    ] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }
}

#[test]
fn zenum_policy_is_per_ctor_post_split() {
    // [T4 rustc finding — E0210] the p06 domain blanket is orphan-blocked
    // in the user crate (a foreign trait over a generic Self); every
    // user-crate zenum plans the p07 Nat fallback. The golden's blanket
    // spelling is pinned by `emit::zenum::domain_blanket` (dead until the
    // driver era) and by the golden test's substitution.
    let ts = TokenStream::from_str(ZENUM_LIST_SURFACE).unwrap();
    let mut cursor = crate::parse::Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let Node::Zenum(def) = &block.nodes[0] else { panic!() };
    let plan = crate::analyze::zenum::plan_zenum(def).unwrap();
    assert!(matches!(
        plan.infer_type,
        crate::plan::zenum::InferTypePolicy::PerCtor
    ));
    let out = expand_str(ZENUM_LIST_SURFACE);
    assert!(
        !out.contains("impl<L: AsTrait>"),
        "the orphan-blocked blanket leaked into: {out}"
    );
    assert!(!out.contains("BLANKET_PARAM"), "got: {out}");
}

#[test]
fn zenum_law5_guard_dormant_two_zenum_block_plans_clean() {
    // law 5's block-level guard: at most one domain-wide InferType blanket.
    // Post-split no plan is DomainBlanket (the E0210 finding) so the guard
    // is dormant — pinned here by exercising the pass on the corpus's own
    // block (one coordinated + one telescope-less zenum: legal, both
    // per-ctor policies, zero flags).
    let src = format!("{ZENUM_LIST_SURFACE} {ZENUM_NAT_SURFACE}");
    let ts = TokenStream::from_str(&src).unwrap();
    let mut cursor = crate::parse::Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let plans = crate::analyze::plan_block(&block);
    assert_eq!(plans.len(), 2);
    assert!(plans.iter().all(|p| p.is_ok()), "the corpus block is legal");
}

#[test]
fn zenum_rejections() {
    // the Prop tier is the kernel's Eq story:
    let out = expand_str("zenum E<U: Universe, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>: Type<LProp> { R<U, T, X> }");
    assert!(out.contains("Prop-tier zenums"), "got: {out}");
    // ctor targets (the Eq::Refl UIP form) are the Prop tier's:
    let out = expand_str(
        "zenum E2<U: Universe, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>: Type<L0> { R<U, T, X>: E2::AsTrait<U, T, X, X> }",
    );
    assert!(out.contains("ctor targets"), "got: {out}");
    // a telescope membership bound is not a zenum coordinate:
    let out = expand_str("zenum T<Q: List::AsTrait>: Type<L0> { A<Q> }");
    assert!(out.contains("not supported in a zenum telescope"), "got: {out}");
    // ctors re-instantiate the coordinates in order:
    let out = expand_str("zenum F<U: Universe, T: Type<U>>: Type<U> { A<T, U> }");
    assert!(out.contains("in order"), "got: {out}");
    let out = expand_str("zenum F<U: Universe, T: Type<U>>: Type<U> { A<U> }");
    assert!(out.contains("must re-instantiate all of them"), "got: {out}");
    // fixed names are rejected:
    let out = expand_str("zenum F: Type<L0> { formation }");
    assert!(out.contains("fixed name"), "got: {out}");
    // a level parameter must be a Universe coordinate:
    let out = expand_str("zenum F: Type<W> { Zero }");
    assert!(out.contains("not a coordinate"), "got: {out}");
    let out = expand_str("zenum F<T: Type<L0>>: Type<T> { A<T> }");
    assert!(out.contains("must be a `Universe` coordinate"), "got: {out}");
}

// ── diagnostics: malformed input ──

#[test]
fn malformed_bound_errors_with_offending_span() {
    let src = "zenum E<T: >: Type<L1> { Zero }";
    let err = parse_err(src);
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedBound)
    ));
    // The error carries the span of the offending token — the `>` right
    // after `T:` (token index 5). `Span` has no `PartialEq`; compare Debug
    // renderings (under the fallback tokeniser all spans render equal; the
    // doctests exercise the real span through rustc).
    let ts = TokenStream::from_str(src).unwrap();
    let offending = ts.into_iter().nth(5).expect("token index 5 exists");
    assert_eq!(format!("{:?}", err.span), format!("{:?}", offending.span()));
}

#[test]
fn malformed_eq_sugar_bound_missing_equals_errors() {
    // `T: Weird` is now a LEGAL bound (the plain user-trait form, T3's
    // zstruct telescope); the malformed Eq-sugar case is a qualified expr
    // with no `= expr` tail.
    let err = parse_err("zenum E<T: Foo::Bar>: Type<L1> {}");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedBound)
    ));
}

#[test]
fn unknown_node_kind_errors() {
    let err = parse_err("blah E {}");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedNode)
    ));
    assert!(err.message().contains("node kind"));
}

#[test]
fn malformed_congr_errors() {
    let err = parse_err("zfn F: EqPi<H: A = A> { Eq::congr!(H: A = A) }");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedPunct { ch: ',' })
    ));
}

// ── the not-yet-emitted expansion (internal pipeline, rustc-free) ──

#[test]
fn each_not_yet_kind_expands_to_not_yet_emitted() {
    // T3: the zstruct emits; T4: the zenum emits; T5: the decl zfn emits;
    // T6: the zfn emits (the match lowering); the remaining two kinds
    // still report themselves. T7: the theorem's statement DESUGARS
    // first (analyze/statement.rs) — so the fixture must be well-formed
    // (a scoped, desugarable statement) to reach the not-yet report.
    let cases = [
        ("theorem", "theorem T<X: Type<L0>>: X = X;"),
        ("proof", "proof T { Eq::Refl<A> }"),
    ];
    for (kind, src) in cases {
        let expanded = crate::expand(TokenStream::from_str(src).unwrap());
        let msg = format!("not yet emitted: {kind}");
        let expected = quote::quote! { compile_error!(#msg); };
        assert_eq!(expanded.to_string(), expected.to_string(), "kind: {kind}");
    }
}

#[test]
fn parse_error_expands_to_spanned_compile_error() {
    let expanded = crate::expand(TokenStream::from_str("zenum E<T: >: Type<L1> { Zero }").unwrap());
    let s = expanded.to_string();
    assert!(s.contains("compile_error"), "got: {s}");
    assert!(s.contains("parse error"), "got: {s}");
    assert!(s.contains("expected a bound"), "got: {s}");
}

// ── the ABI: convention constants (grep-verified against the probes) ──

#[test]
fn convention_constants_are_the_abi() {
    assert_eq!(modules::FORMATION, "formation"); // p16 List::formation
    assert_eq!(modules::INTRO, "intro"); // p16 List::intro
    assert_eq!(modules::ELIM, "elim"); // p16 List::elim
    assert_eq!(modules::CONV, "conv"); // p15 ListBinOp::conv

    assert_eq!(traits::GATE, "Gate"); // p16
    assert_eq!(traits::AS_TRAIT, "AsTrait"); // p16
    assert_eq!(traits::AS_TYPE, "AsType"); // p16
    assert_eq!(traits::AS_PROP, "AsProp"); // p16 Eq::formation::AsProp
    assert_eq!(traits::DOMAIN, "Domain"); // p16 ListBinOp::formation::Domain
    assert_eq!(traits::INTERFACE, "Interface"); // p16
    assert_eq!(traits::LAMBDA, "Lambda"); // p16
    assert_eq!(traits::COMPUTE, "Compute"); // p16
    assert_eq!(traits::TYPE_MOTIVE, "TypeMotive"); // p16
    assert_eq!(traits::PROP_MOTIVE, "PropMotive"); // p15
    assert_eq!(traits::TYPE_FAMILY, "TypeFamily"); // p16
    assert_eq!(traits::PROP_FAMILY, "PropFamily"); // p16 Eq::elim
    assert_eq!(traits::TYPE_MOTIVE_DOMAIN, "TypeMotiveDomain"); // p16
    assert_eq!(traits::INTRO, "Intro"); // p07 List::intro::Intro
    assert_eq!(traits::IND, "Ind"); // p07 congr::Ind

    assert_eq!(members::SEALED, "sealed"); // p16 `mod List::sealed`
    assert_eq!(members::SEAL, "Seal"); // p16 `trait Seal`

    assert_eq!(minted::M, "M"); // p16 Concat::M
    assert_eq!(minted::INPUT_REC, "InputRec"); // p16 Concat::InputRec
    assert_eq!(minted::ARM, "Arm__"); // p16 Concat::Arm__Nil/__Cons
    assert_eq!(minted::CAP_MOTIVE, "CapMotive"); // p16 Concat::CapMotive
    assert_eq!(minted::CAPTURE, "Capture"); // p16 Concat::Capture
    assert_eq!(minted::FN, "Fn"); // p16 Concat::Fn
    assert_eq!(minted::APPLY, "Apply"); // p16 Concat::Apply
    assert_eq!(minted::IN_U, "InU"); // p16 ListBinOp::formation::InU

    // the Eq domain + the desugar's kernel mention (grep-verified against
    // crates/dtt/src/eq.rs and dtt: univ/algebra.rs):
    assert_eq!(crate::convention::eq::U, "U"); // eq.rs:17
    assert_eq!(crate::convention::eq::T, "T"); // eq.rs:18
    assert_eq!(crate::convention::eq::X, "X"); // eq.rs:19
    assert_eq!(crate::convention::eq::Y, "Y"); // eq.rs:20
    assert_eq!(crate::convention::eq::REFL, "Refl"); // eq.rs:45
    assert_eq!(crate::convention::kernel::OF_TERM, "OfTerm"); // algebra.rs:44

    // the congr delegation regime (tmp/probe-06/pos-fixed.rs — FINDINGS §3):
    assert_eq!(traits::CTRAIT, "CTrait"); // pos-fixed.rs:244
    assert_eq!(traits::AUX_C, "AuxC"); // pos-fixed.rs:272
    assert_eq!(members::AUX_SEAL_MOD, "aux_seal"); // pos-fixed.rs:269
    assert_eq!(members::AUX_SEAL, "AuxSeal"); // pos-fixed.rs:270
}

#[test]
fn convention_arm_builder_mints_the_fixed_rule() {
    let arm = minted::arm("Nil", proc_macro2::Span::call_site());
    assert_eq!(arm.to_string(), "Arm__Nil");
    let arm = minted::arm("Cons", proc_macro2::Span::call_site());
    assert_eq!(arm.to_string(), "Arm__Cons");
}

// ── span plumbing sanity ──

#[test]
fn every_node_carries_a_span() {
    let block = parse_ok(ZENUM_LIST);
    let _ = block.nodes[0].span(); // does not panic; carried end-to-end
    let _ = block.span;
    // Path spans are plumbed too.
    let Node::Zenum(def) = &block.nodes[0] else { panic!() };
    match &def.ctors[1].args[3] {
        CtorArg::Binding(b) => {
            let _ = b.span;
            if let BoundRhs::AsTrait(r) = &b.rhs {
                let _: Path = Path {
                    segments: vec![],
                    span: r.span,
                };
            }
        }
        _ => unreachable!(),
    }
}

// helper for `matches!(expr_ref, Expr(e) if id_match(e, ".."))` guards
fn id_match(expr: &Expr, s: &str) -> bool {
    matches!(expr, Expr::Ident(i) if i.to_string() == s)
}

// ══════════════════════════════════════════════════════════════════════════
// T5 — the decl zfn emission + the level-fold unit matrix (rustc-free)
// ══════════════════════════════════════════════════════════════════════════

/// The ListBinOp surface — the corpus's decl zfn use case (see
/// `crates/dtt-corpus/src/lib.rs`'s T5 block; the golden structural test
/// walks this emission against `tmp/probe-16/pos.rs`'s ListBinOp).
const DECL_ZFN_LISTBINOP_SURFACE: &str = r#"
    decl zfn ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    >: List::AsTrait<U = U, T = T>;"#;

#[test]
fn decl_zfn_listbinop_emits_the_probe16_module_tree() {
    let out = expand_str(DECL_ZFN_LISTBINOP_SURFACE);
    assert!(!out.contains("compile_error"), "got: {out}");
    for expected in [
        "pub mod ListBinOp",
        "mod sealed",
        // the root: the phantom key (open), the decl family, the witnessed
        // domain (+ Sized — law 19, MANDATORY):
        "pub trait TypeMotive",
        "pub trait TypeFamily < U : Univ , T : Type < U > , Input : formation :: Domain < U , T > > {",
        "pub trait TypeMotiveDomain < U : Univ , T : Type < U > , M : TypeMotive > : formation :: Domain < U , T > + Sized",
        "type TypeInd : TypeFamily < U , T , Self >",
        // formation: the record, the RAW fold alias, the type former, the
        // gate, AsTrait with the Compute GAT:
        "pub trait Domain < U : Univ , T : Type < U > > {",
        "pub type InU < U : Univ , T : Type < U > > = dtt :: Max < U , dtt :: OfType < crate :: List :: AsType < U , T > > >",
        "pub struct AsType < U : Univ , T : Type < U > >",
        "type Univ = InU < U , T >",
        "impl < U : Univ , T : Type < U > > Type < InU < U , T > > for AsType < U , T >",
        "pub trait AsTrait : Gate + TypeCheck < AsType < Self :: U , Self :: T > >",
        "type M : super :: TypeMotive",
        "type Compute < Input : super :: TypeMotiveDomain < Self :: U , Self :: T , Self :: M > > : crate :: List :: AsTrait < U = Self :: U , T = Self :: T >",
        // intro: the Interface, the closed Lambda, the two blankets —
        // ZERO where-clauses on either:
        "pub trait Interface",
        "pub struct Lambda < I : Interface >",
        "impl < I : Interface > InferType for Lambda < I > {",
        "impl < I : Interface > super :: formation :: AsTrait for Lambda < I > {",
        "type Univ = super :: formation :: InU < < I as Interface > :: U , < I as Interface > :: T >",
        "type Compute < Input : super :: TypeMotiveDomain < Self :: U , Self :: T , Self :: M > > = < I as Interface > :: Compute < Input >",
        // β:
        "pub type Apply < F , Input > = < F as AsTrait > :: Compute < Input >",
    ] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }
}

#[test]
fn decl_zfn_listbinop_fold_is_raw_with_zero_bounds_and_zero_lsucc() {
    // THE grep assertion (the spec's acceptance): no `LSucc` bound appears
    // anywhere in the emitted ListBinOp tokens — the coord fold has no
    // Succ node, so the p14 cap bound is DEAD.
    let out = expand_str(DECL_ZFN_LISTBINOP_SURFACE);
    assert!(!out.contains("LSucc"), "an LSucc bound leaked into: {out}");
    assert!(!out.contains("Succ"), "a Succ node leaked into: {out}");
    assert!(!out.contains("where"), "a where-clause leaked into: {out}");

    // the plan: the fold is the RAW alias (never normalized), the ledger
    // empty.
    let ts = TokenStream::from_str(DECL_ZFN_LISTBINOP_SURFACE).unwrap();
    let mut cursor = crate::parse::Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let Node::DeclZfn(def) = &block.nodes[0] else { panic!("not a decl zfn") };
    let plan = crate::analyze::telescope::plan_decl_zfn(def).unwrap();
    assert_eq!(
        plan.fold.tree.key(),
        "Max<U, dtt::OfType<crate::List::AsType<U, T>>>",
        "the fold must be the RAW InU alias body"
    );
    assert!(plan.fold.bounds.is_empty(), "the ListBinOp ledger must be empty");
}

#[test]
fn decl_zfn_eq_sugar_codomain_desugars_and_defers() {
    // the Eq sugar DESUGARS at analysis — `A = B` ↝ `dtt::Eq::AsTrait<X
    // = A, Y = B>` (the kernel's Eq domain, the value coords spelled from
    // the sides) — and the Prop-tier Pi (the impredicative Forall) is
    // refused with the desugared spelling in the error (T7/T9's slice).
    let out = expand_str("decl zfn F<U: Universe>: Concat::Apply<U, U> = U;");
    assert!(out.contains("compile_error"), "got: {out}");
    assert!(
        out.contains("desugars to `dtt::Eq::AsTrait<X = Concat::Apply<U, U>, Y = U>`"),
        "got: {out}"
    );
}

#[test]
fn decl_zfn_telescope_rejections() {
    // hypothesis bounds (the Eq sugar) are the Prop tier's term args:
    let out = expand_str("decl zfn F<U: Universe, H: A = B>: List::AsTrait<U = U>;");
    assert!(out.contains("hypothesis telescope bounds"), "got: {out}");
    // user-trait bounds are the zstruct telescope's coordinate form:
    let out = expand_str("decl zfn F<E: Entity>: List::AsTrait;");
    assert!(out.contains("user-trait bounds"), "got: {out}");
    // `Self::` mentions are the subscription's form (T6):
    let out = expand_str("decl zfn F<U: Universe>: List::AsTrait<U = U, T = Self::T>;");
    assert!(out.contains("`Self::` mentions are the subscription's form"), "got: {out}");
    // fixed names of the Pi's module tree are rejected (M, Input minted):
    let out = expand_str("decl zfn F<M: Universe>: List::AsTrait;");
    assert!(out.contains("fixed name"), "got: {out}");
    let out = expand_str("decl zfn F<Input: Universe>: List::AsTrait;");
    assert!(out.contains("fixed name"), "got: {out}");
    // duplicate telescope names:
    let out = expand_str("decl zfn F<U: Universe, U: Universe>: List::AsTrait;");
    assert!(out.contains("duplicate name"), "got: {out}");
    // a `Type<W>`'s W must name a `Universe` coordinate (the coord scheme:
    // W is a level, never a type):
    let out = expand_str("decl zfn F<T: Type<T>, U: Universe>: List::AsTrait<U = U>;");
    assert!(out.contains("must be a `Universe` coordinate"), "got: {out}");
    // law 4: every InU parameter appears in the fold body (E0091) — a type
    // coordinate carried by NO OfType piece:
    let out = expand_str(
        "decl zfn F<U: Universe, T: Type<U>, X: List::AsTrait<U = U, T = T2>>: List::AsTrait<U = U, T = T2>;",
    );
    assert!(out.contains("does not appear in the level fold"), "got: {out}");
    // Prop-tier levels are the kernel's Eq story:
    let out = expand_str("decl zfn F<T: Type<LProp>>: List::AsTrait;");
    assert!(out.contains("Prop-tier levels"), "got: {out}");
}

#[test]
fn decl_zfn_two_level_telescope_carries_the_live_lmax_bound() {
    // the LIVE law-3 machinery: two distinct level parameters in the fold —
    // `Max<U, Max<V, OfType<..>>>` — the obligation rustc cannot discharge
    // at abstract points (`Max<V, ..>: LMax<U>`), so the plan carries the
    // bound and the emitter attaches it as a where-clause on the AsType
    // impls and the Lambda blankets.
    let src = r#"
        decl zfn Two<
            U: Universe,
            V: Universe,
            L1: List::AsTrait<U = V, T = U>,
            L2: List::AsTrait<U = V, T = U>
        >: List::AsTrait<U = V, T = U>;"#;
    let ts = TokenStream::from_str(src).unwrap();
    let mut cursor = crate::parse::Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let Node::DeclZfn(def) = &block.nodes[0] else { panic!("not a decl zfn") };
    let plan = crate::analyze::telescope::plan_decl_zfn(def).unwrap();
    assert_eq!(
        plan.fold.tree.key(),
        "Max<U, Max<V, dtt::OfType<crate::List::AsType<V, U>>>>"
    );
    let bounds: Vec<String> = plan.fold.bounds.iter().map(|r| r.key()).collect();
    assert_eq!(
        bounds,
        ["Max<V, dtt::OfType<crate::List::AsType<V, U>>>: dtt::LMax<U>".to_string()],
        "the live two-level fold carries exactly its LMax bound"
    );
    let out = expand_str(src);
    assert!(out.contains("where"), "the bound must attach as a where-clause: {out}");
    assert!(
        out.contains(": dtt :: LMax < U >"),
        "the LMax bound must be spelled in the where-clause: {out}"
    );
}

// ── the level-fold unit matrix ──

use crate::analyze::level_fold;
use crate::plan::decl_zfn::LevelTree;
use proc_macro2::{Ident as PmIdent, Span as PmSpan};

/// `U` — a level parameter piece.
fn lvl(name: &str) -> LevelTree {
    LevelTree::Param {
        name: PmIdent::new(name, PmSpan::call_site()),
        span: PmSpan::call_site(),
    }
}

/// A kernel level-constant piece (`dtt::Lx`).
fn const_leaf(name: &'static str) -> LevelTree {
    LevelTree::Const {
        name,
        span: PmSpan::call_site(),
    }
}

/// `OfType<D::AsType<args..>>` — the membership parse rule's piece.
fn of_type_piece(segments: &[&str], args: &[&str]) -> LevelTree {
    let span = PmSpan::call_site();
    let inner = crate::plan::zstruct::SiteExpr::Path {
        segments: segments.iter().map(|s| PmIdent::new(s, span)).collect(),
        args: args
            .iter()
            .map(|a| crate::plan::zstruct::SiteExpr::Path {
                segments: vec![PmIdent::new(a, span)],
                args: Vec::new(),
                span,
            })
            .collect(),
        span,
    };
    LevelTree::OfType { inner, span }
}

#[test]
fn level_fold_listbinop_telescope_is_the_raw_inu_alias() {
    // CASE 1 — the ListBinOp telescope (the corpus's surface), through the
    // LIVE parse rules: `U: Univ` → U; `T: Type<U>` → U (the COORD rule —
    // the old bound-binder Succ rule is DEAD); `L1`/`L2`/the codomain →
    // `OfType<List::AsType<U, T>>` (deduped). Expected tree: the RAW
    // `Max<U, OfType<List::AsType<U, T>>>` — the InU alias — ZERO bounds,
    // zero LSucc anywhere.
    let pieces = [
        lvl("U"), // U: Univ
        lvl("U"), // T: Type<U> (the COORD rule)
        of_type_piece(&["crate", "List", "AsType"], &["U", "T"]), // L1
        of_type_piece(&["crate", "List", "AsType"], &["U", "T"]), // L2 (dup)
        of_type_piece(&["crate", "List", "AsType"], &["U", "T"]), // the codomain (dup)
    ];
    let folded = level_fold::fold(pieces.into());
    assert_eq!(
        folded.tree.key(),
        "Max<U, dtt::OfType<crate::List::AsType<U, T>>>"
    );
    assert!(folded.bounds.is_empty(), "the ListBinOp ledger must be empty");
}

#[test]
fn level_fold_p14_mixed_telescope_carries_the_two_bounds() {
    // CASE 2 — the p14 mixed telescope (`Domain2<U: Univ, V: Univ> {
    // T1: Type<U>, T2: Type<V> }`, tmp/probe-14/mixed.rs), under the
    // LEGACY bound-binder rule that minted `Succ<W>` pieces: the fold
    // `Max<Succ<U>, Succ<V>>` — the ledger normalizes ↝ `Succ<Max<U, V>>`
    // (law 8: lsuc distributes) — carries exactly the TWO bounds of the
    // artifact's shape (mixed.rs:73-85): bound 1 `V: LMax<U>` (the Max
    // projection — mind the direction, p14's transposed-spelling
    // falsifier), bound 2 `Max<U, V>: LSucc` (ASSUMED — the abstract
    // projection; discharges at concrete levels, refuses L2-touching ones:
    // the cap relocated onto the Max).
    let pieces = [
        level_fold::legacy_succ(lvl("U")), // T1: Type<U> (the legacy rule)
        level_fold::legacy_succ(lvl("V")), // T2: Type<V>
    ];
    let folded = level_fold::fold(pieces.into());
    // the emitted tree stays RAW (never pre-normalized):
    assert_eq!(folded.tree.key(), "Max<Succ<U>, Succ<V>>");
    // the ledger's normalization (law 8):
    assert_eq!(level_fold::normalize(&folded.tree).key(), "Succ<Max<U, V>>");
    // the two bounds — the exact tmp/probe-14/mixed.rs:75-76 shape:
    let bounds: Vec<String> = folded.bounds.iter().map(|r| r.key()).collect();
    assert_eq!(
        bounds,
        [
            "V: dtt::LMax<U>".to_string(), // mixed.rs:75 `V: MaxFn<U>`
            "Max<U, V>: dtt::LSucc".to_string(), // mixed.rs:76 `Max<U, V>: SuccFn`
        ]
    );
}

#[test]
fn level_fold_type_binder_heavy_telescope_carries_the_succ_bound() {
    // CASE 3 — a `Type<W>`-heavy telescope under the legacy rule — the p12
    // single-collapse shape (`Max<Succ<W>, W, W> ↝ Succ<W>`, FINDINGS
    // §7c): the ledger keeps exactly ONE bound — the `Succ` node's
    // evidence `W: LSucc` (assumed abstract; discharges at concrete
    // levels below the cap). NO Max node survives, so no LMax bound.
    let pieces = [
        level_fold::legacy_succ(lvl("W")), // T1: Type<W> (the legacy rule)
        lvl("W"), // T2: Type<W>
        lvl("W"), // T3: Type<W> (dup)
    ];
    let folded = level_fold::fold(pieces.into());
    assert_eq!(folded.tree.key(), "Max<Succ<W>, W>");
    assert_eq!(level_fold::normalize(&folded.tree).key(), "Succ<W>");
    let bounds: Vec<String> = folded.bounds.iter().map(|r| r.key()).collect();
    assert_eq!(bounds, ["W: dtt::LSucc".to_string()]);
}

#[test]
fn level_fold_param_vs_param_telescope_carries_the_lmax_bound() {
    // the param-vs-param atom case: `Max<U, V>` over two distinct level
    // parameters — two abstract atoms never unify, so exactly one bound,
    // `V: LMax<U>` (the reflexive blanket discharges only `U: LMax<U>`).
    let folded = level_fold::fold([lvl("U"), lvl("V")].into());
    assert_eq!(folded.tree.key(), "Max<U, V>");
    let bounds: Vec<String> = folded.bounds.iter().map(|r| r.key()).collect();
    assert_eq!(bounds, ["V: dtt::LMax<U>".to_string()]);
    // idempotence: `Max<U, U>` collapses (a ⊔ a = a), no bound:
    let folded = level_fold::fold([lvl("U"), lvl("U")].into());
    assert_eq!(folded.tree.key(), "U");
    assert!(folded.bounds.is_empty());
    // constants: `Max<L0, L1>` — the concrete rows discharge, no bound:
    let folded = level_fold::fold([const_leaf("L0"), const_leaf("L1")].into());
    assert_eq!(folded.tree.key(), "Max<dtt::L0, dtt::L1>");
    assert!(folded.bounds.is_empty());
}

// ══════════════════════════════════════════════════════════════════════════
// T6 — the zfn emission + the IH-classification matrix (rustc-free)
// ══════════════════════════════════════════════════════════════════════════

/// The Concat surface — the corpus's `dtt!` block's T6 node (see
/// `crates/dtt-corpus/src/lib.rs`); the golden structural test walks this
/// emission against `tmp/probe-16/pos.rs`'s Concat.
const ZFN_CONCAT_SURFACE: &str = r#"
    zfn Concat: ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    > {
        match L1 as List::AsTrait<U = U, T = T> {
            List::Nil<U, T> => L2,
            List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
        }
    }"#;

fn zfn_plan(src: &str) -> crate::plan::zfn::ZfnPlan {
    let ts = TokenStream::from_str(src).unwrap();
    let mut cursor = crate::parse::Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let crate::syntax::Node::Zfn(def) = &block.nodes[0] else {
        panic!("not a zfn node");
    };
    crate::analyze::r#match::plan_zfn(def).expect("the fixture surface analyzes")
}

#[test]
fn zfn_concat_emits_the_probe16_subscription() {
    let out = expand_str(ZFN_CONCAT_SURFACE);
    assert!(!out.contains("compile_error"), "got: {out}");
    for expected in [
        "pub mod Concat",
        // the body-minted motive key:
        "impl ListBinOp :: TypeMotive for M",
        // the record + the Domain impl:
        "pub struct InputRec < L1 , L2 >",
        "ListBinOp :: formation :: Domain < U , T > for InputRec < L1 , L2 >",
        // the arms — the handler struct + the three impls (Nil's full set,
        // the Cons recursion pieces):
        "pub struct Arm__Nil < U , T , L2 >",
        "dtt :: TypeFamily for Arm__Nil < U , T , L2 >",
        "List :: elim :: TypeFamily < List :: Nil < U , T > > for Arm__Nil < U , T , L2 >",
        "ListBinOp :: TypeFamily < U , T , InputRec < List :: Nil < U , T > , L2 > > for Arm__Nil < U , T , L2 >",
        "type Out = L2 ;",
        "pub struct Arm__Cons < U , T , L2 , Head , Tail >",
        "List :: elim :: TypeFamily < List :: Cons < U , T , Head , Tail > > for Arm__Cons < U , T , L2 , Head , Tail >",
        // the recursive arm's Out — the double projection (the IH fiber):
        "< < InputRec < Tail , L2 > as ListBinOp :: TypeMotiveDomain < U , T , M > > :: TypeInd as ListBinOp :: TypeFamily < U , T , InputRec < Tail , L2 > > > :: Out",
        // the ctor-keyed TMD impls (the motive GAT mirror):
        "ListBinOp :: TypeMotiveDomain < U , T , M > for InputRec < List :: Nil < U , T > , L2 >",
        "ListBinOp :: TypeMotiveDomain < U , T , M > for InputRec < List :: Cons < U , T , Head , Tail > , L2 >",
        "type TypeInd = Arm__Cons < U , T , L2 , Head , Tail >",
        // the exhaustiveness witness — the scrutinee motive with the IH
        // GAT param (law 5):
        "pub struct Capture < U , T , L2 >",
        "pub struct CapMotive < C >",
        "List :: elim :: TypeMotive < U , T > for CapMotive < Capture < U , T , L2 > >",
        "IH_Tail : List :: elim :: TypeFamily < Tail >",
        // the subscription — the double-projection Compute, the aliases:
        "ListBinOp :: Interface for Body < U , T >",
        "type Compute < Input : ListBinOp :: TypeMotiveDomain < U , T , M > > = < < Input as ListBinOp :: TypeMotiveDomain < U , T , M > > :: TypeInd as ListBinOp :: TypeFamily < U , T , Input > > :: Out",
        "pub type Fn < U , T > = ListBinOp :: Lambda < Body < U , T > >",
        "pub type Apply < U , T , L1 , L2 > = < Fn < U , T > as ListBinOp :: AsTrait > :: Compute < InputRec < L1 , L2 > >",
    ] {
        assert!(out.contains(expected), "missing `{expected}` in:\n{out}");
    }
}

#[test]
fn zfn_concat_pins_the_recursion_clause_and_the_cascade_bound() {
    // THE where-clause pins (the golden walker skips where-clauses — these
    // two strings are asserted against probe-16's Concat verbatim, the way
    // T4 pinned the zenum routing clauses): the RECURSION CLAUSE on the
    // Cons arm's decl-family impl and the p16 CASCADE BOUND on its TMD
    // impl — one clause, TWO occurrences.
    let out = expand_str(ZFN_CONCAT_SURFACE);
    let clause = "InputRec < Tail , L2 > : ListBinOp :: TypeMotiveDomain < U , T , M >";
    let count = out.matches(clause).count();
    assert_eq!(
        count, 2,
        "the absorber must be assumed at exactly the family impl + the TMD impl (found {count}) in:\n{out}"
    );
    assert_eq!(out.matches("where").count(), 2, "exactly the two clauses: {out}");
    // the direct-form call: no other bounds anywhere.
    assert!(!out.contains("LSucc"), "got: {out}");
}

#[test]
fn zfn_direct_form_call_classification() {
    // Concat's own call — `Concat::Apply<Tail, L2>` — is DIRECT-FORM (the
    // record args are exactly a binding + a capture): one clause, keyed by
    // the per-binding absorber shape; the motive's IH GAT param mirrors it.
    let plan = zfn_plan(ZFN_CONCAT_SURFACE);
    assert_eq!(plan.arms.len(), 2);
    let nil = &plan.arms[0];
    assert!(nil.clauses.is_empty(), "the Nil arm has no recursive calls");
    let cons = &plan.arms[1];
    assert_eq!(cons.clauses.len(), 1);
    assert_eq!(cons.clauses[0].key, "Tail, L2");
    // the recursive binding mints the IH GAT param; the TypeCheck one does
    // not:
    let tail = cons.bindings.iter().find(|b| b.name.to_string() == "Tail").unwrap();
    let head = cons.bindings.iter().find(|b| b.name.to_string() == "Head").unwrap();
    assert!(tail.recursive);
    assert!(!head.recursive);
    // the RHS's single Ih node is the direct-form call.
    fn count_ih(r: &crate::plan::zfn::ZfnRhs) -> usize {
        match r {
            crate::plan::zfn::ZfnRhs::Path { args, .. } => args.iter().map(count_ih).sum(),
            crate::plan::zfn::ZfnRhs::Ih(ih) => {
                1 + ih.args.iter().map(count_ih).sum::<usize>()
            }
        }
    }
    fn direct_forms(r: &crate::plan::zfn::ZfnRhs, out: &mut Vec<bool>) {
        match r {
            crate::plan::zfn::ZfnRhs::Path { args, .. } => args.iter().for_each(|a| direct_forms(a, out)),
            crate::plan::zfn::ZfnRhs::Ih(ih) => {
                out.push(ih.direct_form);
                ih.args.iter().for_each(|a| direct_forms(a, out));
            }
        }
    }
    assert_eq!(count_ih(&cons.rhs), 1);
    let mut forms = Vec::new();
    direct_forms(&cons.rhs, &mut forms);
    assert_eq!(forms, vec![true], "Concat's call is direct-form");
}

#[test]
fn zfn_modified_args_call_mints_the_per_call_site_clause() {
    // A MODIFIED-ARGS call — any synthesized record arg (here `L2`'s slot
    // is a ctor app) — mints its own clause keyed by the call's ACTUAL
    // coordinates, in ADDITION to (or instead of) the per-binding shape;
    // the fiber still lowers to the double projection over them.
    let src = r#"
        zfn Snoc: ListBinOp<
            U: Universe, T: Type<U>,
            L1: List::AsTrait<U = U, T = T>,
            L2: List::AsTrait<U = U, T = T>
        > {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => L2,
                List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                    List::Cons<U, T, Head, Snoc::Apply<Tail, List::Cons<U, T, Head, List::Nil<U, T>>>>,
            }
        }"#;
    let plan = zfn_plan(src);
    let cons = &plan.arms[1];
    // two calls' worth of clauses: the direct-form one (Tail, L2 → wait —
    // no direct call here) — the ONE call is modified-args: its clause is
    // keyed by the call's actual coordinates.
    assert_eq!(cons.clauses.len(), 1);
    let clause = &cons.clauses[0];
    assert_eq!(
        clause.key,
        "Tail, List::Cons<U, T, Head, List::Nil<U, T>>",
        "the per-call-site clause is keyed by the call's actual coordinates"
    );
    let out = expand_str(src);
    assert!(
        out.contains("InputRec < Tail , List :: Cons < U , T , Head , List :: Nil < U , T > > > : ListBinOp :: TypeMotiveDomain < U , T , M >"),
        "the per-call-site clause must be spelled at the call's coordinates: {out}"
    );
    // the fiber lowers over the same coordinates:
    assert!(
        out.contains("< < InputRec < Tail , List :: Cons < U , T , Head , List :: Nil < U , T > > >"),
        "the double projection is carried by the call's coordinates: {out}"
    );
    let mut forms = Vec::new();
    fn direct_forms2(r: &crate::plan::zfn::ZfnRhs, out: &mut Vec<bool>) {
        match r {
            crate::plan::zfn::ZfnRhs::Path { args, .. } => args.iter().for_each(|a| direct_forms2(a, out)),
            crate::plan::zfn::ZfnRhs::Ih(ih) => {
                out.push(ih.direct_form);
                ih.args.iter().for_each(|a| direct_forms2(a, out));
            }
        }
    }
    direct_forms2(&cons.rhs, &mut forms);
    assert_eq!(forms, vec![false], "the synthesized-arg call is modified-args");
}

#[test]
fn zfn_rejections() {
    // the top-level body must be a match (the T2 hand-forward):
    let out = expand_str("zfn F: ListBinOp<U: Universe, T: Type<U>> { L2 }");
    assert!(out.contains("the zfn body must be a"), "got: {out}");
    // the tactic bodies are a future slice:
    let out = expand_str("zfn F: EqPi<H: A = B> { Eq::congr!(H: A = B, Z => Z) }");
    assert!(out.contains("the tactic bodies"), "got: {out}");
    // nested matches are a future slice:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => match L2 as List::AsTrait<U = U, T = T> { List::Nil<U, T> => L2 },
            }
        }"#);
    assert!(out.contains("nested matches"), "got: {out}");
    // the tactic ARM RHS is a future slice (the analysis rejects it before
    // rustc ever sees the hypothesis-less congr):
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => Eq::congr!(H: L1 = L1, Z => Z),
            }
        }"#);
    assert!(out.contains("the tactic arm RHS"), "got: {out}");
    // the scrutinee must be a term arg:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match U as List::AsTrait<U = U, T = T> { List::Nil<U, T> => L2 }
        }"#);
    assert!(out.contains("is not a term argument"), "got: {out}");
    // the scrutinee spelling must match the field's bound domain:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as Nat::AsTrait<U = U, T = T> { List::Nil<U, T> => L2 }
        }"#);
    assert!(out.contains("does not match the scrutinee's telescope bound"), "got: {out}");
    // a fixed-level scrutinee domain (no coords) is a future slice:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, N: Nat::AsTrait> {
            match N as Nat::AsTrait { Nat::Zero => N }
        }"#);
    assert!(out.contains("fixed-level scrutinee domain"), "got: {out}");
    // duplicate arms are E0119 downstream — rejected at analysis:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => L2,
                List::Nil<U, T> => L2,
            }
        }"#);
    assert!(out.contains("duplicate arm"), "got: {out}");
    // the arm's pattern domain must name the scrutinee's:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> { Nat::Zero => L2 }
        }"#);
    assert!(out.contains("does not match the scrutinee's domain"), "got: {out}");
    // an unknown RHS name is rejected (with the scope listed):
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> { List::Nil<U, T> => L3 }
        }"#);
    assert!(out.contains("`L3` is not in scope"), "got: {out}");
    // the scrutinee itself is NOT in scope at an arm:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> { List::Nil<U, T> => L1 }
        }"#);
    assert!(out.contains("`L1` is not in scope"), "got: {out}");
    // a foreign Apply call is a future form:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => L2,
                List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                    List::Cons<U, T, Head, Other::Apply<Tail, L2>>,
            }
        }"#);
    assert!(out.contains("a foreign `Apply` call"), "got: {out}");
    // the recursive call's arity is checked (the record args):
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => L2,
                List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                    List::Cons<U, T, Head, F::Apply<Tail>>,
            }
        }"#);
    assert!(out.contains("the recursive call surface takes the record args"), "got: {out}");
    // the fully explicit call form validates the coord prefix:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => L2,
                List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                    List::Cons<U, T, Head, F::Apply<T, U, Tail, L2>>,
            }
        }"#);
    assert!(out.contains("the fully explicit call form prefixes"), "got: {out}");
    // `Self::` mentions are the interface form:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> { List::Nil<U, T> => Self::L1 }
        }"#);
    assert!(out.contains("`Self::` mentions"), "got: {out}");
    // the coord re-instantiations must match the scrutinee's coords, in order:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> { List::Nil<T, U> => L2 }
        }"#);
    assert!(out.contains("re-instantiate the scrutinee's coordinates in order"), "got: {out}");
    // a pattern binding shadows a telescope name:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> {
                List::Nil<U, T> => L2,
                List::Cons<L2: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> => L2,
            }
        }"#);
    assert!(out.contains("shadows a telescope name"), "got: {out}");
    // fixed names of the emission are rejected at pattern position:
    let out = expand_str(r#"
        zfn F: ListBinOp<U: Universe, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>> {
            match L1 as List::AsTrait<U = U, T = T> { List::Nil<U, T> => L2, List::Cons<Input: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> => L2 }
        }"#);
    assert!(out.contains("fixed name"), "got: {out}");
}

// ══════════════════════════════════════════════════════════════════════════
// T7 — the reasoning layer: the body-grammar round-trip, the statement
// desugar, and the malformed-spans matrix (rustc-free)
// ════════════════════════════════════════════════════════════════════════

use crate::plan::decl_zfn::site_key;
use crate::plan::statement::StatementPlan;
use crate::plan::zstruct::SiteArg;
use crate::syntax::proof::ProofBody;

/// Parse a one-theorem fixture into its DESUGARED plan (the statement
/// desugar — `analyze/statement.rs`).
fn theorem_plan(src: &str) -> crate::plan::statement::TheoremPlan {
    let ts = TokenStream::from_str(src).unwrap();
    let mut cursor = Cursor::new(ts);
    let block = parse_dtt_block(&mut cursor).unwrap();
    let Node::Theorem(def) = &block.nodes[0] else {
        panic!("not a theorem node");
    };
    crate::analyze::statement::plan_theorem(def).expect("the fixture theorem analyzes")
}

// ── group 1: the round-trip (the ConcatNil flagship surface) ──

#[test]
fn concatnil_theorem_and_proof_round_trip() {
    // THE flagship surface (full_project §Background's reasoning-layer
    // pair): a statement (the `A = B` sugar over `Concat::Apply`) and an
    // induction proof inhabiting it — parsed into TheoremDef/ProofDef
    // with the interlocking shapes.
    let src = format!("{THEOREM_CONCATNIL} {PROOF_INDUCTION}");
    let block = parse_ok(&src);
    assert_eq!(block.nodes.len(), 2);
    let (Node::Theorem(thm), Node::Proof(prf)) = (&block.nodes[0], &block.nodes[1]) else {
        panic!("expected a theorem then a proof");
    };
    // the theorem: the name, the 3-bound telescope, the Eq-sugar statement.
    assert_eq!(id(&thm.name), "ConcatNil");
    assert_eq!(thm.telescope.bounds.len(), 3);
    let Codomain::EqSugar(lhs, rhs) = &thm.statement else {
        panic!("the statement should be EqSugar, got {:?}", thm.statement);
    };
    let Expr::Apply { path, args, .. } = lhs else {
        panic!("the statement's LHS should be the Concat::Apply call");
    };
    assert_eq!(id(&path.segments[0]), "Concat");
    assert_eq!(args.len(), 4);
    assert!(matches!(args[3], Expr::Qualified { .. })); // List::Nil<U, T>
    assert_eq!(expr_ident_str(rhs), "L");
    // the proof: names the theorem as its target, eliminates on the
    // telescope's `L`, both arms direct Refl witnesses.
    assert_eq!(id(&prf.target), "ConcatNil");
    let ProofBody::Induction(m) = &prf.body else {
        panic!("expected an induction body");
    };
    assert_eq!(id(&m.scrutinee), "L");
    assert_eq!(m.arms.len(), 2);
    for arm in &m.arms {
        assert!(
            matches!(arm.rhs, ZfnBody::Expr(Expr::Qualified { .. })),
            "each arm should be a Refl witness, got {:?}",
            arm.rhs
        );
    }
}

#[test]
fn proof_by_appeal_parses_as_the_call_surface() {
    // The `by {Theorem}<{args}>` form (T7) mints the call-surface
    // `{Theorem}::Apply<{args}>` expr — ONE appeal representation
    // (full_project §Roadmap's gloss: "by-appeals (`Apply` of another
    // theorem)").
    let Node::Proof(p) = one_node("proof ConcatNil { by ConcatCongr<U, T, L> }") else {
        panic!("not a proof");
    };
    assert_eq!(id(&p.target), "ConcatNil");
    let ProofBody::Appeal(Expr::Apply { path, args, .. }) = &p.body else {
        panic!("the by-form should be an appeal, got {:?}", p.body);
    };
    assert_eq!(id(&path.segments[0]), "ConcatCongr");
    assert_eq!(id(&path.segments[1]), "Apply");
    assert_eq!(args.len(), 3);
    assert_eq!(expr_ident_str(&args[0]), "U");

    // the arg-less form: `by Th` ↦ `Th::Apply<>` (an empty telescope).
    let Node::Proof(p) = one_node("proof P { by Refl_Theorem }") else {
        panic!("not a proof");
    };
    let ProofBody::Appeal(Expr::Apply { path, args, .. }) = &p.body else {
        panic!("the arg-less by-form should be an appeal");
    };
    assert_eq!(id(&path.segments[0]), "Refl_Theorem");
    assert!(args.is_empty());
}

#[test]
fn proof_congr_body_parses_with_the_ret_annotation() {
    // The delegation tactic in proof-body position, with the optional ret
    // annotation (`Z => F<.., Z>: T`, dtt_design's congr BNF).
    let src = r#"
        proof ConcatNil {
            Eq::congr!(H: Concat::Apply<U, T, List::Nil<U, T>, L> = L,
                       Z => Concat::Apply<U, T, L, Z>: List::AsType<U, T>)
        }"#;
    let Node::Proof(p) = one_node(src) else {
        panic!("not a proof");
    };
    let ProofBody::Congruence(t) = &p.body else {
        panic!("expected the congr tactic, got {:?}", p.body);
    };
    assert_eq!(expr_ident_str(&t.hyp), "H");
    assert!(matches!(t.lhs, Expr::Apply { .. }));
    assert_eq!(expr_ident_str(&t.rhs), "L");
    assert_eq!(id(&t.binder), "Z");
    assert!(matches!(t.body, Expr::Apply { .. }));
    let ret = t.ret.as_ref().expect("the ret annotation should parse");
    assert!(matches!(ret, Expr::Qualified { .. })); // List::AsType<U, T>
}

#[test]
fn proof_trailing_semicolon_is_accepted() {
    // The spec's `proof {Name} { .. };` spelling — the trailing `;` is
    // optional (the T2 no-`;` spelling stays legal, pinned by every
    // other proof fixture above).
    let Node::Proof(p) = one_node("proof P { Eq::Refl<U, T, X> };") else {
        panic!("not a proof");
    };
    assert!(matches!(p.body, ProofBody::Witness(_)));
}

// ── group 2: the desugar (the worked example + the pass-through) ──

#[test]
fn theorem_statement_eq_sugar_desugars_to_the_four_eq_coordinates() {
    // THE worked example (the spec's acceptance): `Concat::Apply<U, T, L,
    // List::Nil<U, T>> = L` produces EXACTLY the kernel Eq's four
    // coordinates — per dtt_design_rework §Universe Levels'
    // `Eq::AsTrait<U = univ::OfTerm<Expr1>, T = TypeOf<Expr1>, Expr1,
    // Expr2>`: U = OfTerm<LHS> (the level of the LHS's type), T = TypeOf<LHS>
    // (the LHS's type — spelled `<LHS as dtt::InferType>::Type`; the
    // kernel has the OfTerm alias but not TypeOf), X = the LHS, Y = the
    // RHS. Both projections are carried by the LHS.
    let plan = theorem_plan(THEOREM_CONCATNIL);
    assert_eq!(id(&plan.name), "ConcatNil");
    assert_eq!(
        plan.telescope_names
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>(),
        ["U", "T", "L"],
        "the telescope names are the statement's scope"
    );
    let StatementPlan::Eq(coords) = &plan.statement else {
        panic!("the Eq-sugar statement should desugar, got {:?}", plan.statement);
    };
    let lhs = "Concat::Apply<U, T, L, List::Nil<U, T>>";
    assert_eq!(site_key(&coords.u), format!("dtt::OfTerm<{lhs}>"), "the U coordinate");
    assert_eq!(
        site_key(&coords.t),
        format!("<{lhs} as dtt::InferType>::Type"),
        "the T coordinate"
    );
    assert_eq!(site_key(&coords.x), lhs, "the X coordinate");
    assert_eq!(site_key(&coords.y), "L", "the Y coordinate");

    // the minted coordinates render through the shared site printers —
    // T9's emitter consumes them as-is (the exact identities are the
    // site_key pins above; these check the rendered head/subject
    // spellings, robust to token-stream spacing):
    let u = crate::emit::shared::site_expr(&coords.u).to_string();
    assert!(u.contains("dtt :: OfTerm <"), "the U spelling: {u}");
    assert!(u.contains("Concat :: Apply < U , T , L , List :: Nil"), "the U subject: {u}");
    let t = crate::emit::shared::site_expr(&coords.t).to_string();
    assert!(t.contains("as dtt :: InferType > :: Type"), "the T spelling: {t}");
    assert!(t.contains("Concat :: Apply < U , T , L , List :: Nil"), "the T subject: {t}");
}

#[test]
fn theorem_statement_as_trait_path_passes_through() {
    // A statement that is already an AsTrait path passes through: the
    // kernel Eq domain resolves `dtt::`-rooted (the desugar target's own
    // domain); a user domain is crate-rooted (the decl zfn codomain's
    // rule).
    let src = r#"
        theorem EqRefl<U: Universe, T: Type<U>, X: TypeCheck<T>>:
            Eq::AsTrait<U = U, T = T, X = X, Y = X>;"#;
    let plan = theorem_plan(src);
    let StatementPlan::AsTrait { bound, .. } = &plan.statement else {
        panic!("the AsTrait statement should pass through, got {:?}", plan.statement);
    };
    let chain = &bound.chain[0];
    assert_eq!(id(&chain[0]), "dtt");
    assert_eq!(id(&chain[1]), "Eq");
    assert_eq!(id(&chain[2]), "AsTrait");
    assert_eq!(bound.args.len(), 4);
    assert!(matches!(&bound.args[3], SiteArg::Named { name, .. } if id(name) == "Y"));

    let src = r#"
        theorem Th<U: Universe, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
            List::AsTrait<U = U, T = T>;"#;
    let plan = theorem_plan(src);
    let StatementPlan::AsTrait { bound, .. } = &plan.statement else {
        panic!("the user-domain statement should pass through");
    };
    let chain = &bound.chain[0];
    assert_eq!(id(&chain[0]), "crate");
    assert_eq!(id(&chain[1]), "List");
}

#[test]
fn theorem_statement_rejections() {
    // an unknown bare name (the zfn arm-RHS discipline — the statement is
    // the theorem's meaning; a bare ident names a telescope coordinate):
    let out = expand_str("theorem T<U: Universe>: A = U;");
    assert!(out.contains("`A` is not in scope"), "got: {out}");
    // the empty-telescope spelling of the same error:
    let out = expand_str("theorem T: A = B;");
    assert!(out.contains("the telescope is empty"), "got: {out}");
    // `Self::` mentions are the subscription's form:
    let out = expand_str("theorem T<Ty: Type<L0>>: Self::Ty = Ty;");
    assert!(out.contains("`Self::` mentions"), "got: {out}");
    // duplicate telescope names:
    let out = expand_str("theorem T<U: Universe, U: Universe>: U = U;");
    assert!(out.contains("duplicate name"), "got: {out}");
    // and the analysis errors surface AHEAD of the not-yet report — a
    // well-formed statement still reaches it (the not-yet pin above).
}

// ── group 3: malformed statement / congr! — spanned errors ──

#[test]
fn malformed_statement_errors_with_offending_span() {
    // `theorem T: A;` — the Eq sugar's `=` is missing.
    let src = "theorem T: A;";
    let err = parse_err(src);
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedPunct { ch: '=' })
    ));
    // The error carries the span of the offending token — the `;` right
    // after the LHS (token index 4); Span has no PartialEq, so compare
    // Debug renderings (the doctests exercise the real span via rustc).
    let ts = TokenStream::from_str(src).unwrap();
    let offending = ts.into_iter().nth(4).expect("token index 4 exists");
    assert_eq!(format!("{:?}", err.span), format!("{:?}", offending.span()));

    // `theorem T: A = ;` — the RHS side is missing.
    let err = parse_err("theorem T: A = ;");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedIdent)
    ));
}

#[test]
fn malformed_congr_in_proof_position_errors() {
    // The delegation tactic's comma is missing (the proof-body position;
    // the zfn-position case is `malformed_congr_errors`'s — the span
    // discipline is the same cursor code path, exercised with a real
    // span by the doctests).
    let err = parse_err("proof T { Eq::congr!(H: A = B Z => F<Z>) }");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedPunct { ch: ',' })
    ));
    // the binder's `=>` is missing:
    let err = parse_err("proof T { Eq::congr!(H: A = B, Z F<Z>) }");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedPunct { ch: '=' })
    ));
}

#[test]
fn malformed_by_appeal_errors() {
    // `by` with no theorem name:
    let err = parse_err("proof T { by }");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedIdent)
    ));
    // an unterminated argument list:
    let err = parse_err("proof T { by Th<U }");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedPunct { ch: '>' })
    ));
}
