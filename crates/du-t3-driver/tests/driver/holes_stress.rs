//! Heavy real-world stress tests for named typed holes (`?name`) built by
//! replacing subexpressions inside large `zfn` shapes (`ShapeEq`,
//! `Instr::OpCount`, `VecZip`, and nested inline `zstruct`s with associated
//! types and runtime `?`-using `fn` items).

use std::collections::BTreeMap;
use std::fs;

use du_t3_driver::diag::{GoalView, HoleInfoView};
use du_t3_driver::holes::{HoleSite, IndirectObligation};
use du_t3_driver::program::HoleEnclosingExpr;

use crate::common::Env;

/// Stress fixture combining 5 complex `zfn`s with 13 holes spanning:
/// - double-nested calls inside a 2-level match (`ShapeEqHoles`),
/// - 8-arm indexed GADT associated `zfn` with a compute block (`Instr::OpCountHoles`),
/// - length-indexed `TVec` zip with an inline `TPair` literal inside `TVec::VCons`
///   and a GADT ATB-filtered nil goal (`VecZipHoles`),
/// - nested inline `zstruct` literals with holes in associated `type` items
///   (and Rust's `?` try-operator inside a sibling runtime `fn` body),
/// - and a hole inside an inline `zstruct` literal's generic type argument.
const HEAVY_STRESS_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TList, TNat, TPair, TVec};

