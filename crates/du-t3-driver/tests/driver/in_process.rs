//! In-process `rustc_driver` tests: structured diagnostic collection,
//! `pretty_ty` folding, M9 single-diagnostic exhaustiveness, `classify_expr_kind`
//! over all `Dtt::ExprKind` variants, Phase 2B `def_eq` checks, and
//! `WorkspaceService` isolation.

use std::fs;

use du_t3_driver::diag::{DiagKind, DttDiagnostic, Severity};

use crate::common::{
    Env, LITERAL_FOLD_FIXTURE, SCT_MUTUAL_CYCLE_FIXTURE, ZFN_APP_RENDER_FIXTURE, unique_temp_dir,
    workspace_root,
};

/// In-process structured diagnostics: repeated worker-thread `rustc_driver`
/// runs, full-field `serde` round-tripping, and end-to-end `pretty_ty` folding.
#[test]
fn in_process_diagnostics_and_pretty_printer() {
    let env = Env::new();
    let ui_dir = workspace_root().join("crates/du-t3-corpus/tests/ui");

    let args = env.compile_args(
        "proc_missing_arm_vec",
        &ui_dir.join("missing_arm_vec.rs"),
        true,
    );
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "missing_arm_vec should fail in-process");
    let missing = diags
        .iter()
        .find(|diag| diag.kind == DiagKind::MissingMatchArm)
        .unwrap_or_else(|| panic!("missing MissingMatchArm diagnostic: {diags:?}"));
    assert_eq!(missing.severity, Severity::Error);
    let span = missing
        .span
        .as_ref()
        .unwrap_or_else(|| panic!("missing arm diagnostic has no span: {missing:?}"));
    assert!(
        span.file.ends_with("missing_arm_vec.rs"),
        "unexpected span file: {span:?}"
    );
    assert!(span.line > 0 && span.col > 0, "unexpected span: {span:?}");
    let suggestion = missing
        .suggestion
        .as_ref()
        .unwrap_or_else(|| panic!("missing arm diagnostic has no suggestion: {missing:?}"));
    assert!(
        suggestion.replacement.contains("VNil"),
        "missing-arm suggestion should be paste-ready: {suggestion:?}"
    );
    assert!(
        missing
            .help
            .as_deref()
            .is_some_and(|help| help.contains("VNil")),
        "missing arm diagnostic should carry help: {missing:?}"
    );
    assert!(
        missing.notes.iter().any(|note| note == "`VNil`"),
        "missing arm diagnostic should carry its missing-name note: {missing:?}"
    );

    let json = serde_json::to_string(&diags).expect("serialize structured diagnostics");
    let round_trip: Vec<DttDiagnostic> =
        serde_json::from_str(&json).expect("deserialize structured diagnostics");
    assert_eq!(round_trip, diags, "diagnostics must round-trip through JSON");
    assert!(
        !json.contains("\"span\":null"),
        "absent spans must be omitted from the wire form: {json}"
    );

    let args = env.compile_args(
        "proc_bad_let_recursive",
        &ui_dir.join("bad_let_bound_recursive_preemption.rs"),
        true,
    );
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "bad_let_bound should fail in-process");
    let bad_let = diags
        .iter()
        .find(|diag| diag.kind == DiagKind::LetBoundMismatch)
        .unwrap_or_else(|| panic!("missing LetBoundMismatch diagnostic: {diags:?}"));
    assert!(
        bad_let
            .expected
            .as_deref()
            .is_some_and(|expected| expected.contains("Mode::")),
        "unexpected expected term: {bad_let:?}"
    );
    assert!(
        bad_let
            .found
            .as_deref()
            .is_some_and(|found| found.contains("Nat::AsType")),
        "unexpected found term: {bad_let:?}"
    );
    assert!(
        bad_let.message.contains("Double"),
        "the message must render the callee in surface syntax: {bad_let:?}"
    );
    let json = serde_json::to_string(&diags).expect("serialize expected/found diagnostics");
    let round_trip: Vec<DttDiagnostic> =
        serde_json::from_str(&json).expect("deserialize expected/found diagnostics");
    assert_eq!(
        round_trip, diags,
        "diagnostics with expected/found must round-trip through JSON"
    );

    let file = env.out_dir.join("proc_sct_mutual_cycle.rs");
    fs::write(&file, SCT_MUTUAL_CYCLE_FIXTURE).expect("write SCT fixture");
    let args = env.compile_args("proc_sct_mutual_cycle", &file, true);
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "SCT mutual cycle should fail in-process");
    let cycle = diags
        .iter()
        .find(|diag| diag.kind == DiagKind::NonTermination)
        .unwrap_or_else(|| panic!("missing NonTermination diagnostic: {diags:?}"));
    assert!(
        cycle
            .notes
            .iter()
            .any(|note| note == "cycle: Ping -> Pong -> Ping"),
        "unexpected SCT cycle notes: {cycle:?}"
    );

    let args = env.compile_args(
        "proc_nonvacuity_wrong_assert_eq",
        &ui_dir.join("nonvacuity_wrong_assert_eq.rs"),
        true,
    );
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "nonvacuity fixture should fail in-process");
    let assert_eq = diags
        .iter()
        .find(|diag| diag.kind == DiagKind::AssertEqMismatch)
        .unwrap_or_else(|| panic!("missing AssertEqMismatch diagnostic: {diags:?}"));
    let expected = assert_eq
        .expected
        .as_deref()
        .unwrap_or_else(|| panic!("AssertEq diagnostic lacks expected: {assert_eq:?}"));
    let found = assert_eq
        .found
        .as_deref()
        .unwrap_or_else(|| panic!("AssertEq diagnostic lacks found: {assert_eq:?}"));
    assert_eq!(
        expected,
        "du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Zero, du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>, du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>>, du_t3_corpus::List::Nil<du_t3_corpus::Nat::AsType>>>>",
        "unexpected expected term in Phase 2 IsDefEq diagnostic"
    );
    assert_eq!(
        found,
        "du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Zero, du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>>, du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Succ<du_t3_corpus::Nat::Zero>>>>, du_t3_corpus::List::Nil<du_t3_corpus::Nat::AsType>>>>",
        "unexpected found term in Phase 2 IsDefEq diagnostic"
    );

    let file = env.out_dir.join("proc_literal_fold.rs");
    fs::write(&file, LITERAL_FOLD_FIXTURE).expect("write literal-fold fixture");
    let args = env.compile_args("proc_literal_fold", &file, false);
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "literal-fold fixture should fail in-process");
    let expected_terms: Vec<&str> = diags
        .iter()
        .filter_map(|diag| diag.expected.as_deref())
        .collect();
    for needle in [
        "TNat::lit!(3)",
        "TList::lit![",
        "TVec::lit![",
        "TFin::lit!(1 below 3)",
    ] {
        assert!(
            expected_terms.iter().any(|term| term.contains(needle)),
            "pretty_ty did not fold `{needle}` end-to-end: {expected_terms:?}"
        );
    }

    let file = env.out_dir.join("proc_zfn_app_render.rs");
    fs::write(&file, ZFN_APP_RENDER_FIXTURE).expect("write zfn app render fixture");
    let args = env.compile_args("proc_zfn_app_render", &file, true);
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "zfn app render fixture should fail in-process");
    assert!(
        diags
            .iter()
            .any(|diag| diag.message.contains("TNat::Add<A, B>")),
        "pretty_ty must render `TNat::Add<A, B>` in exact surface order: {diags:?}"
    );
}

