//! Phase 2A/2B proactive verification and clean surface diagnostic tests.

use crate::common::{Env, workspace_root};

#[test]
fn passing_corpus_succeeds_under_driver() {
    let env = Env::new();
    let corpus_src = workspace_root().join("crates/du-t3-corpus/src/lib.rs");
    let out = env.compile("du_t3_corpus_driver_check", &corpus_src, false);
    assert!(
        out.status.success(),
        "du-t3-corpus failed under du-t3-driver:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn proactive_phase2_preempts_ui_fixtures() {
    let env = Env::new();
    let ui_dir = workspace_root().join("crates/du-t3-corpus/tests/ui");

    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            "missing_arm_zenum.rs",
            &["[dtt] non-exhaustive match", "missing `Cons`", "Cons<T, Head:"],
            &["E0046", "_match_0_check"],
        ),
        (
            "missing_arm_expr_scrutinee.rs",
            &["[dtt] non-exhaustive match", "missing `Succ`", "Succ<"],
            &["E0046", "_match_1_check"],
        ),
        (
            "missing_arm_vec.rs",
            &["[dtt] non-exhaustive match", "missing `VNil`", "VNil<T>"],
            &["E0046", "_match_0_check"],
        ),
        (
            "duplicate_arm_determinism.rs",
            &["[dtt] duplicate match arm for `Zero`", "first `Zero` arm defined here"],
            &["E0119"],
        ),
        (
            "wrong_arm_field_bound.rs",
            &["[dtt] match arm bound mismatch on `Head`", "OfType<T>"],
            &["E0271", "E0284"],
        ),
        (
            "missing_zstruct_item.rs",
            &["[dtt] incomplete", "Config` literal", "missing `const MAX_RETRIES`"],
            &["E0046", "_struct_0"],
        ),
        (
            "wrong_zstruct_field_type.rs",
            &["[dtt] field `Tag` of", "Mode::", "Nat::AsType"],
            &["E0277", "_struct_0"],
        ),
        (
            "rogue_gate_cross_crate.rs",
            &["[dtt] cannot implement sealed DTT domain"],
            &["E0277"],
        ),
        (
            "bad_let_bound_direct.rs",
            &["[dtt] let binding `S`", "Mode::", "Nat::AsType"],
            &["E0277", "_block_0"],
        ),
        (
            "bad_let_bound_recursive_preemption.rs",
            &["[dtt] let binding `S`", "Double<N>", "Mode::", "Nat::AsType"],
            &["E0275", "_block_0"],
        ),
        (
            "bad_let_bound_in_block_match.rs",
            &["[dtt] let binding `S`", "Mode::", "Nat::AsType"],
            &["E0275", "E0271"],
        ),
        (
            "bad_scrutinee_expr_type.rs",
            &["[dtt] match scrutinee", "Mode::", "Nat::AsType"],
            &["E0275", "_match_1"],
        ),
    ];

    for (file, must_contain, must_not_contain) in cases {
        let stem = file.trim_end_matches(".rs");
        let out = env.compile(&format!("drv_{stem}"), &ui_dir.join(file), true);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{file}: unexpectedly compiled cleanly under du-t3-driver"
        );
        for needle in *must_contain {
            assert!(
                stderr.contains(needle),
                "{file}: expected `{needle}` in stderr:\n{stderr}"
            );
        }
        for forbidden in *must_not_contain {
            assert!(
                !stderr.contains(forbidden),
                "{file}: did not expect `{forbidden}` in stderr (Phase 2 should have preempted it):\n{stderr}"
            );
        }
    }
}

