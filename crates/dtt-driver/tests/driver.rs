//! End-to-end integration tests for `dtt-driver` (Phase 1 `Program`
//! collection, Phase 2A structural passes, Phase 2B targeted solver passes,
//! Phase 3 `DttEmitter`, and `RUSTC_WORKSPACE_WRAPPER` protocol).

#![cfg(feature = "driver")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

/// Anchor workspace crates so Cargo builds `dtt`, `dtt_macros`, and
/// `dtt_corpus` into `target/debug/deps` before this test runs.
fn anchor_deps() {
    dtt_macros::dtt! {}
    let _ = core::mem::size_of::<dtt::Unit::AsType>();
    let _ = core::mem::size_of::<dtt_corpus::Nat::Zero>();
}

/// Find the newest artifact in `dir` matching `prefix*suffix`.
fn find_artifact(dir: &Path, prefix: &str, suffix: &str) -> PathBuf {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(dir).expect("read deps dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        let Some(s) = name.to_str() else {
            continue;
        };
        if s.starts_with(prefix) && s.ends_with(suffix) {
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if best.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                best = Some((mtime, entry.path()));
            }
        }
    }
    best.unwrap_or_else(|| panic!("missing {prefix}*{suffix} in {}", dir.display()))
        .1
}

/// Resolved paths for invoking `dtt-driver` against workspace artifacts.
struct Env {
    driver: PathBuf,
    deps_dir: PathBuf,
    dtt_rlib: PathBuf,
    macros_lib: PathBuf,
    corpus_rlib: PathBuf,
    out_dir: PathBuf,
}

impl Env {
    fn new() -> Self {
        anchor_deps();
        let driver = PathBuf::from(env!("CARGO_BIN_EXE_dtt-driver"));
        let exe = std::env::current_exe().expect("current test exe");
        let deps_dir = exe.parent().expect("deps dir").to_path_buf();
        let dtt_rlib = find_artifact(&deps_dir, "libdtt-", ".rlib");
        let macros_ext = if cfg!(target_os = "macos") {
            ".dylib"
        } else if cfg!(target_os = "windows") {
            ".dll"
        } else {
            ".so"
        };
        let macros_lib = find_artifact(&deps_dir, "libdtt_macros-", macros_ext);
        let corpus_rlib = find_artifact(&deps_dir, "libdtt_corpus-", ".rlib");
        let out_dir = std::env::temp_dir().join("dtt-driver-test-out");
        fs::create_dir_all(&out_dir).expect("create out dir");
        Self {
            driver,
            deps_dir,
            dtt_rlib,
            macros_lib,
            corpus_rlib,
            out_dir,
        }
    }

    /// Compile `src_file` with `dtt-driver` linking `dtt`, `dtt_macros`, and
    /// optionally `dtt_corpus`.
    fn compile(&self, crate_name: &str, src_file: &Path, with_corpus: bool) -> Output {
        let out_file = self.out_dir.join(format!("lib{crate_name}.rmeta"));
        let mut cmd = Command::new(&self.driver);
        cmd.arg("--edition=2024")
            .arg("--crate-type=lib")
            .arg(format!("--crate-name={crate_name}"))
            .arg("--emit=metadata")
            .arg("-o")
            .arg(&out_file)
            .arg("-L")
            .arg(format!("dependency={}", self.deps_dir.display()))
            .arg("--extern")
            .arg(format!("dtt={}", self.dtt_rlib.display()))
            .arg("--extern")
            .arg(format!("dtt_macros={}", self.macros_lib.display()));
        if with_corpus {
            cmd.arg("--extern")
                .arg(format!("dtt_corpus={}", self.corpus_rlib.display()));
        }
        cmd.arg(src_file).output().expect("spawn dtt-driver")
    }

    /// Write an inline Rust fixture to `out_dir` and compile it with `dtt-driver`.
    fn compile_inline(&self, crate_name: &str, code: &str, with_corpus: bool) -> Output {
        let file = self.out_dir.join(format!("{crate_name}.rs"));
        fs::write(&file, code).expect("write inline fixture");
        self.compile(crate_name, &file, with_corpus)
    }
}