/// M9: a body-level expression match missing a constructor arm emits exactly
/// one `MissingMatchArm` diagnostic (never duplicated between the owning `zfn`
/// and its `_match_0` child module).
#[test]
fn body_expr_match_single_exhaustiveness_diagnostic() {
    let env = Env::new();
    let src = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    use zfn du_t3_corpus::Double;

    zfn MissingExprArm<N: Nat::Value>: Nat::Value {
        match Double<N> as Nat::Value {
            Nat::Zero => Nat::Zero,
        }
    }
}
"#;
    let file = env.out_dir.join("proc_m9_expr_match.rs");
    fs::write(&file, src).expect("write M9 fixture");
    let args = env.compile_args("proc_m9_expr_match", &file, true);
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "missing arm on body expression match must fail");
    let missing_arms: Vec<&DttDiagnostic> = diags
        .iter()
        .filter(|d| d.kind == DiagKind::MissingMatchArm)
        .collect();
    assert_eq!(
        missing_arms.len(),
        1,
        "expected exactly 1 MissingMatchArm diagnostic, got {}: {diags:?}",
        missing_arms.len()
    );
    assert!(
        missing_arms[0].message.contains("Succ"),
        "expected missing `Succ` arm: {:?}",
        missing_arms[0]
    );
}

/// H4: `classify_expr_kind` decodes all relational `Dtt::ExprKind` variants
/// via `tcx` (covering `SortBump`, `SortWrap`, `DefaultMotive`, `Below*`,
/// `BRec*`, `BelowPair*`, `Block`, `Match`, etc.).
#[test]
fn expr_kind_query_decodes_all_mltt_variants() {
    use du_t3_driver::program::{DomainTypeExpr, ExprKind, ModuleRef, ZfnTarget, classify_expr_kind};
    use rustc_hir::def_id::LOCAL_CRATE;
    use rustc_middle::ty::ParamEnv;

    let env = Env::new();
    let src = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn LocalFn<N: Nat::Value>: Nat::Value {
        Nat::Succ<N>
    }

    zfn LocalHalf<N: Nat::Value>: Nat::Value {
        match N {
            Nat::Zero => Nat::Zero,
            Nat::Succ<K: Nat::Value> => match K {
                Nat::Zero => Nat::Zero,
                Nat::Succ<J: Nat::Value> => Nat::Succ<LocalHalf<J>>,
            },
        }
    }
}

