//! Layer 3 blessed `.stderr` snapshots and shared inline diagnostic fixtures.

use std::process::Output;

use crate::common::{Env, assert_snapshot, normalize_stderr, workspace_root};

/// The inline fixture for the missing-ATB snapshot and JSON tests.
pub(crate) const MISSING_ATB_VEC_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn MissingIndexAtb<T: Type, V: du_t3_corpus::Vec::AsTrait<T>>: Nat::AsTrait {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::AsTrait<T> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
"#;

/// The inline Ping/Pong mutual-recursion fixture for SCT tests.
pub(crate) const SCT_MUTUAL_CYCLE_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn Ping<N: Nat::AsTrait>: Nat::AsTrait {
        Pong::Call<N>
    }

    zfn Pong<N: Nat::AsTrait>: Nat::AsTrait {
        Ping::Call<N>
    }
}
"#;

/// An inline fixture that mismatches `TNat`, `TFin`, `TList`, and `TVec`
/// literals, proving that the structured `pretty_ty` renderer folds real
/// `Ty<'tcx>` values back into surface literals.
pub(crate) const LITERAL_FOLD_FIXTURE: &str = r#"
du_t3::setup!();

type Three = du_t3::std::TNat::lit!(3);
type Two = du_t3::std::TNat::lit!(2);
type L3 = du_t3::std::TList::lit![du_t3::std::TNat::AsType; Three, Two, Three];
type V3 = du_t3::std::TVec::lit![du_t3::std::TNat::AsType; Three, Two, Three];
type F13 = du_t3::std::TFin::lit!(1 below 3);

du_t3::program! {
    zfn LitMismatch<U: Unit::AsTrait>: du_t3::std::TNat::AsTrait {
        {
            let N: TypeCheck<Three> = du_t3::std::TNat::lit!(4);
            let L: TypeCheck<L3> = du_t3::std::TList::lit![du_t3::std::TNat::AsType; Two];
            let V: TypeCheck<V3> = du_t3::std::TVec::lit![du_t3::std::TNat::AsType; Two];
            let F: TypeCheck<F13> = du_t3::std::TFin::lit!(0 below 3);
            du_t3::std::TNat::Zero
        }
    }
}
"#;

/// An inline fixture whose body returns a `TFn` application projection from a
/// mismatched function, so Phase 2B renders it through the driver-gated
/// `pretty_ty` in exact surface argument order.
pub(crate) const FN1_APPLY_FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::TFn;
use du_t3_corpus::Mode;

du_t3::program! {
    /// A mismatched return type: the body is a `TFn` call projection.
    zfn BadApply<T: Type, U: Type, F: TFn::AsTrait<T, U>, Head: TypeCheck<T>>: Mode::AsTrait {
        TFn::Call<T, U, F, Head>
    }
}
"#;

/// Layer 3 blessed `.stderr` snapshots: exact normalized driver output for
/// missing arms, missing ATB bindings, Phase 2B let bounds, SCT cycles, and
/// Phase 3 `IsDefEq` enrichment.
#[test]
fn diagnostic_stderr_snapshots() {
    let env = Env::new();
    let workspace = workspace_root();
    let ui_dir = workspace.join("crates/du-t3-corpus/tests/ui");

    let check = |name: &str, out: Output| {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{name}: fixture unexpectedly compiled cleanly:\n{stderr}"
        );
        let normalized = normalize_stderr(&stderr, &workspace, &env.out_dir);
        assert_snapshot(name, &normalized);
    };

    check(
        "missing_arm_vec.stderr",
        env.compile(
            "snap_missing_arm_vec",
            &ui_dir.join("missing_arm_vec.rs"),
            true,
        ),
    );
    check(
        "missing_atb_vec.stderr",
        env.compile_inline("snap_missing_atb_vec", MISSING_ATB_VEC_FIXTURE, true),
    );
    check(
        "bad_let_bound_recursive_preemption.stderr",
        env.compile(
            "snap_bad_let_bound_recursive_preemption",
            &ui_dir.join("bad_let_bound_recursive_preemption.rs"),
            true,
        ),
    );
    check(
        "sct_mutual_cycle.stderr",
        env.compile_inline("snap_sct_mutual_cycle", SCT_MUTUAL_CYCLE_FIXTURE, true),
    );
    check(
        "nonvacuity_wrong_assert_eq.stderr",
        env.compile(
            "snap_nonvacuity_wrong_assert_eq",
            &ui_dir.join("nonvacuity_wrong_assert_eq.rs"),
            true,
        ),
    );
}
