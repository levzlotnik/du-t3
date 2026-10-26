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
zfn Concat<U: Universe, T: Type<U>,
    L1: List::AsTrait<U = U, T = T>,
    L2: List::AsTrait<U = U, T = T>,
>: List::AsTrait<U = U, T = T>
{
    match L1 as List::AsTrait<U = U, T = T> {
        List::Nil<U, T> => L2,
        List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
            List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
    }
}"#;

const ZFN_CONCATCONGR: &str = r#"
zfn ConcatCongr<
    U: Universe, T: Type<U>,
    L: List::AsTrait<U = U, T = T>,
    L1: List::AsTrait<U = U, T = T>,
    L2: List::AsTrait<U = U, T = T>,
    H_Eq: L1 = L2,
>: Concat::Apply<U, T, L, L1> = Concat::Apply<U, T, L, L2>
{
    Eq::congr!(H_Eq: L1 = L2, Z => Concat::Apply<U, T, L, Z>)
}"#;

const THEOREM_APPENDNIL: &str = r#"
theorem AppendNil<U: Universe, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
    Concat::Apply<U, T, L, List::Nil<U, T>> = L;"#;

const PROOF_WITNESS: &str = r#"
proof AppendNil { Eq::Refl<U, T, List::Nil<U, T>> }"#;

const PROOF_APPEAL: &str = r#"
proof AppendNil { AppendNil::Apply<U, T, L> }"#;

const PROOF_INDUCTION: &str = r#"
proof AppendNil {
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
    assert_eq!(def.restated_telescope.bounds.len(), 4);
    match &def.target {
        Codomain::AsTrait(r) => {
            assert_eq!(id(&r.domain), "List");
            assert_eq!(r.args.len(), 2);
        }
        other => panic!("Concat's target should be AsTrait, got {other:?}"),
    }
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
    assert!(matches!(&nil_arm.rhs, ZfnBody::Expr(e) if id_match(e, "L2")));

    // Cons arm: pattern with two fresh bindings; RHS a Cons whose last arg
    // is the recursive call `Concat::Apply<Tail, L2>` (the IH surface form).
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
    assert_eq!(def.restated_telescope.bounds.len(), 6);
    match &def.restated_telescope.bounds[5].rhs {
        BoundRhs::EqSugar(lhs, rhs) => {
            assert_eq!(expr_ident_str(lhs), "L1");
            assert_eq!(expr_ident_str(rhs), "L2");
        }
        other => panic!("H_Eq's bound should be EqSugar, got {other:?}"),
    }
    assert!(matches!(def.target, Codomain::EqSugar(_, _)));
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
    let Node::Theorem(def) = one_node(THEOREM_APPENDNIL) else {
        panic!("not a theorem");
    };
    assert_eq!(id(&def.name), "AppendNil");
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
    assert_eq!(id(&witness.target), "AppendNil");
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
        "{ZENUM_LIST} {ZSTRUCT_SCHEMA} {DECL_ZFN_LISTBINOP} {ZFN_CONCAT} {THEOREM_APPENDNIL} {PROOF_WITNESS}"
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

    // the role-name alias: E abbreviates Entity → `Entity<D>`; V does not
    // abbreviate Sense → no alias (the golden's set, pos.rs:676-680).
    assert_eq!(
        plan.coords[0].alias.as_ref().unwrap().to_string(),
        "Entity"
    );
    assert!(plan.coords[1].alias.is_none());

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
        "pub trait AsTrait : Gate",
        "pub struct AsType < U : Univ , T : Type < U > >",
        // the plain promotion blanket (FINDINGS §2's settled form):
        "impl < I : intro :: Intro > AsTrait for I",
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
fn zenum_law5_two_domain_blankets_are_flagged() {
    // law 5's block-level guard: at most one domain-wide InferType blanket.
    // Post-split no plan is DomainBlanket (the E0210 finding) so the guard
    // is dormant — pinned here by exercising the pass on the corpus's own
    // block (one coordinated + one telescope-less zenum: legal).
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
    let err = parse_err("zfn F: A = A { Eq::congr!(H: A = A) }");
    assert!(matches!(
        err.inner,
        ErrorKind::Parse(ParseErrorKind::ExpectedPunct { ch: ',' })
    ));
}

// ── the not-yet-emitted expansion (internal pipeline, rustc-free) ──

#[test]
fn each_not_yet_kind_expands_to_not_yet_emitted() {
    // T3: the zstruct emits; T4: the zenum emits; the other four kinds
    // still report themselves.
    let cases = [
        ("decl zfn", "decl zfn F<U: Universe>: U = U;"),
        ("zfn", "zfn F: A = A { Eq::congr!(H: A = A, Z => Z) }"),
        ("theorem", "theorem T: A = A;"),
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