/// Workspace root directory.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn passing_corpus_succeeds_under_driver() {
    let env = Env::new();
    let corpus_src = workspace_root().join("crates/dtt-corpus/src/lib.rs");
    let out = env.compile("dtt_corpus_driver_check", &corpus_src, false);
    assert!(
        out.status.success(),
        "dtt-corpus failed under dtt-driver:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn proactive_phase2_preempts_ui_fixtures() {
    let env = Env::new();
    let ui_dir = workspace_root().join("crates/dtt-corpus/tests/ui");

    let cases: &[(&str, &[&str], &[&str])] = &[
        (
            "missing_arm_zenum.rs",
            &["[dtt] non-exhaustive match", "missing `Cons`", "Cons<T, Head:"],
            &["E0046", "_match_0_check"],
        ),
        (
            "missing_arm_zfn_as.rs",
            &["[dtt] non-exhaustive match", "missing `Nil`", "Nil<T>"],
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
            &["[dtt] match arm bound mismatch on `Head`", "TypeCheck<T>"],
            &["E0271", "E0284"],
        ),
        (
            "missing_zstruct_item.rs",
            &["[dtt] incomplete", "Config` literal", "missing `const MAX_RETRIES`"],
            &["E0046", "_struct_0"],
        ),
        (
            "wrong_zstruct_field_type.rs",
            &["[dtt] field `Tag` of", "Mode::AsTrait", "Nat::AsType"],
            &["E0277", "_struct_0"],
        ),
        (
            "rogue_gate_cross_crate.rs",
            &["[dtt] cannot implement sealed DTT domain"],
            &["E0277"],
        ),
        (
            "bad_let_bound_direct.rs",
            &["[dtt] let binding `S`", "Mode::AsTrait", "Nat::AsType"],
            &["E0277", "_block_0"],
        ),
        (
            "bad_let_bound_recursive_preemption.rs",
            &["[dtt] let binding `S`", "Double::Call<N>", "Mode::AsTrait", "Nat::AsType"],
            &["E0275", "_block_0"],
        ),
        (
            "bad_scrutinee_expr_type.rs",
            &["[dtt] match scrutinee", "Mode::AsTrait", "Nat::AsType"],
            &["E0275", "_match_1"],
        ),
    ];

    for (file, must_contain, must_not_contain) in cases {
        let stem = file.trim_end_matches(".rs");
        let out = env.compile(&format!("drv_{stem}"), &ui_dir.join(file), true);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{file}: unexpectedly compiled cleanly under dtt-driver"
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
fn closed_world_gaps_caught_by_driver() {
    let env = Env::new();

    let rogue_infer = r#"
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
use dtt::prelude::*;
use dtt_corpus::Nat;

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
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
use dtt::prelude::*;
use dtt_corpus::List;
use dtt_macros::dtt;

pub trait SneakyExtra {}

dtt! {
    zfn PartialFn<T: Type, L: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L as List::AsTrait<T> {
            Nil<T> => Nil<T>,
            Cons<T, Head: TypeCheck<T> + SneakyExtra, Tail: List::AsTrait<T>> => Tail,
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
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
use dtt::prelude::*;
use dtt_corpus::Nat;
use dtt_macros::dtt;

dtt! {
    zfn Loop<N: Nat::AsTrait>: Nat::AsTrait {
        Loop::Call<N>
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
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
use dtt::prelude::*;
use dtt_corpus::Nat;
use dtt_macros::dtt;

dtt! {
    zfn Ping<N: Nat::AsTrait>: Nat::AsTrait {
        Pong::Call<N>
    }

    zfn Pong<N: Nat::AsTrait>: Nat::AsTrait {
        Ping::Call<N>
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
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
use dtt::prelude::*;
use dtt_corpus::{Mode, Nat};
use dtt_macros::dtt;

dtt! {
    zfn BadReturn<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N as Nat::AsTrait {
            Zero => Mode::Fast,
            Succ<K: Nat::AsTrait> => K,
        }
    }
}
"#;
    let out = env.compile_inline("cw_bad_arm_return", bad_arm_return, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "ill-typed arm return should fail");
    assert!(
        stderr.contains("[dtt] return expression")
            && stderr.contains("Nat::AsTrait")
            && stderr.contains("Mode::AsType"),
        "unexpected stderr:\n{stderr}"
    );

    let missing_vec_atb = r#"
#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
use dtt::prelude::*;
use dtt_corpus::Nat;
use dtt_macros::dtt;

dtt! {
    zfn MissingIndexAtb<T: Type, V: dtt_corpus::Vec::AsTrait<T>>: Nat::AsTrait {
        use dtt_corpus::Vec::intro::*;
        match V as dtt_corpus::Vec::AsTrait<T> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: dtt_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
"#;
    let out = env.compile_inline("cw_missing_vec_atb", missing_vec_atb, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "omitting `N = ...` ATB on indexed Vec match should fail under dtt-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain")
            && stderr.contains("must explicitly bind index `N`"),
        "unexpected stderr:\n{stderr}"
    );
}

#[test]
fn phase3_emitter_enriches_userspace_errors() {
    let env = Env::new();
    let ui_dir = workspace_root().join("crates/dtt-corpus/tests/ui");

    let out = env.compile(
        "drv_nonvacuity",
        &ui_dir.join("nonvacuity_wrong_assert_eq.rs"),
        true,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("error[E0277]")
            && stderr.contains("[dtt] definitional equality failed"),
        "unexpected stderr:\n{stderr}"
    );

    let out = env.compile("drv_seal_priv", &ui_dir.join("seal_path_private.rs"), true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("error[E0603]") && stderr.contains("[dtt] domain seal privacy"),
        "unexpected stderr:\n{stderr}"
    );
}

#[test]
fn workspace_wrapper_protocol_and_cfg_injection() {
    let env = Env::new();

    let probe = Command::new(&env.driver)
        .arg("rustc")
        .arg("-vV")
        .output()
        .expect("spawn wrapper -vV");
    assert!(
        probe.status.success(),
        "wrapper -vV probe failed:\n{}",
        String::from_utf8_lossy(&probe.stderr)
    );
    let stdout = String::from_utf8_lossy(&probe.stdout);
    assert!(stdout.contains("rustc 1.99.1"), "unexpected -vV:\n{stdout}");

    let cfg_guard = r#"
#[cfg(not(dtt_driver))]
compile_error!("dtt_driver cfg was not injected!");

pub const OK: bool = cfg!(dtt_driver);
"#;
    let file = env.out_dir.join("wrapper_cfg_check.rs");
    fs::write(&file, cfg_guard).expect("write cfg check");
    let out_file = env.out_dir.join("libwrapper_cfg_check.rmeta");
    let out = Command::new(&env.driver)
        .arg("rustc")
        .arg("--edition=2024")
        .arg("--crate-type=lib")
        .arg("--crate-name=wrapper_cfg_check")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(&out_file)
        .arg(&file)
        .output()
        .expect("spawn wrapper compile");
    assert!(
        out.status.success(),
        "wrapper compile with cfg(dtt_driver) failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