#[test]
fn external_sites_and_attachments_emit_surface_diagnostics() {
    let env = Env::new();
    let leaks = ["ArmVNil", "Head__CanCall", "HasEval::__NF", "__du_t3_compute_"];

    let bad_head = r#"
du_t3::setup!();
use du_t3::std::{TNat, TVec};

type Bad = TVec::Head<
    TNat::AsType,
    TNat::Zero,
    TVec::VNil<TNat::AsType>,
>;
"#;
    let out = env.compile_inline("site_bad_head", bad_head, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("[dtt] call to `du_t3::std::TVec::Head`")
            && stderr.contains("expects `N = du_t3::std::TNat::Succ")
            && stderr.contains("from `du_t3::std::TVec::VNil"),
        "expected surface call mismatch:\n{stderr}"
    );
    assert!(
        !stderr.contains("error[E0")
            && leaks.iter().all(|needle| !stderr.contains(needle)),
        "unexpected raw rustc or lowered-name leak:\n{stderr}"
    );

    let bad_attachment = r#"
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    extern TNat::Add is zfn;

    decl zfn AppendSig { T: Type } <V1: TVec::Value<T>, V2: TVec::Value<T>>
        -> TVec::Value<T, N = TNat::Add<V1::N, V2::N>>;

    zfn NatVecAppend<
        V1: TVec::Value<TNat::AsType>,
        V2: TVec::Value<TNat::AsType>,
    >: TVec::Value<TNat::AsType, N = TNat::Add<V1::N, V2::N>> {
        use TVec::intro::*;
        match V1 as TVec::Value<TNat::AsType, N: TNat::Value = V1::N> {
            VNil<TNat::AsType> => V2,
            VCons<TNat::AsType, H: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                VCons<TNat::AsType, H, NatVecAppend<Tail, V2>>,
        }
    }

    impl zfn AppendSig { T = TNat::AsType } for NatVecAppend<V1, V2>;

    zfn OneTooLong<
        V1: TVec::Value<TNat::AsType>,
        V2: TVec::Value<TNat::AsType>,
    >: TVec::Value<TNat::AsType, N = TNat::Succ<TNat::Add<V1::N, V2::N>>> {
        TVec::VCons<TNat::AsType, TNat::Zero, NatVecAppend<V1, V2>>
    }

    impl zfn AppendSig { T = TNat::AsType } for OneTooLong<V1, V2>;
}
"#;
    let out = env.compile_inline("site_bad_attachment", bad_attachment, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("[dtt] attachment `AppendSig` for `OneTooLong`")
            && stderr.contains("expects `N = du_t3::std::TNat::Add<V1::N, V2::N>`")
            && stderr.contains("found `N = du_t3::std::TNat::Succ"),
        "expected surface attachment mismatch:\n{stderr}"
    );
    assert!(
        !stderr.contains("error[E0")
            && leaks.iter().all(|needle| !stderr.contains(needle)),
        "unexpected raw rustc or lowered-name leak in attachment diagnostic:\n{stderr}"
    );

    let ui_dir = workspace_root().join("crates/du-t3-corpus/tests/ui");
    let out = env.compile(
        "site_bad_append_vcons",
        &ui_dir.join("mltt_bad_append_vcons.rs"),
        true,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("[dtt] return expression")
            && stderr.contains("has index")
            && stderr.contains("expected `N ="),
        "expected surface return-index mismatch:\n{stderr}"
    );
    assert!(
        !stderr.contains("error[E0")
            && leaks.iter().all(|needle| !stderr.contains(needle)),
        "unexpected raw rustc or lowered-name leak in return-index diagnostic:\n{stderr}"
    );
}

