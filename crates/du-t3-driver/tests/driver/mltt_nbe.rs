//! Targeted driver tests for the MLTT + NbE + `elim::{small, large}` +
//! Lean-exact `below` ABI:
//! - `MatchKind::Large` (`Foo<N>: Type`, `NestedList<N, T>: Type`, `Fam<N>: Type`),
//! - `MatchKind::SmallBelow` (`PairUp`, `TreeGrandchildSum`, `VecPairSum`),
//! - `MatchKind::LargeBelow` (`FibType<N>: Type`),
//! - Exhaustiveness preemption across `Large`, `SmallBelow`, and `LargeBelow`,
//! - Named typed holes inside `Small`, `Type`-returning (`Large` surface),
//!   and `Below` (top-level + nested) matches,
//! - `WorkspaceService` `eval`, `check_eq`, `suggest_arms`, and `list_program`.

use std::collections::BTreeMap;
use std::fs;

use du_t3_driver::diag::{DiagKind, HoleInfoView};
use du_t3_driver::program::{HoleEnclosingExpr, MatchKind, ZfnBody};

use crate::common::{Env, workspace_root};

/// Verify `Program::collect` and `run_collecting` covering `MatchKind::Large`,
/// `MatchKind::SmallBelow`, `MatchKind::LargeBelow`, and `below` domain reflection.
#[test]
fn collects_and_checks_large_small_below_and_large_below_matches() {
    let env = Env::new();
    let src = r#"
du_t3::setup!();
use du_t3::std::{TList, TNat, TPair};
use du_t3_corpus::{Mode, Nat};

du_t3::program! {
    use zfn TNat::Add as _;

    zenum Tree<T: Type> {
        Leaf<T>,
        Node<T, Left: Tree::Value<T>, Val: OfType<T>, Right: Tree::Value<T>>,
    }

    zfn Foo<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Void::AsType,
            TNat::Succ<K: TNat::Value> => Unit::AsType,
        }
    }

    zfn NestedList<N: TNat::Value, T: Type>: Type {
        match N {
            TNat::Zero => T,
            TNat::Succ<K: TNat::Value> => TList::AsType<NestedList<K, T>>,
        }
    }

    zfn Fam<N: Nat::Value>: Type {
        use Nat::intro::*;
        match N {
            Zero => Nat::AsType,
            Succ<K: Nat::Value> => Mode::AsType,
        }
    }

    zfn HalfCeil<N: TNat::Value>: TNat::Value {
        use TNat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: TNat::Value> => match K {
                Zero => Succ<Zero>,
                Succ<J: TNat::Value> => Succ<HalfCeil<J>>,
            },
        }
    }

    zfn PairUp<L: TList::Value<TNat::AsType>>: TList::Value<TNat::AsType> {
        use TList::intro::*;
        match L {
            Nil<TNat::AsType> => Nil<TNat::AsType>,
            Cons<TNat::AsType, H1: TNat::Value, Tail: TList::Value<TNat::AsType>> => match Tail {
                Nil<TNat::AsType> => Cons<TNat::AsType, H1, Nil<TNat::AsType>>,
                Cons<TNat::AsType, H2: TNat::Value, T2: TList::Value<TNat::AsType>> =>
                    Cons<TNat::AsType, TNat::Add<H1, H2>, PairUp<T2>>,
            },
        }
    }

    zfn TreeGrandchildSum<Tr: Tree::Value<TNat::AsType>>: TNat::Value {
        use Tree::intro::*;
        match Tr {
            Leaf<TNat::AsType> => TNat::Zero,
            Node<
                TNat::AsType,
                Left: Tree::Value<TNat::AsType>,
                Val: TNat::Value,
                Right: Tree::Value<TNat::AsType>,
            > => match Left {
                Leaf<TNat::AsType> => TNat::Add<Val, TreeGrandchildSum<Right>>,
                Node<
                    TNat::AsType,
                    LL: Tree::Value<TNat::AsType>,
                    LV: TNat::Value,
                    LR: Tree::Value<TNat::AsType>,
                > => TNat::Add<
                    TNat::Add<Val, TNat::Add<TreeGrandchildSum<LL>, TreeGrandchildSum<LR>>>,
                    TreeGrandchildSum<Right>,
                >,
            },
        }
    }

    zenum NatVec: <N: TNat::Value> -> Type {
        NVNil => NatVec::Value<N = TNat::Zero>,
        NVCons<Head: TNat::Value, Tail: NatVec::Value<N = NPrev>>
            => NatVec::Value<N = TNat::Succ<NPrev>>,
    }

    zfn VecPairSum<V: NatVec::Value>: NatVec::Value<N = HalfCeil<V::N>> {
        use NatVec::intro::*;
        match V as NatVec::Value<N: TNat::Value = V::N> {
            NVNil => NVNil,
            NVCons<H1: TNat::Value, Tail: NatVec::Value> =>
                match Tail as NatVec::Value<N: TNat::Value = Tail::N> {
                    NVNil => NVCons<H1, NVNil>,
                    NVCons<H2: TNat::Value, T2: NatVec::Value> =>
                        NVCons<TNat::Add<H1, H2>, VecPairSum<T2>>,
                },
        }
    }

    zfn FibType<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Unit::AsType,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => Void::AsType,
                TNat::Succ<K2: TNat::Value> => TPair::AsType<FibType<K>, FibType<K2>>,
            },
        }
    }
}
"#;
    let file = env.out_dir.join("proc_mltt_match_kinds.rs");
    fs::write(&file, src).expect("write mltt match kinds fixture");
    let args = env.compile_args("proc_mltt_match_kinds", &file, true);

    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(
        ok && diags.is_empty(),
        "clean MLTT + NbE fixture must pass with 0 diagnostics: ok={ok}, diags={diags:#?}"
    );

    let kinds: BTreeMap<String, (MatchKind, usize, bool)> =
        du_t3_driver::run_with_program(&args, |tcx, prog| {
            let tree_zenum = prog
                .zenums
                .values()
                .find(|z| tcx.item_name(z.id.0).as_str() == "Tree")
                .expect("Tree zenum");
            assert!(
                tree_zenum.below_brec_matcher.is_some()
                    && tree_zenum.below_brec_step.is_some()
                    && tree_zenum.below_motive_family.is_some()
                    && tree_zenum.below_large_matcher.is_some(),
                "Tree must reflect all four `below` definitions: {tree_zenum:#?}"
            );

            let mut out = BTreeMap::new();
            for &zid in &prog.local_zfns {
                let zfn = &prog.zfns[&zid];
                let name = tcx.item_name(zfn.display_def_id()).as_str().to_string();
                let ZfnBody::Match { match_id, .. } = zfn.body else {
                    panic!("expected top-level match body for `{name}`");
                };
                let m = &prog.matches[&match_id];
                out.insert(name, (m.kind, m.arms.len(), m.is_top_match));
            }
            out
        })
        .expect("run_with_program returned None");

    assert_eq!(kinds["Foo"], (MatchKind::Large, 2, true));
    assert_eq!(kinds["NestedList"], (MatchKind::Large, 2, true));
    assert_eq!(kinds["Fam"], (MatchKind::Large, 2, true));
    assert_eq!(kinds["HalfCeil"], (MatchKind::SmallBelow, 2, true));
    assert_eq!(kinds["PairUp"], (MatchKind::SmallBelow, 2, true));
    assert_eq!(kinds["TreeGrandchildSum"], (MatchKind::SmallBelow, 2, true));
    assert_eq!(kinds["VecPairSum"], (MatchKind::SmallBelow, 2, true));
    assert_eq!(kinds["FibType"], (MatchKind::LargeBelow, 2, true));
}