du_t3::program! {
    use zfn TNat::{Add as _, EqNat as _};
    use zfn TBool::And as _;
    use zfn TVec::{Head as _, Tail as _};

    /// 1. Modeled on `examples/tensor::ShapeEq` (double-nested calls in nested match).
    zfn ShapeEqHoles<
        A: TList::Value<TNat::AsType>,
        B: TList::Value<TNat::AsType>,
    >: TBool::Value {
        use du_t3::std::TList::intro::*;
        match A as TList::Value<TNat::AsType> {
            Nil<TNat::AsType> => match B as TList::Value<TNat::AsType> {
                Nil<TNat::AsType> => ?empty_eq,
                Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                    TBool::False,
            },
            Cons<TNat::AsType, HeadA: TNat::Value, TailA: TList::Value<TNat::AsType>> =>
                match B as TList::Value<TNat::AsType> {
                    Nil<TNat::AsType> => TBool::False,
                    Cons<TNat::AsType, HeadB: TNat::Value, TailB: TList::Value<TNat::AsType>> =>
                        TBool::And<
                            TNat::EqNat<?head_a, HeadB>,
                            ShapeEqHoles<TailA, ?tail_b>,
                        >,
                },
        }
    }

    /// 2. Modeled on `examples/bytecode::Instr` (8-arm indexed GADT + `impl Instr`).
    zenum Instr: <In: TNat::Value, Out: TNat::Value> -> Type {
        Nop<D: TNat::Value> => Instr::Value<In = D, Out = D>,
        Push<D: TNat::Value> => Instr::Value<In = D, Out = TNat::Succ<D>>,
        Pop<D: TNat::Value> => Instr::Value<In = TNat::Succ<D>, Out = D>,
        Dup<D: TNat::Value> => Instr::Value<In = TNat::Succ<D>, Out = TNat::Succ<TNat::Succ<D>>>,
        Swap<D: TNat::Value> => Instr::Value<In = TNat::Succ<TNat::Succ<D>>, Out = TNat::Succ<TNat::Succ<D>>>,
        Add<D: TNat::Value> => Instr::Value<In = TNat::Succ<TNat::Succ<D>>, Out = TNat::Succ<D>>,
        Mul<D: TNat::Value> => Instr::Value<In = TNat::Succ<TNat::Succ<D>>, Out = TNat::Succ<D>>,
        Seq<A: Instr::Value, B: Instr::Value<In = A::Out>> => Instr::Value<In = A::In, Out = B::Out>,
    }

    impl zenum Instr {
        zfn OpCountHoles<Self>: TNat::Value {
            use Instr::intro::*;
            match Self as Instr::Value<
                In: TNat::Value = Self::In,
                Out: TNat::Value = Self::Out,
            > {
                Nop<D: TNat::Value> => ?nop_cost,
                Push<D: TNat::Value> => TNat::lit!(1),
                Pop<D: TNat::Value> => TNat::lit!(1),
                Dup<D: TNat::Value> => TNat::lit!(1),
                Swap<D: TNat::Value> => TNat::lit!(1),
                Add<D: TNat::Value> => TNat::lit!(1),
                Mul<D: TNat::Value> => TNat::lit!(1),
                Seq<A: Instr::Value, B: Instr::Value<In = A::Out>> => {
                    let LeftCost: TNat::Value = OpCountHoles<?left_instr>;
                    let RightCost: TNat::Value = OpCountHoles<B>;
                    TNat::Add<LeftCost, ?right_cost>
                }
            }
        }
    }

    /// 3. Modeled on `VecZip` (indexed GADT + inline `TPair` literal inside `TVec::VCons`).
    zfn VecZipHoles<
        T1: Type,
        T2: Type,
        V1: TVec::Value<T1>,
        V2: TVec::Value<T2, N = V1::N>,
    >: TVec::Value<TPair::AsType<T1, T2>, N = V1::N> {
        use du_t3::std::TVec::intro::*;
        match V1 as TVec::Value<T1, N: TNat::Value = V1::N> {
            VNil<T1> => ?nil_zip,
            VCons<T1, H1: OfType<T1>, T1s: TVec::Value<T1>> => VCons<
                TPair::AsType<T1, T2>,
                TPair::Value<T1, T2> {
                    type Fst = ?pair_fst;
                    type Snd = TVec::Head<T2, T1s::N, ?head_vec>;
                },
                VecZipHoles<T1, T2, ?tail_lhs, TVec::Tail<T2, T1s::N, V2>>,
            >,
        }
    }

    /// 4. Nested inline `zstruct` literals with associated-type holes + runtime `?` try-operator.
    zenum Mode {
        Fast,
        Safe,
    }

    zstruct Config {
        type Tag: Mode::Value;
        const MAX_RETRIES: usize;
        fn label() -> &'static str;
    }

    zstruct Pipeline<M: Mode::Value> {
        type Primary: Config::Value;
        type Extra: TPair::Value<TNat::AsType, Mode::AsType>;
        const VERSION: usize;
        fn parse_retries(input: Option<usize>) -> Option<usize>;
    }

    zfn BuildNestedConfigs<M: Mode::Value, N: TNat::Value>: Pipeline::Value<M> {
        Pipeline::Value<M> {
            type Primary = Config::Value {
                type Tag = ?nested_tag;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "nested" }
            };
            type Extra = TPair::Value<TNat::AsType, Mode::AsType> {
                type Fst = TNat::Add<?cfg_n, N>;
                type Snd = M;
            };
            const VERSION: usize = 1;
            fn parse_retries(input: Option<usize>) -> Option<usize> {
                let v = input?;
                Some(v + 1)
            }
        }
    }

    /// 5. Hole inside an inline `zstruct` literal's generic type argument.
    zfn BuildPipelineTarg<M: Mode::Value, N: TNat::Value>: Pipeline::Value<M> {
        Pipeline::Value<?pipe_mode> {
            type Primary = Config::Value {
                type Tag = Mode::Safe;
                const MAX_RETRIES: usize = 1;
                fn label() -> &'static str { "targ" }
            };
            type Extra = TPair::Value<TNat::AsType, Mode::AsType> {
                type Fst = N;
                type Snd = M;
            };
            const VERSION: usize = 2;
            fn parse_retries(input: Option<usize>) -> Option<usize> {
                let v = input?;
                Some(v)
            }
        }
    }
}
"#;

