//! Named typed holes (`?name`): deep-embedded `'tcx` `Program::holes`
//! (`HoleInfo<'tcx>`, `HoleEnclosingExpr`, `HoleSite`, `DirectObligation`,
//! `IndirectObligation`, `HoleSuggestions`), surface `HoleInfoView` projection,
//! meet-semilattice maximal-element reduction, and Phase 2A `DiagKind::TypedHole`.

use std::collections::BTreeMap;
use std::fs;

use du_t3_driver::diag::{
    DiagKind, DttDiagnostic, GoalView, HoleContextEntry, HoleInfoView, Severity,
};
use du_t3_driver::holes::{DirectObligation, HoleBinding, HoleSite, IndirectObligation};
use du_t3_driver::program::{
    ExprKind, HoleEnclosingExpr, ModuleRef, ZfnTarget, classify_expr_kind,
};

use crate::common::Env;

/// Fixture exercising `?name` across all 6 syntactic positions plus reusing `?rhs`
/// across two separate `zfn`s in the same `program!` block.
const ALL_HOLE_POSITIONS_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat, TPair};

du_t3::program! {
    use zfn TNat::Add as _;

    /// 1. Direct `zfn` body hole (`?rhs`).
    zfn DirectHole<N: TNat::Value>: TNat::Value {
        ?rhs
    }

    /// 6. Reusing `?rhs` in a separate `zfn` in the same `program!` block.
    zfn SecondDirectHole<B: TBool::Value>: TBool::Value {
        ?rhs
    }

    /// 2. Match arm RHS holes (`?base` and `?step`).
    zfn MatchHoles<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::Value> => ?step,
        }
    }

    /// 3. Compute-block `let` RHS (`?first`) and block tail (`?tail`).
    zfn BlockHoles<N: TNat::Value>: TNat::Value {
        {
            let First: TNat::Value = ?first;
            ?tail
        }
    }

    /// 4. Inline struct literal field hole (`?fst`).
    zfn StructLitHole<U: Unit::Value>: TPair::Value<TNat::AsType, TBool::AsType> {
        TPair::Value<TNat::AsType, TBool::AsType> {
            type Fst = ?fst;
            type Snd = TBool::True;
        }
    }

    /// 5a. Nested call argument hole (`TNat::Add<?lhs, B>`).
    zfn CallArgHole<B: TNat::Value>: TNat::Value {
        TNat::Add<?lhs, B>
    }

    /// 5b. Nested constructor argument hole (`TNat::Succ<?inner>`).
    zfn CtorArgHole<N: TNat::Value>: TNat::Value {
        TNat::Succ<?inner>
    }
}
"#;