pub type PZenum = Nat::AsType;
pub type PZenumCtor = Nat::Zero;
pub type PZstruct = Pair::AsType<Nat::AsType, Nat::AsType>;
pub type PZstructData = Eval<MakeConfig<Mode::Fast>>;
pub type PZfn = __du_t3_compute_LocalFn::AsTerm;
pub type PZfnApp = LocalFn<Nat::Zero>;
pub type PMotive = du_t3_corpus::__du_t3_compute_Add::_match_0::Motive;
pub type PMatcher = du_t3_corpus::__du_t3_compute_Add::_match_0::Matcher<Nat::Zero>;
pub type PMatchArm = du_t3_corpus::__du_t3_compute_Add::_match_0::ArmZero<Nat::Zero>;
pub type PStructCarrier = du_t3_corpus::__du_t3_compute_MakeConfig::_match_0::_struct_0::Carrier;
pub type PBlock = du_t3_corpus::__du_t3_compute_AddThenDouble::_block_0::Block<Nat::Zero, Nat::Zero>;
pub type PInternalType = du_t3_corpus::__du_t3_compute_Add::_match_0::MatchAsType;
pub type PSortBump = Nat::elim::large::SortBump;
pub type PSortWrap = Nat::elim::large::SortWrap<Nat::AsType>;
pub type PDefaultMotive = Nat::elim::large::DefaultMotive;
pub type PLargeMatcher = du_t3_corpus::__du_t3_compute_Fam::_match_0::Matcher;
pub type PBelowLargeMatcher = Nat::below::BelowLargeMatcher<__du_t3_compute_LocalHalf::_match_0::MotiveFam>;
pub type PBRecMotive = Nat::below::BRecMotive<__du_t3_compute_LocalHalf::_match_0::MotiveFam>;
pub type PBRecMatcher = Nat::below::BRecMatcher<__du_t3_compute_LocalHalf::_match_0::StepImpl>;
pub type PBelowMotiveFamily = __du_t3_compute_LocalHalf::_match_0::MotiveFam;
pub type PBRecStepImpl = __du_t3_compute_LocalHalf::_match_0::StepImpl;
pub type PBelowArm = __du_t3_compute_LocalHalf::_match_0::ArmZero<Unit::Tt>;
pub type PBelowPairType = Dtt::BelowPairType<Nat::AsType, Unit::AsType>;
pub type PBelowPair = Dtt::BelowPair<Nat::Zero, Unit::Tt>;
pub type PBelowEntry = Dtt::BelowEntry<Nat::Zero, Nat::Zero>;
"#;
    let file = env.out_dir.join("proc_h4_expr_kind.rs");
    fs::write(&file, src).expect("write H4 fixture");
    let args = env.compile_args("proc_h4_expr_kind", &file, true);

    du_t3_driver::run_with_program(&args, |tcx, prog| {
        let root_mod = LOCAL_CRATE.as_def_id();
        let lookup = |name: &str| {
            for item_id in tcx.hir_crate_items(()).free_items() {
                let item = tcx.hir_item(item_id);
                if item
                    .kind
                    .ident()
                    .is_some_and(|id| id.name.as_str() == name)
                {
                    let did = item_id.owner_id.to_def_id();
                    let ty = tcx.type_of(did).instantiate_identity().skip_normalization();
                    return classify_expr_kind(tcx, &prog.kernel, ParamEnv::empty(), ty);
                }
            }
            panic!("missing probe alias `{name}` in crate `{root_mod:?}`");
        };

        let ExprKind::Zenum(nat_zenum) = lookup("PZenum").expect("PZenum") else {
            panic!("expected Zenum");
        };
        assert_eq!(tcx.def_path_str(nat_zenum.mod_id.0), "du_t3_corpus::Nat");
        assert!(matches!(
            prog.module(nat_zenum.mod_id.0),
            Some(ModuleRef::Zenum(z)) if z.id == nat_zenum.mod_id
        ));

        let ExprKind::ZenumCtor(zero_ctor) = lookup("PZenumCtor").expect("PZenumCtor") else {
            panic!("expected ZenumCtor");
        };
        assert_eq!(zero_ctor.of.mod_id, nat_zenum.mod_id);

        let ExprKind::Zstruct(pair_zstruct) = lookup("PZstruct").expect("PZstruct") else {
            panic!("expected Zstruct");
        };
        assert_eq!(tcx.def_path_str(pair_zstruct.mod_id.0), "du_t3_corpus::Pair");

        let ExprKind::ZstructData(cfg_data) = lookup("PZstructData").expect("PZstructData") else {
            panic!("expected ZstructData");
        };
        assert_eq!(tcx.def_path_str(cfg_data.of.mod_id.0), "du_t3_corpus::Config");

        let ExprKind::Zfn(fn_term) = lookup("PZfn").expect("PZfn") else {
            panic!("expected Zfn");
        };
        let ZfnTarget::Standalone(local_fn_id) = fn_term.target else {
            panic!("expected Standalone ZfnTarget");
        };
        assert_eq!(
            tcx.def_path_str(prog.zfn_display_def_id(local_fn_id)),
            "LocalFn"
        );

        let ExprKind::ZfnApp(fn_app) = lookup("PZfnApp").expect("PZfnApp") else {
            panic!("expected ZfnApp");
        };
        assert_eq!(fn_app.fn_term.target, ZfnTarget::Standalone(local_fn_id));

        let ExprKind::Motive(motive) = lookup("PMotive").expect("PMotive") else {
            panic!("expected Motive");
        };
        assert!(matches!(motive.dom, DomainTypeExpr::Zenum(ref z) if z.mod_id == nat_zenum.mod_id));

        let ExprKind::Matcher(matcher) = lookup("PMatcher").expect("PMatcher") else {
            panic!("expected Matcher");
        };
        assert_eq!(matcher.motive.def_id(), motive.def_id);
        assert_eq!(matcher.domain_id(), motive.dom.domain_id());

        let ExprKind::MatchArm(arm) = lookup("PMatchArm").expect("PMatchArm") else {
            panic!("expected MatchArm");
        };
        assert_eq!(arm.matcher.def_id(), matcher.def_id);
        assert_eq!(arm.matcher.motive_def_id(), motive.def_id);
        assert_eq!(arm.domain_id(), motive.dom.domain_id());

        let ExprKind::StructCarrier(carrier) = lookup("PStructCarrier").expect("PStructCarrier")
        else {
            panic!("expected StructCarrier");
        };
        assert_eq!(tcx.def_path_str(carrier.of.mod_id.0), "du_t3_corpus::Config");

        let ExprKind::Block(block) = lookup("PBlock").expect("PBlock") else {
            panic!("expected Block");
        };
        let ZfnTarget::Standalone(add_double_id) = block.owner.target else {
            panic!("expected Standalone owner on Block");
        };
        assert_eq!(
            tcx.def_path_str(prog.zfn_display_def_id(add_double_id)),
            "du_t3_corpus::AddThenDouble"
        );

        let ExprKind::InternalType(internal) = lookup("PInternalType").expect("PInternalType")
        else {
            panic!("expected InternalType");
        };
        assert_eq!(tcx.item_name(internal.def_id).as_str(), "MatchAsType");

        let ExprKind::SortBump(sb) = lookup("PSortBump").expect("PSortBump") else {
            panic!("expected SortBump");
        };
        assert_eq!(sb.dom.domain_id(), motive.dom.domain_id());

        let ExprKind::SortWrap(sw) = lookup("PSortWrap").expect("PSortWrap") else {
            panic!("expected SortWrap");
        };
        assert_eq!(sw.dom.domain_id(), motive.dom.domain_id());

        let ExprKind::DefaultMotive(dm) = lookup("PDefaultMotive").expect("PDefaultMotive") else {
            panic!("expected DefaultMotive");
        };
        assert_eq!(dm.dom.domain_id(), motive.dom.domain_id());

        let ExprKind::Matcher(lm) = lookup("PLargeMatcher").expect("PLargeMatcher") else {
            panic!("expected Matcher for Large match");
        };
        assert!(lm.motive.is_default_motive());
        assert_eq!(lm.domain_id(), motive.dom.domain_id());

        let ExprKind::BelowLargeMatcher(blm) =
            lookup("PBelowLargeMatcher").expect("PBelowLargeMatcher")
        else {
            panic!("expected BelowLargeMatcher");
        };
        assert_eq!(blm.dom.mod_id, nat_zenum.mod_id);

        let ExprKind::BRecMotive(brm) = lookup("PBRecMotive").expect("PBRecMotive") else {
            panic!("expected BRecMotive");
        };
        assert_eq!(brm.dom.mod_id, nat_zenum.mod_id);

        let ExprKind::BRecMatcher(brmat) = lookup("PBRecMatcher").expect("PBRecMatcher") else {
            panic!("expected BRecMatcher");
        };
        assert_eq!(brmat.dom.mod_id, nat_zenum.mod_id);

        let ExprKind::BelowMotiveFamily(bmf) =
            lookup("PBelowMotiveFamily").expect("PBelowMotiveFamily")
        else {
            panic!("expected BelowMotiveFamily");
        };
        assert_eq!(bmf.motive.dom.domain_id(), motive.dom.domain_id());

        let ExprKind::BRecStepImpl(step) = lookup("PBRecStepImpl").expect("PBRecStepImpl") else {
            panic!("expected BRecStepImpl");
        };
        assert_eq!(step.motive.dom.domain_id(), motive.dom.domain_id());

        let ExprKind::MatchArm(below_arm) = lookup("PBelowArm").expect("PBelowArm") else {
            panic!("expected MatchArm for BRecStepImpl arm");
        };
        assert_eq!(below_arm.matcher.def_id(), step.def_id);

        assert!(matches!(
            lookup("PBelowPairType").expect("PBelowPairType"),
            ExprKind::BelowPairType(_)
        ));
        assert!(matches!(
            lookup("PBelowPair").expect("PBelowPair"),
            ExprKind::BelowPair(_)
        ));
        assert!(matches!(
            lookup("PBelowEntry").expect("PBelowEntry"),
            ExprKind::BelowEntry(_)
        ));
    })
    .expect("run_with_program returned None");
}