/// Verify Phase 2A exhaustiveness preemption works across `Large`,
/// `SmallBelow`, and `LargeBelow` matches.
#[test]
fn missing_arms_preempted_across_large_and_below_match_kinds() {
    let env = Env::new();
    let src = r#"
du_t3::setup!();
use du_t3::std::{TNat, TPair};

du_t3::program! {
    zfn MissingLarge<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Void::AsType,
        }
    }

    zfn MissingSmallBelow<N: TNat::Value>: TNat::Value {
        use TNat::intro::*;
        match N {
            Succ<K: TNat::Value> => match K {
                Zero => Succ<Zero>,
                Succ<J: TNat::Value> => Succ<MissingSmallBelow<J>>,
            },
        }
    }

    zfn MissingLargeBelow<N: TNat::Value>: Type {
        match N {
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => Void::AsType,
                TNat::Succ<K2: TNat::Value> => TPair::AsType<MissingLargeBelow<K>, MissingLargeBelow<K2>>,
            },
        }
    }
}
"#;
    let file = env.out_dir.join("proc_mltt_missing_arms.rs");
    fs::write(&file, src).expect("write missing arms fixture");
    let args = env.compile_args("proc_mltt_missing_arms", &file, false);

    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "missing arms must fail");
    let missing_msgs: Vec<&str> = diags
        .iter()
        .filter(|d| d.kind == DiagKind::MissingMatchArm)
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        missing_msgs.len(),
        3,
        "expected exactly 3 MissingMatchArm diagnostics across Large/SmallBelow/LargeBelow: {diags:#?}"
    );
    assert!(
        missing_msgs
            .iter()
            .any(|m| m.contains("MissingLarge") && m.contains("`Succ`")),
        "missing Large arm diagnostic: {missing_msgs:?}"
    );
    assert!(
        missing_msgs
            .iter()
            .any(|m| m.contains("MissingSmallBelow") && m.contains("`Zero`")),
        "missing SmallBelow arm diagnostic: {missing_msgs:?}"
    );
    assert!(
        missing_msgs
            .iter()
            .any(|m| m.contains("MissingLargeBelow") && m.contains("`Zero`")),
        "missing LargeBelow arm diagnostic: {missing_msgs:?}"
    );
}