/// Stress-tests backwards `direct` + `indirect` inference, nested inline
/// `zstruct` associated-type holes, GADT index-filtered constructor
/// suggestions, double-nested `Call` propagation, and `StructTypeArg` holes.
#[test]
fn holes_heavy_stress_large_zfns_and_nested_zstructs_exact() {
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_stress.rs");
    fs::write(&file, HEAVY_STRESS_FIXTURE).expect("write heavy stress fixture");
    let args = env.compile_args("proc_holes_stress", &file, false);

    let views: BTreeMap<String, HoleInfoView> =
        du_t3_driver::run_with_program(&args, |tcx, prog| {
            let mut out = BTreeMap::new();
            for &hid in &prog.local_holes {
                let hole = &prog.holes[&hid];
                let key = format!(
                    "{}::{}",
                    tcx.def_path_str(prog.zfn_display_def_id(hole.owner_fn)),
                    hole.name
                );
                let view = hole.to_view(tcx, prog);

                match key.as_str() {
                    "ShapeEqHoles::empty_eq" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::MatchArm(_)));
                        assert!(matches!(hole.site, Some(HoleSite::MatchArm { .. })));
                    }
                    "ShapeEqHoles::head_a" | "ShapeEqHoles::tail_b" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::MatchArm(_)));
                        assert!(
                            hole.goal
                                .indirect
                                .iter()
                                .any(|i| matches!(i, IndirectObligation::Call { .. })),
                            "expected Call indirect obligation on {key}: {view:#?}"
                        );
                    }
                    "Instr::OpCountHoles::nop_cost" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::MatchArm(_)));
                    }
                    "Instr::OpCountHoles::left_instr" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::Block(_)));
                        assert!(matches!(hole.site, Some(HoleSite::LetRhs { .. })));
                    }
                    "Instr::OpCountHoles::right_cost" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::Block(_)));
                        assert!(matches!(hole.site, Some(HoleSite::BlockTail { .. })));
                    }
                    "VecZipHoles::nil_zip" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::MatchArm(_)));
                    }
                    "VecZipHoles::pair_fst" | "VecZipHoles::head_vec" => {
                        assert!(matches!(
                            hole.enclosing,
                            HoleEnclosingExpr::StructCarrier(_)
                        ));
                        assert!(matches!(hole.site, Some(HoleSite::StructField { .. })));
                    }
                    "VecZipHoles::tail_lhs" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::MatchArm(_)));
                    }
                    "BuildNestedConfigs::nested_tag" | "BuildNestedConfigs::cfg_n" => {
                        assert!(matches!(
                            hole.enclosing,
                            HoleEnclosingExpr::StructCarrier(_)
                        ));
                        assert!(matches!(hole.site, Some(HoleSite::StructField { .. })));
                    }
                    "BuildPipelineTarg::pipe_mode" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::ZfnApp(_)));
                        assert!(matches!(
                            hole.site,
                            Some(HoleSite::StructTypeArg { arg_index: 0, .. })
                        ));
                    }
                    other => panic!("unexpected stress hole `{other}`"),
                }
                out.insert(key, view);
            }
            out
        })
        .expect("run_with_program returned None");

    let keys: Vec<&str> = views.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec![
            "BuildNestedConfigs::cfg_n",
            "BuildNestedConfigs::nested_tag",
            "BuildPipelineTarg::pipe_mode",
            "Instr::OpCountHoles::left_instr",
            "Instr::OpCountHoles::nop_cost",
            "Instr::OpCountHoles::right_cost",
            "ShapeEqHoles::empty_eq",
            "ShapeEqHoles::head_a",
            "ShapeEqHoles::tail_b",
            "VecZipHoles::head_vec",
            "VecZipHoles::nil_zip",
            "VecZipHoles::pair_fst",
            "VecZipHoles::tail_lhs",
        ]
    );

    let tbool = "du_t3::std::TBool::Value";
    let tnat = "du_t3::std::TNat::Value";
    let tlist_nat = "du_t3::std::TList::Value<du_t3::std::TNat::AsType>";

    assert_eq!(
        views["ShapeEqHoles::empty_eq"].goal,
        GoalView {
            direct: vec![tbool.into()],
            indirect: vec![],
        }
    );
    assert_eq!(views["ShapeEqHoles::head_a"].goal.direct, vec![tnat]);
    assert_eq!(
        views["ShapeEqHoles::head_a"].suggestions.in_scope,
        vec!["HeadA", "HeadB"]
    );
    assert_eq!(views["ShapeEqHoles::tail_b"].goal.direct, vec![tlist_nat]);
    assert_eq!(
        views["ShapeEqHoles::tail_b"].suggestions.in_scope,
        vec!["TailA", "TailB"]
    );

    assert_eq!(
        views["Instr::OpCountHoles::nop_cost"].goal,
        GoalView {
            direct: vec![tnat.into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        views["Instr::OpCountHoles::nop_cost"].suggestions.in_scope,
        vec!["D"]
    );
    assert_eq!(
        views["Instr::OpCountHoles::left_instr"].goal.direct,
        vec!["Instr::Value".to_string()]
    );
    assert_eq!(
        views["Instr::OpCountHoles::left_instr"].suggestions.in_scope,
        vec!["A", "B"]
    );
    assert_eq!(
        views["Instr::OpCountHoles::right_cost"].goal.direct,
        vec![tnat.to_string()]
    );

    assert_eq!(
        views["VecZipHoles::nil_zip"].goal,
        GoalView {
            direct: vec![
                "du_t3::std::TVec::Value<du_t3::std::TPair::AsType<T1, T2>, N = du_t3::std::TNat::Zero>"
                    .into(),
            ],
            indirect: vec![],
        }
    );
    assert_eq!(
        views["VecZipHoles::nil_zip"].suggestions.constructors,
        vec!["du_t3::std::TVec::VNil<?t>"],
        "GADT index `N = TNat::Zero` should filter out `VCons`"
    );

    assert_eq!(
        views["VecZipHoles::pair_fst"].goal,
        GoalView {
            direct: vec!["du_t3::OfType<T1>".into()],
            indirect: vec![],
        }
    );
    assert_eq!(views["VecZipHoles::pair_fst"].suggestions.in_scope, vec!["H1"]);

    assert_eq!(
        views["VecZipHoles::head_vec"].goal.direct,
        vec![
            "du_t3::std::TVec::Value<T2, N = du_t3::std::TNat::Succ<T1s::N>>".to_string(),
        ]
    );
    assert_eq!(views["VecZipHoles::head_vec"].suggestions.in_scope, vec!["V2"]);

    assert_eq!(
        views["VecZipHoles::tail_lhs"].goal.direct,
        vec!["du_t3::std::TVec::Value<T1>".to_string()]
    );
    assert_eq!(views["VecZipHoles::tail_lhs"].suggestions.in_scope, vec!["T1s"]);

    assert_eq!(
        views["BuildNestedConfigs::nested_tag"].goal,
        GoalView {
            direct: vec!["Mode::Value".into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        views["BuildNestedConfigs::nested_tag"].suggestions.in_scope,
        vec!["M"]
    );
    assert_eq!(
        views["BuildNestedConfigs::nested_tag"].suggestions.constructors,
        vec!["Mode::Fast", "Mode::Safe"]
    );

    assert_eq!(views["BuildNestedConfigs::cfg_n"].goal.direct, vec![tnat]);
    assert_eq!(
        views["BuildNestedConfigs::cfg_n"].suggestions.in_scope,
        vec!["N"]
    );

    assert_eq!(
        views["BuildPipelineTarg::pipe_mode"].goal.direct,
        vec!["Mode::Value".to_string()]
    );
    assert_eq!(
        views["BuildPipelineTarg::pipe_mode"].suggestions.in_scope,
        vec!["M"]
    );
}

/// Phase 2A on the 13-hole stress fixture emits strictly 13 `DiagKind::TypedHole`
/// diagnostics and preempts every downstream solver cascade.
#[test]
fn holes_heavy_stress_phase2_zero_cascade() {
    use du_t3_driver::diag::DiagKind;

    let env = Env::new();
    let file = env.out_dir.join("proc_holes_stress_p2.rs");
    fs::write(&file, HEAVY_STRESS_FIXTURE).expect("write heavy stress p2 fixture");
    let args = env.compile_args("proc_holes_stress_p2", &file, false);

    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "unfinished stress fixture must fail compilation");
    assert_eq!(
        diags.len(),
        13,
        "expected exact 13 TypedHole diagnostics, got: {diags:#?}"
    );
    assert!(
        diags.iter().all(|d| d.kind == DiagKind::TypedHole),
        "expected strictly TypedHole diagnostics: {diags:#?}"
    );
}

/// M7: `contains_hole` ignores Rust's `?` try-operator inside runtime `fn`
/// bodies of nested inline struct literals (so capture minimization drops
/// unused ambient params) while still descending into nested inline struct
/// literals' `type` fields so holes inside them keep the full ambient scope.
#[test]
fn holes_m7_capture_minimization_vs_nested_runtime_try() {
    let src = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum Mode { Fast, Safe }

    zstruct Leaf {
        type Tag: Mode::Value;
        fn try_it(x: Option<usize>) -> Option<usize>;
    }

    zstruct Outer {
        type Child: Leaf::Value;
    }

    /// No DTT hole anywhere — only Rust's `?` inside a nested inline struct `fn`.
    /// Capture minimization must drop `Unused` from `_struct_0::Carrier`.
    zfn NoHoleWithTry<Unused: TNat::Value, M: Mode::Value>: Outer::Value {
        Outer::Value {
            type Child = Leaf::Value {
                type Tag = M;
                fn try_it(x: Option<usize>) -> Option<usize> {
                    let v = x?;
                    Some(v)
                }
            };
        }
    }

    /// Hole inside a nested inline struct literal's `type` field — outer
    /// `_struct_0` MUST retain `Unused` so `?nested_hole` sees it in context.
    zfn NestedHolePreservesScope<Unused: TNat::Value, M: Mode::Value>: Outer::Value {
        Outer::Value {
            type Child = Leaf::Value {
                type Tag = ?nested_hole;
                fn try_it(x: Option<usize>) -> Option<usize> {
                    let v = x?;
                    Some(v)
                }
            };
        }
    }
}
"#;

    let env = Env::new();
    let file = env.out_dir.join("proc_holes_m7.rs");
    fs::write(&file, src).expect("write m7 fixture");
    let args = env.compile_args("proc_holes_m7", &file, false);

    let (no_hole_caps, hole_ctx_names): (Vec<String>, Vec<String>) =
        du_t3_driver::run_with_program(&args, |tcx, prog| {
            let no_hole_zfn = prog
                .local_zfns
                .iter()
                .copied()
                .find(|&zid| tcx.item_name(prog.zfn_display_def_id(zid)).as_str() == "NoHoleWithTry")
                .expect("NoHoleWithTry");
            let sl_id = *prog.zfns[&no_hole_zfn]
                .struct_lits
                .first()
                .expect("NoHoleWithTry struct lit");
            let sl = &prog.struct_lits[&sl_id];
            let caps: Vec<String> = sl
                .carrier_args
                .iter()
                .filter_map(|a| a.as_type())
                .map(|t| t.to_string())
                .collect();

            let hid = *prog.local_holes.first().expect("nested_hole");
            let view = prog.holes[&hid].to_view(tcx, prog);
            let ctx_names: Vec<String> = view.context.into_iter().map(|c| c.name).collect();
            (caps, ctx_names)
        })
        .expect("run_with_program returned None");

    assert_eq!(
        no_hole_caps,
        vec!["M"],
        "runtime `?` inside nested `fn` body must not disable capture minimization"
    );
    assert_eq!(
        hole_ctx_names,
        vec!["Unused", "M"],
        "hole inside nested inline struct literal `type` field must preserve outer ambient scope"
    );
}