/// M4 + M5: Phase 2B `checks/def_eq.rs` checks inherent associated functions
/// (`QPath::TypeRelative`), trait associated functions with `generics.parent`,
/// complex HIR type shapes (`[u8; 4]`, `fn(usize) -> &'static str`, prims),
/// and inferred `_` / const-generic / default type parameters, while gating
/// `def_eq::check` after `solver::check` so root DTT mismatches do not cascade.
#[test]
fn phase2b_def_eq_broadened_hir_and_assoc_calls() {
    use du_t3_driver::diag::DiagKind;

    let env = Env::new();

    let calls_src = r#"
du_t3::setup!();
use du_t3::std::TNat;

pub struct Checker<T>(core::marker::PhantomData<T>);
impl<T> Checker<T> {
    pub fn check_eq<L: IsDefEq<R>, R: HasEval>() {}
}

pub trait TraitCheck<F> {
    fn verify<L: IsDefEq<R>, R: HasEval>() {}
}
impl<F> TraitCheck<F> for [u8; 4] {}

pub fn check_extras<Ignored, const N: usize, L: IsDefEq<R>, R: HasEval, _Def = ()>() {}

pub fn trigger_all() {
    Checker::<u32>::check_eq::<TNat::Add<TNat::lit!(1), TNat::lit!(1)>, TNat::lit!(3)>();
    <[u8; 4] as TraitCheck<fn(usize) -> &'static str>>::verify::<
        TNat::Add<TNat::lit!(2), TNat::lit!(2)>,
        TNat::lit!(5),
    >();
    check_extras::<_, 7, TNat::Add<TNat::lit!(1), TNat::lit!(2)>, TNat::lit!(4)>();
}
"#;
    let calls_file = env.out_dir.join("proc_def_eq_m4.rs");
    fs::write(&calls_file, calls_src).expect("write broadened def_eq fixture");
    let calls_args = env.compile_args("proc_def_eq_m4", &calls_file, false);
    let (ok, diags) = du_t3_driver::run_collecting(&calls_args);
    assert!(!ok, "mismatched def_eq calls must fail");
    let mismatches: Vec<(Option<&str>, Option<&str>)> = diags
        .iter()
        .filter(|d| d.kind == DiagKind::AssertEqMismatch)
        .map(|d| (d.expected.as_deref(), d.found.as_deref()))
        .collect();
    assert_eq!(
        mismatches,
        vec![
            (
                Some("du_t3::std::TNat::lit!(3)"),
                Some("du_t3::std::TNat::lit!(2)"),
            ),
            (
                Some("du_t3::std::TNat::lit!(5)"),
                Some("du_t3::std::TNat::lit!(4)"),
            ),
            (
                Some("du_t3::std::TNat::lit!(4)"),
                Some("du_t3::std::TNat::lit!(3)"),
            ),
        ],
        "expected exact 3 Phase 2B AssertEqMismatch diagnostics, got: {diags:#?}"
    );
    assert_eq!(
        diags.len(),
        3,
        "Phase 2B must preempt Phase 3 rustc cascade on all 3 calls: {diags:#?}"
    );

    let gated_src = r#"
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zfn BadRet<N: TNat::Value>: TBool::Value {
        N
    }
}