/// Verify named typed holes work inside `Small`, `Type`-returning (`Large`
/// surface), and `Below` matches (both top-level and nested arms, with the
/// internal `__Below` capture cleanly filtered from context).
#[test]
fn holes_inside_small_type_returning_and_below_matches() {
    let env = Env::new();
    let src = r#"
du_t3::setup!();
use du_t3::std::{TNat, TPair};

du_t3::program! {
    zfn SmallMatchHole<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => ?small_z,
            TNat::Succ<K: TNat::Value> => K,
        }
    }

    zfn TypeMatchHole<N: TNat::Value>: Type {
        match N {
            TNat::Zero => ?type_z,
            TNat::Succ<K: TNat::Value> => Unit::AsType,
        }
    }

    zfn BelowTopAndNestedHoles<N: TNat::Value>: TNat::Value {
        use TNat::intro::*;
        match N {
            Zero => ?below_top,
            Succ<K: TNat::Value> => match K {
                Zero => ?below_nested,
                Succ<J: TNat::Value> => Succ<BelowTopAndNestedHoles<J>>,
            },
        }
    }

    zfn BelowTypeHole<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Unit::AsType,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => ?below_ty_one,
                TNat::Succ<K2: TNat::Value> => TPair::AsType<BelowTypeHole<K>, BelowTypeHole<K2>>,
            },
        }
    }
}
"#;
    let file = env.out_dir.join("proc_mltt_holes.rs");
    fs::write(&file, src).expect("write mltt holes fixture");
    let args = env.compile_args("proc_mltt_holes", &file, false);

    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "fixture with holes must fail");
    assert_eq!(
        diags.len(),
        5,
        "expected exact 5 TypedHole diagnostics: {diags:#?}"
    );
    assert!(
        diags.iter().all(|d| d.kind == DiagKind::TypedHole),
        "expected strictly TypedHole diagnostics: {diags:#?}"
    );

    let views: BTreeMap<String, HoleInfoView> =
        du_t3_driver::run_with_program(&args, |tcx, prog| {
            prog.local_holes
                .iter()
                .map(|hid| {
                    let h = &prog.holes[hid];
                    assert!(
                        matches!(h.enclosing, HoleEnclosingExpr::MatchArm(_)),
                        "expected MatchArm enclosing for `?{}`: {:?}",
                        h.name,
                        h.enclosing
                    );
                    (h.name.as_str().to_string(), h.to_view(tcx, prog))
                })
                .collect()
        })
        .expect("run_with_program returned None");

    assert_eq!(views["small_z"].goal.direct, vec!["du_t3::std::TNat::Value"]);
    assert_eq!(views["type_z"].goal.direct, vec!["du_t3::Type"]);
    assert_eq!(
        views["below_top"].goal.direct,
        vec!["du_t3::std::TNat::Value"]
    );
    assert!(
        views["below_top"].context.is_empty(),
        "internal `__Below` capture must be filtered from context: {:?}",
        views["below_top"].context
    );
    assert_eq!(
        views["below_nested"].goal.direct,
        vec!["du_t3::std::TNat::Value"]
    );
    assert!(
        views["below_nested"].context.is_empty(),
        "internal `__Below` capture must be filtered from nested below context: {:?}",
        views["below_nested"].context
    );
    assert_eq!(views["below_ty_one"].goal.direct, vec!["du_t3::Type"]);
    assert!(
        views["below_ty_one"].context.is_empty(),
        "internal `__Below` capture must be filtered from type below context: {:?}",
        views["below_ty_one"].context
    );
}