/// Exact Phase 1 inspection of `Program::holes`, `HoleExpr::enclosing`,
/// `Program::holes_by_name`, `ModuleRef::Hole`, and `ZfnDef::holes`.
#[test]
fn holes_program_ir_and_expr_kind_exact() {
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_ir.rs");
    fs::write(&file, ALL_HOLE_POSITIONS_FIXTURE).expect("write holes fixture");
    let args = env.compile_args("proc_holes_ir", &file, false);

    let report = du_t3_driver::run_with_program(&args, |tcx, prog| {
        let mut collected: Vec<(String, String, &'static str)> = Vec::new();
        for &hid in &prog.local_holes {
            let hole = &prog.holes[&hid];
            assert!(matches!(prog.module(hid.0), Some(ModuleRef::Hole(h)) if h.id == hid));
            let owner_zfn = &prog.zfns[&hole.owner_fn];
            assert!(
                owner_zfn.holes.contains(&hid),
                "owner zfn `{}` missing hole `{}`",
                owner_zfn.name,
                hole.name
            );

            let entry = &prog.exprs[&hole.hole_struct];
            let ExprKind::Hole(ref h_expr) = entry.kind else {
                panic!("expected ExprKind::Hole for `{}`", hole.name);
            };
            assert_eq!(h_expr.name, hole.name);
            assert_eq!(h_expr.def_id, hole.hole_struct);
            assert_eq!(h_expr.owner.target, ZfnTarget::Standalone(hole.owner_fn));
            assert_eq!(*h_expr.enclosing, hole.enclosing);

            let param_env = tcx.param_env(hole.hole_struct);
            let hole_ty = tcx
                .type_of(hole.hole_struct)
                .instantiate_identity()
                .skip_normalization();
            let classified = classify_expr_kind(tcx, &prog.kernel, param_env, hole_ty)
                .expect("classify_expr_kind on Hole");
            let ExprKind::Hole(classified_h) = classified else {
                panic!("classify_expr_kind did not return ExprKind::Hole");
            };
            assert_eq!(classified_h.name, hole.name);
            assert_eq!(
                classified_h.owner.target,
                ZfnTarget::Standalone(hole.owner_fn)
            );

            let enc_tag = match &hole.enclosing {
                HoleEnclosingExpr::ZfnApp(_) => "ZfnApp",
                HoleEnclosingExpr::MatchArm(_) => "MatchArm",
                HoleEnclosingExpr::PiMotiveStep(_) => "PiMotiveStep",
                HoleEnclosingExpr::Matcher(_) => "Matcher",
                HoleEnclosingExpr::BRecStepImpl(_) => "BRecStepImpl",
                HoleEnclosingExpr::Block(_) => "Block",
                HoleEnclosingExpr::Match(_) => "Match",
                HoleEnclosingExpr::StructCarrier(_) => "StructCarrier",
            };
            collected.push((
                tcx.def_path_str(prog.zfn_display_def_id(hole.owner_fn)),
                hole.name.as_str().to_string(),
                enc_tag,
            ));
        }
        collected.sort();

        let by_name: BTreeMap<String, Vec<String>> = prog
            .holes_by_name
            .iter()
            .map(|(name, ids)| {
                let mut owners: Vec<String> = ids
                    .iter()
                    .map(|id| tcx.def_path_str(prog.zfn_display_def_id(prog.holes[id].owner_fn)))
                    .collect();
                owners.sort();
                (name.clone(), owners)
            })
            .collect();

        (collected, by_name)
    })
    .expect("run_with_program returned None");

    let (collected, by_name) = report;
    assert_eq!(
        collected,
        vec![
            ("BlockHoles".into(), "first".into(), "Block"),
            ("BlockHoles".into(), "tail".into(), "Block"),
            ("CallArgHole".into(), "lhs".into(), "ZfnApp"),
            ("CtorArgHole".into(), "inner".into(), "ZfnApp"),
            ("DirectHole".into(), "rhs".into(), "ZfnApp"),
            ("MatchHoles".into(), "base".into(), "MatchArm"),
            ("MatchHoles".into(), "step".into(), "MatchArm"),
            ("SecondDirectHole".into(), "rhs".into(), "ZfnApp"),
            ("StructLitHole".into(), "fst".into(), "StructCarrier"),
        ]
    );

    let mut expected_by_name: BTreeMap<String, Vec<String>> = BTreeMap::new();
    expected_by_name.insert("base".into(), vec!["MatchHoles".into()]);
    expected_by_name.insert("first".into(), vec!["BlockHoles".into()]);
    expected_by_name.insert("fst".into(), vec!["StructLitHole".into()]);
    expected_by_name.insert("inner".into(), vec!["CtorArgHole".into()]);
    expected_by_name.insert("lhs".into(), vec!["CallArgHole".into()]);
    expected_by_name.insert(
        "rhs".into(),
        vec!["DirectHole".into(), "SecondDirectHole".into()],
    );
    expected_by_name.insert("step".into(), vec!["MatchHoles".into()]);
    expected_by_name.insert("tail".into(), vec!["BlockHoles".into()]);
    assert_eq!(by_name, expected_by_name);
}

/// Exact Phase 2A `DiagKind::TypedHole` assertions across all 6 syntactic
/// positions and cross-function `?rhs` reuse.
#[test]
fn holes_phase2_diagnostics_exact() {
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_phase2.rs");
    fs::write(&file, ALL_HOLE_POSITIONS_FIXTURE).expect("write holes phase2 fixture");
    let args = env.compile_args("proc_holes_phase2", &file, false);

    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "unfinished program with holes must fail compilation");

    assert!(
        diags.iter().all(|d| d.kind == DiagKind::TypedHole),
        "expected only TypedHole diagnostics (no secondary cascade): {diags:#?}"
    );
    assert_eq!(diags.len(), 9, "expected exact 9 typed hole diagnostics");

    let by_key: BTreeMap<String, &DttDiagnostic> = diags
        .iter()
        .map(|d| {
            assert_eq!(d.severity, Severity::Error);
            let after_q = d
                .message
                .split("typed hole `?")
                .nth(1)
                .expect("hole name in message");
            let hole_name = after_q.split('`').next().expect("hole name end");
            let after_in = d.message.split("` in `").nth(1).expect("owner in message");
            let owner = after_in.split('`').next().expect("owner end");
            (format!("{owner}::{hole_name}"), d)
        })
        .collect();

    assert_eq!(
        by_key["DirectHole::rhs"].expected.as_deref(),
        Some("du_t3::std::TNat::Value")
    );
    assert_eq!(
        by_key["DirectHole::rhs"].notes,
        vec![
            "in scope: `N: du_t3::std::TNat::Value`",
            "matching in scope: N",
        ]
    );

    assert_eq!(
        by_key["SecondDirectHole::rhs"].expected.as_deref(),
        Some("du_t3::std::TBool::Value")
    );
    assert_eq!(
        by_key["SecondDirectHole::rhs"].notes,
        vec![
            "in scope: `B: du_t3::std::TBool::Value`",
            "matching in scope: B",
        ]
    );

    assert_eq!(
        by_key["MatchHoles::step"].expected.as_deref(),
        Some("du_t3::std::TNat::Value")
    );
    assert_eq!(
        by_key["MatchHoles::step"].notes,
        vec![
            "in scope: `B: du_t3::std::TNat::Canonical`",
            "in scope: `P: du_t3::std::TNat::Canonical`",
            "matching in scope: B, P",
        ]
    );

    assert_eq!(
        by_key["BlockHoles::tail"].expected.as_deref(),
        Some("du_t3::std::TNat::Value")
    );

    assert_eq!(
        by_key["CallArgHole::lhs"].expected.as_deref(),
        Some("du_t3::std::TNat::Value")
    );

    assert_eq!(
        by_key["CtorArgHole::inner"].expected.as_deref(),
        Some("du_t3::std::TNat::Value")
    );
    assert_eq!(
        by_key["CtorArgHole::inner"].notes,
        vec![
            "in scope: `N: du_t3::std::TNat::Value`",
            "matching in scope: N",
        ]
    );

    let line_of = |needle: &str| {
        ALL_HOLE_POSITIONS_FIXTURE
            .lines()
            .position(|l| l.contains(needle))
            .expect("needle line")
            + 1
    };
    assert_eq!(
        by_key["CallArgHole::lhs"].span.as_ref().map(|s| s.line),
        Some(line_of("        TNat::Add<?lhs, B>"))
    );
    assert_eq!(
        by_key["CtorArgHole::inner"].span.as_ref().map(|s| s.line),
        Some(line_of("        TNat::Succ<?inner>"))
    );
}