pub fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

pub fn check() {
    assert_defeq::<TNat::lit!(1), TNat::lit!(2)>();
}
"#;
    let gated_file = env.out_dir.join("proc_def_eq_gated.rs");
    fs::write(&gated_file, gated_src).expect("write gated solver/def_eq fixture");
    let gated_args = env.compile_args("proc_def_eq_gated", &gated_file, false);
    let (ok, diags) = du_t3_driver::run_collecting(&gated_args);
    assert!(!ok);
    assert!(
        diags.iter().all(|d| d.kind == DiagKind::ReturnTypeMismatch),
        "M5: def_eq::check must not run after solver::check reports errors: {diags:#?}"
    );
}

/// Every domain must define its mandatory MLTT + NbE trait bundle (`Intro`,
/// `Canonical`, `Term`, `Value`, `elim::small::{Motive, Matcher, Elim}`,
/// `elim::large::{Motive, Matcher, Elim, LargerType, LargeInfer}`) — omitting
/// `elim::small::Elim` produces a hard `[dtt]` `MalformedDomain` error.
#[test]
fn domain_missing_small_elim_is_hard_error() {
    let env = Env::new();
    let src = r#"
du_t3::setup!();

pub mod BrokenDom {
    use super::*;
    pub mod formation {
        use super::*;
        pub struct AsType;
        impl Expr for AsType {
            type __DttExprKind = Dtt::ExprKind::Zenum;
        }
        impl HasEval for AsType {
            type __NF = Self;
        }
        impl Type for AsType {}
    }
    pub mod intro {
        use super::*;
        pub trait Intro: Dtt::Intro + InferType<Type = formation::AsType> {}
    }
    pub trait Canonical: Dtt::Canonical {}
    pub trait Term: Dtt::Term + InferType<Type: IsDefEq<formation::AsType>> {}
    pub trait Value: Dtt::Value + Term {}
    pub mod elim {
        use super::*;
        pub mod small {
            use super::*;
            pub trait Motive: Dtt::SmallMotive {}
            pub trait Matcher: Dtt::SmallMatcher {}
        }
    }
}
"#;
    let file = env.out_dir.join("missing_small_elim.rs");
    fs::write(&file, src).expect("write missing_small_elim fixture");
    let args = env.compile_args("missing_small_elim", &file, false);
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "domain lacking elim::small::Elim must fail compilation");
    assert!(
        diags
            .iter()
            .any(|d| d.kind == DiagKind::MalformedDomain && d.message.contains("SmallEliminator")),
        "expected MalformedDomain diagnostic mentioning SmallEliminator, got: {diags:#?}"
    );
}