#[test]
fn closed_world_gaps_caught_by_driver() {
    let env = Env::new();

    let rogue_infer = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

pub struct FakeNat;
impl InferType for FakeNat {
    type Type = Nat::AsType;
}
"#;
    let out = env.compile_inline("cw_rogue_infer", rogue_infer, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "rogue InferType should fail");
    assert!(
        stderr.contains("[dtt] rogue `InferType` impl for `FakeNat` targeting sealed DTT domain"),
        "unexpected stderr:\n{stderr}"
    );

    let extra_arm_bound = r#"
du_t3::setup!();
use du_t3_corpus::List;

pub trait SneakyExtra {}

du_t3::program! {
    zfn PartialFn<T: Type, L: List::Value<T>>: List::Value<T> {
        use List::intro::*;
        match L as List::Value<T> {
            Nil<T> => Nil<T>,
            Cons<T, Head: OfType<T> + SneakyExtra, Tail: List::Value<T>> => Tail,
        }
    }
}
"#;
    let out = env.compile_inline("cw_extra_arm_bound", extra_arm_bound, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "extra partial arm bound should fail");
    assert!(
        stderr.contains("[dtt] match arm bound mismatch on `Head`")
            && stderr.contains("SneakyExtra"),
        "unexpected stderr:\n{stderr}"
    );

    let non_terminating_direct = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn Loop<N: Nat::Value>: Nat::Value {
        Loop<N>
    }
}
"#;
    let out = env.compile_inline("cw_nonterm_direct", non_terminating_direct, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "direct non-terminating loop should fail");
    assert!(
        stderr.contains("[dtt] potential non-termination in `Loop`"),
        "unexpected stderr:\n{stderr}"
    );

    let non_terminating_mutual = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn Ping<N: Nat::Value>: Nat::Value {
        Pong<N>
    }

    zfn Pong<N: Nat::Value>: Nat::Value {
        Ping<N>
    }
}
"#;
    let out = env.compile_inline("cw_nonterm_mutual", non_terminating_mutual, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "mutual non-terminating cycle should fail");
    assert!(
        stderr.contains("[dtt] potential non-termination"),
        "unexpected stderr:\n{stderr}"
    );

    let bad_arm_return = r#"
du_t3::setup!();
use du_t3_corpus::{Mode, Nat};

du_t3::program! {
    zfn BadReturn<N: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match N as Nat::Value {
            Zero => Mode::Fast,
            Succ<K: Nat::Value> => K,
        }
    }
}
"#;
    let out = env.compile_inline("cw_bad_arm_return", bad_arm_return, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "ill-typed arm return should fail");
    assert!(
        stderr.contains("[dtt] return expression")
            && stderr.contains("Nat::")
            && stderr.contains("Mode::AsType"),
        "unexpected stderr:\n{stderr}"
    );

    let missing_vec_atb = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn MissingIndexAtb<T: Type, V: du_t3_corpus::Vec::Value<T>>: Nat::Value {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::Value<T> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: OfType<T>, Tail: du_t3_corpus::Vec::Value<T>> => Nat::Zero,
        }
    }
}
"#;
    let out = env.compile_inline("cw_missing_vec_atb", missing_vec_atb, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "omitting `N = ...` ATB on indexed Vec match should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain")
            && stderr.contains("must explicitly bind index `N`"),
        "unexpected stderr:\n{stderr}"
    );

    let missing_vec_atb_inferred = r#"
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn MissingIndexAtbInferred<T: Type, V: du_t3_corpus::Vec::Value<T>>: Nat::Value {
        use du_t3_corpus::Vec::intro::*;
        match V {
            VNil<T> => Nat::Zero,
            VCons<T, Head: OfType<T>, Tail: du_t3_corpus::Vec::Value<T>> => Nat::Zero,
        }
    }
}
"#;
    let out = env.compile_inline(
        "cw_missing_vec_atb_inferred",
        missing_vec_atb_inferred,
        true,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "inferred `match V` without the `N = ...` ATB should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain")
            && stderr.contains("must explicitly bind index `N`"),
        "the inferred form must fire the same Phase 2A error as the explicit one:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }
}

#[test]
fn phase2_preempts_userspace_dtt_errors() {
    let env = Env::new();
    let ui_dir = workspace_root().join("crates/du-t3-corpus/tests/ui");

    let out = env.compile(
        "drv_nonvacuity",
        &ui_dir.join("nonvacuity_wrong_assert_eq.rs"),
        true,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("[dtt] definitional equality failed")
            && !stderr.contains("error[E0271]")
            && !stderr.contains(".long-type-"),
        "expected Phase 2 IsDefEq preemption without E0271 or .long-type-:\n{stderr}"
    );

    let out = env.compile("drv_seal_priv", &ui_dir.join("seal_path_private.rs"), true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("[dtt] domain seal privacy")
            && !stderr.contains("error[E0603]")
            && !stderr.contains(".long-type-"),
        "expected Phase 2 seal-privacy preemption without E0603 or .long-type-:\n{stderr}"
    );
}