/// Exact 5-hole `Mul` fixture testing backwards `direct` + `indirect` inference,
/// `HoleEnclosingExpr` across `MatchArm` / `Matcher` / `Block`, deep-embedded
/// `HoleInfo<'tcx>` predicates, and projected `HoleInfoView` values.
#[test]
fn holes_mul_five_positions_direct_and_indirect_exact() {
    const MUL_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add as _;

    zfn Mul<N: TNat::Value, M: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => ?do_zero,
            TNat::Succ<NPrev: TNat::Value> => match ?the_other_arg as TNat::Value {
                TNat::Zero => TNat::Zero,
                TNat::Succ<MPrev: TNat::Value> => {
                    let NpPlusMp: TNat::Value = TNat::Add<?add_arg, MPrev>;
                    let NpMulMp: TNat::Value = Mul<NPrev, ?mul_arg>;
                    let Intermediate: TNat::Value = TNat::Add<NpPlusMp, NpMulMp>;
                    TNat::Succ<?intermediate>
                }
            }
        }
    }
}
"#;
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_mul.rs");
    fs::write(&file, MUL_FIXTURE).expect("write mul fixture");
    let args = env.compile_args("proc_holes_mul", &file, false);

    let views: BTreeMap<String, HoleInfoView> =
        du_t3_driver::run_with_program(&args, |tcx, prog| {
            let mut out = BTreeMap::new();
            for &hid in &prog.local_holes {
                let hole = &prog.holes[&hid];
                match hole.name.as_str() {
                    "do_zero" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::PiMotiveStep(_)));
                        assert!(matches!(hole.site, Some(HoleSite::MatchArm { .. })));
                        assert_eq!(hole.goal.direct.len(), 1);
                        assert!(matches!(
                            &hole.goal.direct[0],
                            DirectObligation::Trait { domain: Some(_), .. }
                        ));
                        assert!(hole.goal.indirect.is_empty());
                    }
                    "the_other_arg" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::Matcher(_)));
                        assert!(matches!(hole.site, Some(HoleSite::MatchScrutinee { .. })));
                        assert_eq!(hole.goal.direct.len(), 1);
                        assert!(hole.goal.indirect.is_empty());
                    }
                    "add_arg" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::Block(_)));
                        assert!(matches!(hole.site, Some(HoleSite::LetRhs { .. })));
                        assert_eq!(hole.goal.direct.len(), 1);
                        assert!(!hole.goal.indirect.is_empty());
                        assert!(matches!(
                            &hole.goal.indirect[0],
                            IndirectObligation::Call { .. }
                        ));
                    }
                    "mul_arg" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::Block(_)));
                        assert!(matches!(hole.site, Some(HoleSite::LetRhs { .. })));
                        assert_eq!(hole.goal.direct.len(), 1);
                        assert!(!hole.goal.indirect.is_empty());
                    }
                    "intermediate" => {
                        assert!(matches!(hole.enclosing, HoleEnclosingExpr::Block(_)));
                        assert!(matches!(hole.site, Some(HoleSite::BlockTail { .. })));
                        assert_eq!(hole.goal.direct.len(), 1);
                        assert!(hole.goal.indirect.is_empty());
                    }
                    other => panic!("unexpected hole `{other}`"),
                }
                out.insert(hole.name.as_str().to_string(), hole.to_view(tcx, prog));
            }
            out
        })
        .expect("run_with_program returned None");

    let keys: Vec<&str> = views.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        vec!["add_arg", "do_zero", "intermediate", "mul_arg", "the_other_arg"]
    );

    let nat = "du_t3::std::TNat::Value";
    assert_eq!(
        views["do_zero"].goal,
        GoalView {
            direct: vec![nat.into()],
            indirect: vec![],
        }
    );
    assert_eq!(views["do_zero"].suggestions.in_scope, vec!["M"]);

    assert_eq!(
        views["the_other_arg"].goal,
        GoalView {
            direct: vec![nat.into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        views["the_other_arg"].site.as_ref().map(|s| s.kind.as_str()),
        Some("match_scrutinee")
    );
    assert_eq!(views["the_other_arg"].suggestions.in_scope, vec!["NPrev", "M"]);

    assert_eq!(
        views["intermediate"].goal,
        GoalView {
            direct: vec![nat.into()],
            indirect: vec![],
        }
    );
    assert!(
        views["intermediate"]
            .suggestions
            .constructors
            .contains(&"du_t3::std::TNat::Zero".to_string())
    );
}

/// Verifies:
/// 1. Meet-semilattice reduction keeps incomparable bounds (`TNat::Value` +
///    `MyUserspaceTrait`) while dropping weaker supertraits (`OfType<TNat::AsType>`).
/// 2. Lifetime-parameterized holes (`'a: 'b`) preserve typed outlives bounds
///    and render `'a` / `'b` with leading `'`.
/// 3. Associated `impl Dom { zfn ... }` holes render `Self` (never `__Self`).
#[test]
fn holes_meet_semilattice_lifetimes_and_self_exact() {
    const LATTICE_AND_LIFETIMES_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat};

pub trait MyUserspaceTrait {}
impl MyUserspaceTrait for TNat::Zero {}
impl<N: TNat::Value> MyUserspaceTrait for TNat::Succ<N> {}
impl MyUserspaceTrait for TBool::True {}
impl MyUserspaceTrait for TBool::False {}

du_t3::program! {
    zstruct LatticeRec {
        type Both: TNat::Value + OfType<TNat::AsType> + MyUserspaceTrait;
    }

    zfn LatticeGoal<
        N: TNat::Value,
        M: TNat::Value + MyUserspaceTrait,
    >: LatticeRec::Value {
        LatticeRec::Value {
            type Both = ?both;
        }
    }

    zenum Boxed {
        Empty,
    }

    impl Boxed {
        zfn AssociatedHole<Self>: TNat::Value {
            ?assoc
        }
    }

    zfn LifetimeHole<'a: 'b, 'b, N: TNat::Value>: TNat::Value {
        ?lt
    }
}
"#;
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_lattice.rs");
    fs::write(&file, LATTICE_AND_LIFETIMES_FIXTURE).expect("write lattice fixture");
    let args = env.compile_args("proc_holes_lattice", &file, false);

    let views: BTreeMap<String, HoleInfoView> =
        du_t3_driver::run_with_program(&args, |tcx, prog| {
            let mut out = BTreeMap::new();
            for &hid in &prog.local_holes {
                let hole = &prog.holes[&hid];
                if hole.name.as_str() == "lt" {
                    let lt_a = hole.context.iter().find(|b| {
                        matches!(
                            b,
                            HoleBinding::Lifetime { name, .. }
                                if name.as_str() == "'a" || name.as_str() == "a"
                        )
                    });
                    let Some(HoleBinding::Lifetime { outlives, .. }) = lt_a else {
                        panic!("expected lifetime `'a` in lt hole context: {:#?}", hole.context);
                    };
                    assert_eq!(outlives.len(), 1, "expected `'a: 'b` outlives bound");
                }
                out.insert(hole.name.as_str().to_string(), hole.to_view(tcx, prog));
            }
            out
        })
        .expect("run_with_program returned None");

    assert_eq!(
        views["both"].goal,
        GoalView {
            direct: vec![
                "du_t3::std::TNat::Value".into(),
                "MyUserspaceTrait".into(),
            ],
            indirect: vec![],
        }
    );
    assert_eq!(views["both"].suggestions.in_scope, vec!["M"]);

    assert_eq!(
        views["assoc"].context,
        vec![HoleContextEntry {
            name: "Self".into(),
            bounds: vec!["Boxed::Value".into()],
            zenum_domain: Some("Boxed".into()),
        }]
    );

    assert_eq!(
        views["lt"].context,
        vec![
            HoleContextEntry {
                name: "'a".into(),
                bounds: vec!["'b".into()],
                zenum_domain: None,
            },
            HoleContextEntry {
                name: "'b".into(),
                bounds: vec![],
                zenum_domain: None,
            },
            HoleContextEntry {
                name: "N".into(),
                bounds: vec!["du_t3::std::TNat::Value".into()],
                zenum_domain: Some("du_t3::std::TNat".into()),
            },
        ]
    );
}