/// `WorkspaceService::check` runs `rustc`'s full `analysis` pass when
/// Phase 2A/2B reports zero DTT errors, catching plain Rust `E0308` / `E0311`
/// and post-expansion trait-bound errors, while `eval` / `check_eq` accept
/// imports named after the local crate (`use <crate_name>::...`).
#[test]
fn check_runs_rustc_analysis_and_probe_aliases_crate_name() {
    let svc = du_t3_driver::service::WorkspaceService::new(workspace_root());
    let corpus_lib = workspace_root().join("crates/du-t3-corpus/src/lib.rs");
    let orig = fs::read_to_string(&corpus_lib).expect("read du-t3-corpus lib.rs");

    let eq = svc
        .check_eq(
            "Double<Nat::Succ<Nat::Zero>>",
            "Nat::Succ<Nat::Succ<Nat::Zero>>",
            &["use du_t3_corpus::{Double, Nat};".to_string()],
            Some("du-t3-corpus"),
        )
        .expect("check_eq with crate-name import");
    assert!(eq.ok && eq.equal, "expected crate-name alias to work: {eq:#?}");

    let ev = svc
        .eval(
            "Fam<Nat::Zero>",
            &["use du_t3_corpus::{Fam, Nat};".to_string()],
            Some("du-t3-corpus"),
        )
        .expect("eval with crate-name import");
    assert!(ev.ok, "expected eval with crate-name alias to work: {ev:#?}");
    assert_eq!(
        ev.normalized.as_deref(),
        Some("domains::Nat::AsType"),
        "expected Fam<Zero> to normalize to domains::Nat::AsType: {ev:#?}"
    );

    let broken = format!("{orig}\npub fn __broken_rustc_body() -> usize {{ \"not_a_usize\" }}\n");
    svc.with_overlay(corpus_lib.clone(), broken);
    let res = svc
        .check(None, false, 0, Some("du-t3-corpus"))
        .expect("check on broken rust body");
    svc.clear_overlay(&corpus_lib);

    assert!(
        !res.ok,
        "check must report ok=false when rustc analysis emits E0308: {res:#?}"
    );
    assert!(
        !res.rustc_errors.is_empty(),
        "check must surface unclassified rustc analysis errors: {res:#?}"
    );
    assert!(
        res.rustc_errors
            .iter()
            .any(|msg| msg.contains("mismatched types")),
        "expected E0308 mismatched types in rustc_errors, got: {:#?}",
        res.rustc_errors
    );
}

