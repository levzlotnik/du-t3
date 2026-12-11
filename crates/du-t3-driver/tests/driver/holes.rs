//! Named typed holes (`?name`): Phase 1 `Program::holes` + deep-embedded
//! `ExprKind::Hole(HoleExpr)` + Phase 2A `DiagKind::TypedHole` exact
//! structured assertions across all 6 syntactic hole sites and cross-function
//! hole-name reuse.

use std::collections::BTreeMap;
use std::fs;

use du_t3_driver::diag::{DiagKind, DttDiagnostic, Severity};
use du_t3_driver::program::{ExprKind, ModuleRef, ZfnTarget, classify_expr_kind};

use crate::common::Env;

/// Fixture exercising `?name` in all 6 syntactic positions plus reusing `?rhs`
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

    /// 2. Match arm RHS holes (`?base` and `?step`, with arm field `P` and `IH_P`).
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

/// Exact Phase 1 inspection of `Program::holes`, `Program::holes_by_name`,
/// `ModuleRef::Hole`, `ZfnDef::holes`, and deep-embedded `ExprKind::Hole(HoleExpr)`.
#[test]
fn holes_program_ir_and_expr_kind_exact() {
    let env = Env::new();
    let file = env.out_dir.join("proc_holes_ir.rs");
    fs::write(&file, ALL_HOLE_POSITIONS_FIXTURE).expect("write holes fixture");
    let args = env.compile_args("proc_holes_ir", &file, false);

    let report = du_t3_driver::run_with_program(&args, |tcx, prog| {
        let mut collected: Vec<(String, String, String)> = Vec::new();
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

            collected.push((
                tcx.def_path_str(hole.owner_fn.0),
                hole.name.as_str().to_string(),
                tcx.item_name(hole.hole_struct).as_str().to_string(),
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
            ("BlockHoles".into(), "first".into(), "Hole".into()),
            ("BlockHoles".into(), "tail".into(), "Hole".into()),
            ("CallArgHole".into(), "lhs".into(), "Hole".into()),
            ("CtorArgHole".into(), "inner".into(), "Hole".into()),
            ("DirectHole".into(), "rhs".into(), "Hole".into()),
            ("MatchHoles".into(), "base".into(), "Hole".into()),
            ("MatchHoles".into(), "step".into(), "Hole".into()),
            ("SecondDirectHole".into(), "rhs".into(), "Hole".into()),
            ("StructLitHole".into(), "fst".into(), "Hole".into()),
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
        vec!["in scope: `N: du_t3::du_t3_std::TNat::AsTrait`"]
    );

    assert_eq!(
        by_key["SecondDirectHole::rhs"].expected.as_deref(),
        Some("du_t3::du_t3_std::TBool::AsTrait")
    );
    assert_eq!(
        by_key["SecondDirectHole::rhs"].notes,
        vec!["in scope: `B: du_t3::du_t3_std::TBool::AsTrait`"]
    );

    assert_eq!(
        by_key["MatchHoles::base"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["MatchHoles::base"].notes,
        vec!["in scope: `B: du_t3::du_t3_std::TNat::AsTrait`"]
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
            "in scope: `IH_P: du_t3::TypeCheck<MatchHoles::_match_0::MatchAsType>`",
        ]
    );

    assert_eq!(
        by_key["BlockHoles::first"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["BlockHoles::first"].notes,
        vec!["in scope: `N: du_t3::du_t3_std::TNat::AsTrait`"]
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
        ]
    );

    assert_eq!(
        by_key["StructLitHole::fst"].expected.as_deref(),
        Some("du_t3::TypeCheck<du_t3::du_t3_std::TNat::AsType>")
    );
    assert_eq!(
        by_key["StructLitHole::fst"].notes,
        vec!["in scope: `U: du_t3::Unit::AsTrait`"]
    );

    assert_eq!(
        by_key["CallArgHole::lhs"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["CallArgHole::lhs"].notes,
        vec!["in scope: `B: du_t3::du_t3_std::TNat::AsTrait`"]
    );

    assert_eq!(
        by_key["CtorArgHole::inner"].expected.as_deref(),
        Some("du_t3::du_t3_std::TNat::AsTrait")
    );
    assert_eq!(
        by_key["CtorArgHole::inner"].notes,
        vec!["in scope: `N: du_t3::du_t3_std::TNat::AsTrait`"]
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
