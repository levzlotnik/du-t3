//! Named typed holes (`?name`): deep-embedded `'tcx` `Program::holes`
//! (`HoleInfo<'tcx>`, `HoleEnclosingExpr`, `HoleSite`, `DirectObligation`,
//! `IndirectObligation`, `HoleSuggestions`), surface `HoleInfoView` projection,
//! meet-semilattice maximal-element reduction, and Phase 2A `DiagKind::TypedHole`.

use std::collections::BTreeMap;
use std::fs;

use du_t3_driver::diag::{DiagKind, DttDiagnostic, GoalView, HoleContextEntry, HoleInfoView, Severity};
use du_t3_driver::holes::{
    DirectObligation, HoleBinding, HoleSite, IndirectObligation,
};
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
    /// 1. Direct `zfn` body hole (`?rhs`).
    zfn DirectHole<N: TNat::AsTrait>: TNat::AsTrait {
        ?rhs
    }

    /// 6. Reusing `?rhs` in a separate `zfn` in the same `program!` block.
    zfn SecondDirectHole<B: TBool::AsTrait>: TBool::AsTrait {
        ?rhs
    }

    /// 2. Match arm RHS holes (`?base` and `?step`).
    zfn MatchHoles<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::AsTrait> => ?step,
        }
    }

    /// 3. Compute-block `let` RHS (`?first`) and block tail (`?tail`).
    zfn BlockHoles<N: TNat::AsTrait>: TNat::AsTrait {
        {
            let First: TNat::AsTrait = ?first;
            ?tail
        }
    }

    /// 4. Inline struct literal field hole (`?fst`).
    zfn StructLitHole<U: Unit::AsTrait>: TPair::AsTrait<TNat::AsType, TBool::AsType> {
        TPair::AsTrait<TNat::AsType, TBool::AsType> {
            type Fst = ?fst;
            type Snd = TBool::True;
        }
    }

    /// 5a. Nested call argument hole (`TNat::Add::Call<?lhs, B>`).
    zfn CallArgHole<B: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<?lhs, B>
    }

    /// 5b. Nested constructor argument hole (`TNat::Succ<?inner>`).
    zfn CtorArgHole<N: TNat::AsTrait>: TNat::AsTrait {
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
                HoleEnclosingExpr::Matcher(_) => "Matcher",
                HoleEnclosingExpr::Block(_) => "Block",
                HoleEnclosingExpr::StructCarrier(_) => "StructCarrier",
            };
            collected.push((
                tcx.def_path_str(hole.owner_fn.0),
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
                    .map(|id| tcx.def_path_str(prog.holes[id].owner_fn.0))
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
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["DirectHole::rhs"].notes,
        vec![
            "in scope: `N: du_t3::du_t3_std::TNat::AsTrait`",
            "matching in scope: N",
        ]
    );

    assert_eq!(
        by_key["SecondDirectHole::rhs"].expected.as_deref(),
        Some("du_t3::du_t3_std::TBool::AsTrait")
    );
    assert_eq!(
        by_key["SecondDirectHole::rhs"].notes,
        vec![
            "in scope: `B: du_t3::du_t3_std::TBool::AsTrait`",
            "matching in scope: B",
        ]
    );

    assert_eq!(
        by_key["MatchHoles::step"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["MatchHoles::step"].notes,
        vec![
            "in scope: `B: du_t3::du_t3_std::TNat::AsTrait`",
            "in scope: `P: du_t3::du_t3_std::TNat::AsTrait`",
            "matching in scope: B, P",
        ]
    );

    assert_eq!(
        by_key["BlockHoles::tail"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["BlockHoles::tail"].notes,
        vec![
            "in scope: `N: du_t3::du_t3_std::TNat::AsTrait`",
            "in scope: `First: du_t3::du_t3_std::TNat::AsTrait`",
            "matching in scope: N, First",
        ]
    );

    assert_eq!(
        by_key["CallArgHole::lhs"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["CallArgHole::lhs"].notes,
        vec![
            "additional obligation: `(): du_t3::du_t3_std::TNat::Add::CanCall<?lhs, B>`",
            "in scope: `B: du_t3::du_t3_std::TNat::AsTrait`",
            "matching in scope: B",
        ]
    );

    assert_eq!(
        by_key["CtorArgHole::inner"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["CtorArgHole::inner"].notes,
        vec![
            "in scope: `N: du_t3::du_t3_std::TNat::AsTrait`",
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
        Some(line_of("        TNat::Add::Call<?lhs, B>"))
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
    zfn Mul<N: TNat::AsTrait, M: TNat::AsTrait>: TNat::AsTrait {
        match N {
            TNat::Zero => ?do_zero,
            TNat::Succ<NPrev: TNat::AsTrait> => match ?the_other_arg as TNat::AsTrait {
                TNat::Zero => TNat::Zero,
                TNat::Succ<MPrev: TNat::AsTrait> => {
                    let NpPlusMp: TNat::AsTrait = TNat::Add::Call<?add_arg, MPrev>;
                    let NpMulMp: TNat::AsTrait = Mul::Call<NPrev, ?mul_arg>;
                    let Intermediate: TNat::AsTrait = TNat::Add::Call<NpPlusMp, NpMulMp>;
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

    let views: BTreeMap<String, HoleInfoView> = du_t3_driver::run_with_program(&args, |tcx, prog| {
        let mut out = BTreeMap::new();
        for &hid in &prog.local_holes {
            let hole = &prog.holes[&hid];
            match hole.name.as_str() {
                "do_zero" => {
                    assert!(matches!(hole.enclosing, HoleEnclosingExpr::MatchArm(_)));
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
                    assert_eq!(hole.goal.indirect.len(), 1);
                    assert!(matches!(
                        &hole.goal.indirect[0],
                        IndirectObligation::CanCall { .. }
                    ));
                }
                "mul_arg" => {
                    assert!(matches!(hole.enclosing, HoleEnclosingExpr::Block(_)));
                    assert!(matches!(hole.site, Some(HoleSite::LetRhs { .. })));
                    assert_eq!(hole.goal.direct.len(), 1);
                    let view = hole.to_view(tcx, prog);
                    assert_eq!(
                        hole.goal.indirect.len(),
                        1,
                        "unexpected mul_arg indirect obligations: {:#?}",
                        view.goal.indirect
                    );
                    assert!(matches!(
                        &hole.goal.indirect[0],
                        IndirectObligation::CanCall { .. }
                    ));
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

    let nat = "du_t3::du_t3_std::TNat::AsTrait";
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
    assert_eq!(views["the_other_arg"].suggestions.in_scope, vec!["M", "NPrev"]);

    assert_eq!(
        views["add_arg"].goal,
        GoalView {
            direct: vec![nat.into()],
            indirect: vec!["(): du_t3::du_t3_std::TNat::Add::CanCall<?add_arg, MPrev>".into()],
        }
    );
    assert_eq!(
        views["add_arg"].suggestions.in_scope,
        vec!["M", "NPrev", "MPrev"]
    );

    assert_eq!(
        views["mul_arg"].goal,
        GoalView {
            direct: vec![nat.into()],
            indirect: vec!["(): Mul::CanCall<NPrev, ?mul_arg>".into()],
        }
    );
    assert_eq!(
        views["mul_arg"].suggestions.in_scope,
        vec!["M", "NPrev", "MPrev", "NpPlusMp"]
    );

    assert_eq!(
        views["intermediate"].goal,
        GoalView {
            direct: vec![nat.into()],
            indirect: vec![],
        }
    );
    assert_eq!(
        views["intermediate"].suggestions.in_scope,
        vec!["M", "NPrev", "MPrev", "NpPlusMp", "NpMulMp", "Intermediate"]
    );
    assert!(
        views["intermediate"]
            .suggestions
            .constructors
            .contains(&"du_t3::du_t3_std::TNat::Zero".to_string())
    );
}

/// Verifies:
/// 1. Meet-semilattice reduction keeps incomparable bounds (`TNat::AsTrait` +
///    `MyUserspaceTrait`) while dropping weaker supertraits (`TypeCheck<TNat::AsType>`).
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
impl<N: TNat::AsTrait> MyUserspaceTrait for TNat::Succ<N> {}
impl MyUserspaceTrait for TBool::True {}
impl MyUserspaceTrait for TBool::False {}

du_t3::program! {
    zfn LatticeGoal<
        N: TNat::AsTrait,
        M: TNat::AsTrait + MyUserspaceTrait,
    >: TNat::AsTrait + TypeCheck<TNat::AsType> + MyUserspaceTrait {
        ?both
    }

    zenum Boxed {
        Empty,
    }

    impl Boxed {
        zfn AssociatedHole<Self>: TNat::AsTrait {
            ?assoc
        }
    }

    zfn LifetimeHole<'a: 'b, 'b, N: TNat::AsTrait>: TNat::AsTrait {
        ?lt
    }
}
"#;
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_lattice.rs");
    fs::write(&file, LATTICE_AND_LIFETIMES_FIXTURE).expect("write lattice fixture");
    let args = env.compile_args("proc_holes_lattice", &file, false);

    let views: BTreeMap<String, HoleInfoView> = du_t3_driver::run_with_program(&args, |tcx, prog| {
        let mut out = BTreeMap::new();
        for &hid in &prog.local_holes {
            let hole = &prog.holes[&hid];
            if hole.name.as_str() == "lt" {
                let lt_a = hole.context.iter().find(|b| {
                    matches!(b, HoleBinding::Lifetime { name, .. } if name.as_str() == "'a" || name.as_str() == "a")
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
                "du_t3::du_t3_std::TNat::AsTrait".into(),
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
            bounds: vec!["Boxed::AsTrait".into()],
        }]
    );

    assert_eq!(
        views["lt"].context,
        vec![
            HoleContextEntry {
                name: "'a".into(),
                bounds: vec!["'b".into()],
            },
            HoleContextEntry {
                name: "'b".into(),
                bounds: vec![],
            },
            HoleContextEntry {
                name: "N".into(),
                bounds: vec!["du_t3::du_t3_std::TNat::AsTrait".into()],
            },
        ]
    );
}