/// Regression test for `WorkspaceService` cache isolation and path-dep
/// invalidation:
///
/// 1. Polluting the project's shared `target/debug/deps` with an external
///    `RUSTFLAGS="-Znext-solver"` build must not corrupt or stale-cache
///    `WorkspaceService` (which isolates artifacts in `target/du-t3-service`).
/// 2. Editing a local path dependency's source must automatically invalidate
///    the cached context so the updated upstream definition is visible without
///    touching `Cargo.toml`.
#[test]
fn workspace_service_survives_next_solver_pollution_and_path_dep_edits() {
    let root = unique_temp_dir("driver-cache-isolation");
    let dep_dir = root.join("up_dep");
    let app_dir = root.join("app");
    fs::create_dir_all(dep_dir.join("src")).expect("create up_dep src");
    fs::create_dir_all(app_dir.join("src")).expect("create app src");

    let du_t3_dir = workspace_root().join("crates/du-t3");
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"up_dep\", \"app\"]\n",
    )
    .expect("write workspace Cargo.toml");
    fs::write(
        dep_dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"up_dep\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ndu-t3 = {{ path = \"{}\" }}\n",
            du_t3_dir.display()
        ),
    )
    .expect("write up_dep Cargo.toml");
    fs::write(
        app_dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ndu-t3 = {{ path = \"{}\" }}\nup_dep = {{ path = \"../up_dep\" }}\n",
            du_t3_dir.display()
        ),
    )
    .expect("write app Cargo.toml");

    fs::write(
        dep_dir.join("src/lib.rs"),
        "du_t3::setup!();\ndu_t3::program! { zenum Flag { Off, On } }\n",
    )
    .expect("write up_dep lib.rs");
    fs::write(
        app_dir.join("src/lib.rs"),
        "du_t3::setup!();\nuse up_dep::Flag;\n\
         du_t3::program! {\n\
             zfn Flip<F: Flag::Value>: Flag::Value {\n\
                 use Flag::intro::*;\n\
                 match F { Off => On, On => Off }\n\
             }\n\
         }\n",
    )
    .expect("write app lib.rs");

    let lock = workspace_root().join("Cargo.lock");
    if lock.is_file() {
        fs::copy(&lock, root.join("Cargo.lock")).expect("copy Cargo.lock");
    }
    let toolchain = workspace_root().join("rust-toolchain.toml");
    if toolchain.is_file() {
        fs::copy(&toolchain, root.join("rust-toolchain.toml")).expect("copy rust-toolchain.toml");
    }

    let service = du_t3_driver::service::WorkspaceService::new(root.clone());
    let first = service
        .check(None, false, 0, Some("app"))
        .expect("initial check succeeds");
    assert!(first.ok, "expected clean check: {first:#?}");

    let polluter = std::process::Command::new(
        std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()),
    )
    .args(["check", "-p", "app", "--offline"])
    .current_dir(&root)
    .env("RUSTC_BOOTSTRAP", "1")
    .env("RUSTFLAGS", "-Znext-solver")
    .output()
    .expect("run -Znext-solver cargo check");
    assert!(
        polluter.status.success(),
        "polluting check failed:\n{}",
        String::from_utf8_lossy(&polluter.stderr)
    );

    let after_pollution = service
        .check(None, false, 0, Some("app"))
        .expect("check after -Znext-solver pollution succeeds");
    assert!(
        after_pollution.ok,
        "WorkspaceService became stale after -Znext-solver build: {after_pollution:#?}"
    );

    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(
        dep_dir.join("src/lib.rs"),
        "du_t3::setup!();\ndu_t3::program! { zenum Flag { Off, On, Pending } }\n",
    )
    .expect("update up_dep lib.rs with new Pending constructor");

    let after_dep_edit = service
        .check(None, false, 0, Some("app"))
        .expect("check after path dep edit runs");
    assert!(
        !after_dep_edit.ok
            && after_dep_edit
                .diagnostics
                .iter()
                .any(|d| d.message.contains("Pending")),
        "expected missing arm diagnostic for new `Pending` ctor after editing path dep: {after_dep_edit:#?}"
    );

    let _ = fs::remove_dir_all(&root);
}