/// End-to-end `WorkspaceService` queries (`list_program`, `suggest_arms`,
/// `eval`, `check_eq`) over `du-t3-corpus` using the MLTT + NbE ABI.
#[test]
fn workspace_service_queries_over_mltt_nbe_abi() {
    let svc = du_t3_driver::service::WorkspaceService::new(workspace_root());

    let summary = svc
        .list_program(None, None, Some("zfn"), Some("du-t3-corpus"))
        .expect("list_program on du-t3-corpus");
    let fn_names: Vec<&str> = summary.items.iter().map(|f| f.name.as_str()).collect();
    for expected in [
        "funcs::Add",
        "funcs::Double",
        "funcs::Fam",
        "funcs::VecAppend",
        "funcs::VecReverse",
    ] {
        assert!(
            fn_names.contains(&expected),
            "list_program missing `{expected}`: {fn_names:?}"
        );
    }
    let fam = summary
        .items
        .iter()
        .find(|f| f.name == "funcs::Fam")
        .expect("Fam summary");
    assert_eq!(fam.kind, "zfn");
    assert_eq!(fam.return_bound.as_deref(), Some("Type"));

    let arms = svc
        .suggest_arms("Vec", Some("du-t3-corpus"))
        .expect("suggest_arms for Vec");
    assert!(
        arms.scrutinee_hint
            .as_deref()
            .is_some_and(|h| h.contains("Vec::Value")),
        "expected `::Value` scrutinee hint: {arms:#?}"
    );
    assert_eq!(arms.arms.len(), 2, "expected VNil and VCons arms: {arms:#?}");

    let ev_fam = svc
        .eval(
            "Fam<Nat::Zero>",
            &["use du_t3_corpus::{Fam, Nat};".to_string()],
            Some("du-t3-corpus"),
        )
        .expect("eval Fam<Zero>");
    assert!(ev_fam.ok, "Fam<Zero> eval failed: {ev_fam:#?}");
    assert_eq!(ev_fam.normalized.as_deref(), Some("domains::Nat::AsType"));

    let eq_add = svc
        .check_eq(
            "Add<Nat::Succ<Nat::Zero>, Nat::Succ<Nat::Zero>>",
            "Nat::Succ<Nat::Succ<Nat::Zero>>",
            &["use du_t3_corpus::{Add, Nat};".to_string()],
            Some("du-t3-corpus"),
        )
        .expect("check_eq Add<1, 1> == 2");
    assert!(
        eq_add.ok && eq_add.equal,
        "Add<1, 1> == 2 equality failed: {eq_add:#?}"
    );

    let neq_fam = svc
        .check_eq(
            "Fam<Nat::Zero>",
            "Mode::AsType",
            &["use du_t3_corpus::{Fam, Mode, Nat};".to_string()],
            Some("du-t3-corpus"),
        )
        .expect("check_eq Fam<Zero> != Mode::AsType");
    assert!(
        neq_fam.ok && !neq_fam.equal,
        "expected Fam<Zero> != Mode::AsType: {neq_fam:#?}"
    );

    let non_nf_eval = svc
        .eval("u32", &[], Some("du-t3-corpus"))
        .expect("eval u32");
    assert!(
        !non_nf_eval.ok && non_nf_eval.normalized.is_none() && non_nf_eval.error.is_some(),
        "eval must strictly require `HasEval` with zero fallback: {non_nf_eval:#?}"
    );

    let ill_typed_eval = svc
        .eval(
            "du_t3::std::TNat::Add<du_t3::std::TBool::True, du_t3::std::TNat::Zero>",
            &[],
            Some("du-t3-corpus"),
        )
        .expect("eval ill-typed Add");
    assert!(
        !ill_typed_eval.ok && ill_typed_eval.normalized.is_none() && ill_typed_eval.error.is_some(),
        "eval must reject non-normalizing DTT applications: {ill_typed_eval:#?}"
    );

    let non_nf_eq = svc
        .check_eq("u32", "u32", &[], Some("du-t3-corpus"))
        .expect("check_eq u32");
    assert!(
        !non_nf_eq.ok && !non_nf_eq.equal && non_nf_eq.error.is_some(),
        "check_eq must strictly require `HasEval` on both operands: {non_nf_eq:#?}"
    );
}