/// A broken target crate's own `src/lib.rs` must never poison the dependency
/// build: the dependency-only `cargo check` stops before the target's own
/// sources, so `check` still resolves and reports the target's rustc
/// diagnostics, and `cargo_verify` reports the full pipeline's failure
/// with its exit code and captured output tails.
#[test]
fn broken_target_source_still_resolves_dependencies() {
    let root = unique_temp_dir("driver-broken-target");
    let app_dir = root.join("app");
    fs::create_dir_all(app_dir.join("src")).expect("create app src");

    let du_t3_dir = workspace_root().join("crates/du-t3");
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = \"3\"\nmembers = [\"app\"]\n",
    )
    .expect("write workspace Cargo.toml");
    fs::write(
        app_dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\ndu-t3 = {{ path = \"{}\" }}\n",
            du_t3_dir.display()
        ),
    )
    .expect("write app Cargo.toml");
    fs::write(
        app_dir.join("src/lib.rs"),
        "pub fn __broken_body() -> usize { \"not_a_usize\" }\n",
    )
    .expect("write broken app lib.rs");

    let lock = workspace_root().join("Cargo.lock");
    if lock.is_file() {
        fs::copy(&lock, root.join("Cargo.lock")).expect("copy Cargo.lock");
    }
    let toolchain = workspace_root().join("rust-toolchain.toml");
    if toolchain.is_file() {
        fs::copy(&toolchain, root.join("rust-toolchain.toml")).expect("copy rust-toolchain.toml");
    }

    let service = du_t3_driver::service::WorkspaceService::new(root.clone());
    let checked = service
        .check(None, false, 0, Some("app"))
        .expect("check resolves dependencies despite the broken target source");
    assert!(
        !checked.ok,
        "the broken target source must fail the check: {checked:#?}"
    );
    assert!(
        !checked.rustc_errors.is_empty(),
        "the target's own rustc error must be surfaced: {checked:#?}"
    );

    let full = service
        .cargo_verify(
            du_t3_driver::service::CargoVerifyMode::Check,
            None,
            Some("app"),
            Some(300),
        )
        .expect("cargo_verify runs despite the broken target source");
    assert!(
        !full.ok,
        "cargo_verify must report the failing pipeline: {full:#?}"
    );
    assert_ne!(
        full.exit_code,
        Some(0),
        "cargo check must exit non-zero on the broken target"
    );
    assert!(
        full.stderr_tail.contains("mismatched types")
            || full.stdout_tail.contains("mismatched types"),
        "cargo check output must carry the E0308 diagnostic: {full:#?}"
    );

    let _ = fs::remove_dir_all(&root);
}
