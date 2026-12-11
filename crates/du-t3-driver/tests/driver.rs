//! End-to-end integration tests for `du-t3-driver` (Phase 1 `Program`
//! collection, Phase 2A structural passes, Phase 2B targeted solver passes,
//! Phase 3 `DttEmitter`, and `RUSTC_WORKSPACE_WRAPPER` protocol).

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use du_t3_driver::diag::{DiagKind, DttDiagnostic, Severity};

/// Anchor workspace crates so Cargo builds `du_t3`, `du_t3_macros`,
/// `du_t3_corpus`, and the standard library `du_t3_std` into
/// `target/debug/deps` before this test runs (which also builds the kernel
/// `du_t3_core` and the `du_t3_builtins` proc-macro crate that the facade
/// links). The re-exported `du_t3::program!` reaches the proc-macro crate
/// through the facade, so this crate needs no direct dependency on
/// `du-t3-macros`.
fn anchor_deps() {
    du_t3::program! {};
    let _ = core::mem::size_of::<du_t3::Unit::AsType>();
    let _ = core::mem::size_of::<du_t3_corpus::Nat::Zero>();
    let _ = core::mem::size_of::<du_t3::std::TNat::Zero>();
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

/// Resolved paths for invoking `du-t3-driver` against workspace artifacts.
struct Env {
    driver: PathBuf,
    deps_dir: PathBuf,
    /// The `du_t3` facade rlib; the `du_t3_core` kernel rlib and the
    /// `du_t3_builtins` proc-macro library it links are found through
    /// `-L dependency=<deps_dir>`.
    kernel_rlib: PathBuf,
    macros_lib: PathBuf,
    corpus_rlib: PathBuf,
    /// The direct dependencies of the `du-t3-std` sources (the kernel rlib
    /// and the two proc-macro libraries), used to compile the standard
    /// library itself under the driver exactly as Cargo does.
    core_rlib: PathBuf,
    builtins_lib: PathBuf,
    out_dir: PathBuf,
}

impl Env {
    fn new() -> Self {
        anchor_deps();
        let driver = PathBuf::from(env!("CARGO_BIN_EXE_du-t3-driver"));
        let exe = std::env::current_exe().expect("current test exe");
        let deps_dir = exe.parent().expect("deps dir").to_path_buf();
        let kernel_rlib = find_artifact(&deps_dir, "libdu_t3-", ".rlib");
        let core_rlib = find_artifact(&deps_dir, "libdu_t3_core-", ".rlib");
        let macros_ext = if cfg!(target_os = "macos") {
            ".dylib"
        } else if cfg!(target_os = "windows") {
            ".dll"
        } else {
            ".so"
        };
        let macros_lib = find_artifact(&deps_dir, "libdu_t3_macros-", macros_ext);
        let builtins_lib = find_artifact(&deps_dir, "libdu_t3_builtins-", macros_ext);
        let corpus_rlib = find_artifact(&deps_dir, "libdu_t3_corpus-", ".rlib");
        let out_dir = std::env::temp_dir().join("du-t3-driver-test-out");
        fs::create_dir_all(&out_dir).expect("create out dir");
        Self {
            driver,
            deps_dir,
            kernel_rlib,
            macros_lib,
            corpus_rlib,
            core_rlib,
            builtins_lib,
            out_dir,
        }
    }

    /// Compile the sources of `du-t3-std` under `du-t3-driver` against the
    /// library's own direct dependencies, so every domain and operation of
    /// the standard library passes the driver's Phase 2A/2B checks.
    fn compile_std(&self) -> Output {
        let src = workspace_root().join("crates/du-t3-std/src/lib.rs");
        let out_file = self.out_dir.join("libdu_t3_std_driver_check.rmeta");
        Command::new(&self.driver)
            .arg("--edition=2024")
            .arg("--crate-type=lib")
            .arg("--crate-name=du_t3_std")
            .arg("--emit=metadata")
            .arg("-o")
            .arg(&out_file)
            .arg("-L")
            .arg(format!("dependency={}", self.deps_dir.display()))
            .arg("--extern")
            .arg(format!("du_t3_core={}", self.core_rlib.display()))
            .arg("--extern")
            .arg(format!("du_t3_macros={}", self.macros_lib.display()))
            .arg("--extern")
            .arg(format!("du_t3_builtins={}", self.builtins_lib.display()))
            .arg(src)
            .output()
            .expect("spawn du-t3-driver for du-t3-std")
    }

    /// Build the plain `rustc` argument vector for `src_file`, linking
    /// `du_t3`, `du_t3_macros`, and optionally `du_t3_corpus`.
    fn compile_args(&self, crate_name: &str, src_file: &Path, with_corpus: bool) -> Vec<String> {
        let out_file = self.out_dir.join(format!("lib{crate_name}.rmeta"));
        let mut args: Vec<String> = vec![
            "--color=never".to_string(),
            "--edition=2024".to_string(),
            "--crate-type=lib".to_string(),
            format!("--crate-name={crate_name}"),
            "--emit=metadata".to_string(),
            "-o".to_string(),
            out_file.display().to_string(),
            "-L".to_string(),
            format!("dependency={}", self.deps_dir.display()),
            "--extern".to_string(),
            format!("du_t3={}", self.kernel_rlib.display()),
            "--extern".to_string(),
            format!("du_t3_macros={}", self.macros_lib.display()),
        ];
        if with_corpus {
            args.push("--extern".to_string());
            args.push(format!("du_t3_corpus={}", self.corpus_rlib.display()));
        }
        args.push(src_file.display().to_string());
        args
    }

    /// Build the `du-t3-driver` command for `src_file`.
    fn compile_command(&self, crate_name: &str, src_file: &Path, with_corpus: bool) -> Command {
        let mut cmd = Command::new(&self.driver);
        cmd.args(self.compile_args(crate_name, src_file, with_corpus));
        cmd
    }

    /// Compile `src_file` with `du-t3-driver`.
    fn compile(&self, crate_name: &str, src_file: &Path, with_corpus: bool) -> Output {
        self.compile_command(crate_name, src_file, with_corpus)
            .output()
            .expect("spawn du-t3-driver")
    }

    /// Write an inline Rust fixture to `out_dir` and compile it with
    /// `du-t3-driver`.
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

/// Create a unique temporary directory for a test fixture.
fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("du-t3-{tag}-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Normalize an unstable hash in rustc's `long-type-<hash>.txt` note path.
fn normalize_long_type_hash(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(index) = rest.find("long-type-") {
        let split = index + "long-type-".len();
        out.push_str(&rest[..split]);
        let tail = &rest[split..];
        let digits = tail
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(tail.len());
        if digits > 0 {
            out.push_str("<HASH>");
        }
        rest = &tail[digits..];
    }
    out.push_str(rest);
    out
}

/// Normalize driver stderr into a stable snapshot: replace the workspace root
/// and the shared temp output directory, collapse long-type hashes, and strip
/// trailing whitespace per line.
fn normalize_stderr(raw: &str, workspace: &Path, out_dir: &Path) -> String {
    let mut text = raw
        .replace(&workspace.display().to_string(), "<WORKSPACE>")
        .replace(&out_dir.display().to_string(), "<TMP>");
    text = normalize_long_type_hash(&text);
    let mut out = String::new();
    for line in text.lines() {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// The snapshots directory under `tests/`.
fn snapshots_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots")
}

/// Produce a compact line diff for snapshot failures.
fn snapshot_diff(expected: &str, actual: &str) -> String {
    let expected_lines: Vec<&str> = expected.lines().collect();
    let actual_lines: Vec<&str> = actual.lines().collect();
    let max = expected_lines.len().max(actual_lines.len());
    for index in 0..max {
        let want = expected_lines.get(index);
        let got = actual_lines.get(index);
        if want != got {
            return format!(
                "first difference at line {}:\n  expected: {:?}\n  actual:   {:?}",
                index + 1,
                want,
                got
            );
        }
    }
    "snapshots differ only in trailing whitespace".to_string()
}

/// Compare `actual` against the blessed snapshot `name`, updating the file
/// only when `UPDATE_SNAPSHOTS=1`.
fn assert_snapshot(name: &str, actual: &str) {
    let dir = snapshots_dir();
    let path = dir.join(name);
    if std::env::var("UPDATE_SNAPSHOTS").as_deref() == Ok("1") {
        fs::create_dir_all(&dir).expect("create snapshots dir");
        fs::write(&path, actual).expect("write snapshot");
        return;
    }
    let expected = fs::read_to_string(&path).unwrap_or_else(|err| {
        panic!(
            "missing snapshot {} ({err}); re-run with UPDATE_SNAPSHOTS=1",
            path.display()
        )
    });
    assert!(
        expected == actual,
        "snapshot mismatch for {}:\n{}\n\n--- actual ---\n{}",
        path.display(),
        snapshot_diff(&expected, actual),
        actual
    );
}

/// A tiny external Cargo package that depends on `du-t3` with the
/// `require-driver` feature. The package lives in a unique temporary
/// directory, copies the workspace `Cargo.lock` (so `--offline` resolves with
/// zero network access), and uses its own `CARGO_TARGET_DIR` inside that
/// directory so repeated test runs never collide.
struct RequireDriverPackage {
    root: PathBuf,
    target_dir: PathBuf,
}

impl RequireDriverPackage {
    fn new(tag: &str, source: &str) -> Self {
        let root = unique_temp_dir(tag);
        let src = root.join("src");
        fs::create_dir_all(&src).expect("create temp src dir");
        let du_t3_dir = workspace_root().join("crates/du-t3");
        let manifest = format!(
            "[package]\n\
             name = \"require_driver_fixture\"\n\
             version = \"0.0.0\"\n\
             edition = \"2024\"\n\
             \n\
             [workspace]\n\
             \n\
             [dependencies]\n\
             du-t3 = {{ path = \"{}\", features = [\"require-driver\"] }}\n",
            du_t3_dir.display()
        );
        fs::write(root.join("Cargo.toml"), manifest).expect("write temp manifest");
        fs::write(src.join("lib.rs"), source).expect("write temp source");

        let lock = workspace_root().join("Cargo.lock");
        if lock.is_file() {
            fs::copy(&lock, root.join("Cargo.lock")).expect("copy workspace Cargo.lock");
        }
        let toolchain = workspace_root().join("rust-toolchain.toml");
        if toolchain.is_file() {
            fs::copy(&toolchain, root.join("rust-toolchain.toml"))
                .expect("copy workspace rust-toolchain.toml");
        }

        let target_dir = root.join("target");
        Self { root, target_dir }
    }

    fn write_source(&self, source: &str) {
        fs::write(self.root.join("src/lib.rs"), source).expect("rewrite temp source");
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(&self.root)
            .env("CARGO_TARGET_DIR", &self.target_dir)
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("DU_T3_DRIVER")
            .env_remove("DU_T3_DRIVER_IMPL")
            .env_remove("DU_T3_DRIVER_FORCE");
        cmd
    }

    fn cargo_du_t3(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_cargo-du-t3"), args)
            .output()
            .expect("spawn cargo-du-t3")
    }

    fn cargo(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO"), args)
            .output()
            .expect("spawn cargo")
    }
}

impl Drop for RequireDriverPackage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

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
            "bad_let_bound_in_block_match.rs",
            &["[dtt] let binding `S`", "Mode::AsTrait", "Nat::AsType"],
            &["E0275", "E0271"],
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
du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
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
    zfn MissingIndexAtbInferred<T: Type, V: du_t3_corpus::Vec::AsTrait<T>>: Nat::AsTrait {
        use du_t3_corpus::Vec::intro::*;
        match V {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Zero,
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
fn surface_features_under_driver() {
    let env = Env::new();

    let passing = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: TypeCheck<T>>,
    }

    /// Inferred `match` on a parameter.
    zfn Triple<N: Nat::AsTrait>: Nat::AsTrait {
        match N {
            Nat::Zero => Nat::Zero,
            Nat::Succ<K: Nat::AsTrait> => Nat::Succ<Nat::Succ<Nat::Succ<Triple::Call<K>>>>,
        }
    }
    /// `{ let ...; match ... }` with an inferred scrutinee type on the `let`.
    zfn FlipTwice<N: Nat::AsTrait>: Mode::AsTrait {
        {
            let Once: Mode::AsTrait = IsDoubleZero::Call<N>;
            match Once {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }

    /// Inline struct literal in a constructor argument.
    zfn MakeFull<U: Unit::AsTrait>: Boxed::AsTrait<Config::AsType> {
        Boxed::Full<Config::AsType, Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 2;
            fn label() -> &'static str { "inline" }
        }>
    }

    /// `where` precondition riding every clause.
    zfn Guarded<N: Nat::AsTrait>: Mode::AsTrait
    where
        Add::Call<N, Nat::Zero>: IsDefEq<N>,
    {
        match N {
            Nat::Zero => Mode::Safe,
            Nat::Succ<K: Nat::AsTrait> => Mode::Fast,
        }
    }
}

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
pub fn checks() {
    type One = Nat::Succ<Nat::Zero>;
    type Three = Nat::Succ<Nat::Succ<One>>;
    assert_defeq::<Triple::Call<One>, Three>();
    assert_defeq::<FlipTwice::Call<Nat::Zero>, Mode::Safe>();
    assert_defeq::<Guarded::Call<One>, Mode::Fast>();
}
"#;
    let out = env.compile_inline("surface_passing", passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "surface features should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning"),
        "unexpected warnings under du-t3-driver:\n{stderr}"
    );

    let bad_let_in_block_match = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadLetBlockMatch<N: Nat::AsTrait>: Mode::AsTrait {
        {
            let S: Mode::AsTrait = Double::Call<N>;
            match S {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }
}
"#;
    let out = env.compile_inline("surface_bad_let", bad_let_in_block_match, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "bad let in a match-tailed block should fail");
    assert!(
        stderr.contains("[dtt] let binding `S`")
            && stderr.contains("Mode::AsTrait")
            && stderr.contains("Nat::AsType"),
        "expected the let binding diagnostic:\n{stderr}"
    );
    for forbidden in ["E0275", "E0271", "E0277"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2B should have preempted it):\n{stderr}"
        );
    }

    let bad_tail_scrutinee = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadTailScrutinee<N: Nat::AsTrait>: Mode::AsTrait {
        {
            let Keep: Mode::AsTrait = Mode::Safe;
            match Double::Call<N> as Mode::AsTrait {
                Mode::Fast => Keep,
                Mode::Safe => Keep,
            }
        }
    }
}
"#;
    let out = env.compile_inline("surface_bad_tail_scrut", bad_tail_scrutinee, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "ill-typed expression scrutinee in a block tail should fail"
    );
    assert!(
        stderr.contains("[dtt] match scrutinee")
            && stderr.contains("Mode::AsTrait")
            && stderr.contains("Nat::AsType"),
        "expected the scrutinee diagnostic on the block-tail match:\n{stderr}"
    );
    for forbidden in ["E0275", "E0271", "E0277"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2B should have preempted it):\n{stderr}"
        );
    }

    let incomplete_inline_literal = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: TypeCheck<T>>,
    }

    zfn MakeFull<U: Unit::AsTrait>: Boxed::AsTrait<Config::AsType> {
        Boxed::Full<Config::AsType, Config::AsTrait {
            type Tag = Mode::Safe;
        }>
    }
}
"#;
    let out = env.compile_inline(
        "surface_incomplete_inline",
        incomplete_inline_literal,
        true,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "incomplete inline struct literal should fail"
    );
    assert!(
        stderr.contains("[dtt] incomplete")
            && stderr.contains("`const MAX_RETRIES`")
            && stderr.contains("`fn label`"),
        "expected the incomplete-literal diagnostic:\n{stderr}"
    );
    assert!(
        !stderr.contains("E0046"),
        "did not expect `E0046` (Phase 2A should have preempted it):\n{stderr}"
    );

    let non_exhaustive_inferred = r#"
du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn MissingArm<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        use Mode::intro::*;
        match N {
            Nat::Zero => Mode::Fast,
        }
    }
}
"#;
    let out = env.compile_inline("surface_missing_arm", non_exhaustive_inferred, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "non-exhaustive inferred match should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match")
            && stderr.contains("missing `Succ`"),
        "expected the exhaustiveness diagnostic:\n{stderr}"
    );
}

#[test]
fn phase3_emitter_enriches_userspace_errors() {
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
        stderr.contains("error[E0271]")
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

/// Associated `zfn`s lowered inside `impl Dom { ... }` are discovered and
/// verified exactly like top-level ones: their `App` expression registers
/// with `Dtt::IsDtt<Zfn>` wherever its module is nested, so Phase 2A/2B see
/// the `Eval` arms, `_match_k::Matcher` impls, and recursive self-calls
/// of `Dom::Name` under the receiver sugar `Self`.
#[test]
fn associated_zfns_in_impl_blocks_under_driver() {
    let env = Env::new();

    let domains = r#"
    du_t3::setup!();
    use du_t3_corpus::{Mode, Nat};

    du_t3::program! {
        zenum Bool {
            Tt,
            Ff,
        }

        zenum IVec<T: Type>: <N: Nat::AsTrait> -> Type {
            INil<T> => IVec::AsTrait<T, N = Nat::Zero>,
            ICons<T, Head: TypeCheck<T>, Tail: IVec::AsTrait<T, N = NPrev>>
                => IVec::AsTrait<T, N = Nat::Succ<NPrev>>,
        }
    "#;

    let passing = format!(
        r#"{domains}
        impl Bool {{
            /// Negation on the receiver.
            zfn Not<Self>: Bool::AsTrait {{
                use Bool::intro::*;
                match Self {{
                    Tt => Ff,
                    Ff => Tt,
                }}
            }}

            /// Conjunction on the receiver, through a compute block and a
            /// nested match on a `let` binding (a sibling associated `zfn`
            /// is named through its domain: `Bool::Not`).
            zfn And<Self, Other: Bool::AsTrait>: Bool::AsTrait {{
                {{
                    let NotSelf: Bool::AsTrait = Bool::Not::Call<Self>;
                    match NotSelf {{
                        Bool::Tt => Bool::Ff,
                        Bool::Ff => Other,
                    }}
                }}
            }}
        }}

        /// A second block for the same domain: the receiver's index.
        impl<T: Type> IVec<T> {{
            zfn Length<Self>: Nat::AsTrait {{
                Self::N
            }}

            zfn IsEmpty<Self>: Mode::AsTrait {{
                use IVec::intro::*;
                match Self as IVec::AsTrait<T, N: Nat::AsTrait = Self::N> {{
                    INil<T> => Mode::Fast,
                    ICons<T, Head: TypeCheck<T>, Tail: IVec::AsTrait<T>> => Mode::Safe,
                }}
            }}
        }}
    }}

    fn assert_defeq<L: IsDefEq<R>, R: Eval>() {{}}
    pub fn checks() {{
        assert_defeq::<Bool::Not::Call<Bool::Tt>, Bool::Ff>();
        assert_defeq::<Bool::Not::Call<Bool::Ff>, Bool::Tt>();
        assert_defeq::<Bool::And::Call<Bool::Tt, Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::And::Call<Bool::Tt, Bool::Ff>, Bool::Ff>();
        assert_defeq::<Bool::And::Call<Bool::Ff, Bool::Tt>, Bool::Ff>();
        type INat = IVec::ICons<Nat::AsType, Nat::Zero, IVec::INil<Nat::AsType>>;
        assert_defeq::<IVec::Length::Call<Nat::AsType, INat>, Nat::Succ<Nat::Zero>>();
        assert_defeq::<IVec::IsEmpty::Call<Nat::AsType, IVec::INil<Nat::AsType>>, Mode::Fast>();
        assert_defeq::<IVec::IsEmpty::Call<Nat::AsType, INat>, Mode::Safe>();
    }}
    "#
    );
    let out = env.compile_inline("assoc_passing", &passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "associated zfn program should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning"),
        "unexpected warnings under du-t3-driver:\n{stderr}"
    );

    let missing_arm = format!(
        r#"{domains}
        impl Bool {{
            zfn MissingArm<Self>: Bool::AsTrait {{
                use Bool::intro::*;
                match Self {{
                    Tt => Ff,
                }}
            }}
        }}
    }}
    "#
    );
    let out = env.compile_inline("assoc_missing_arm", &missing_arm, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "an associated zfn with a missing arm should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match") && stderr.contains("missing `Ff`"),
        "expected the exhaustiveness diagnostic on the associated zfn:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }

    let missing_atb = format!(
        r#"{domains}
        impl<T: Type> IVec<T> {{
            zfn MissingIndex<Self>: Mode::AsTrait {{
                use IVec::intro::*;
                match Self {{
                    INil<T> => Mode::Fast,
                    ICons<T, Head: TypeCheck<T>, Tail: IVec::AsTrait<T>> => Mode::Safe,
                }}
            }}
        }}
    }}
    "#
    );
    let out = env.compile_inline("assoc_missing_atb", &missing_atb, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "an indexed receiver matched without its `N = ...` binding should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain")
            && stderr.contains("must explicitly bind index `N`"),
        "expected the ATB diagnostic on the associated zfn:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }

    let non_terminating = format!(
        r#"{domains}
        impl Bool {{
            /// The recursive call passes the receiver through unchanged.
            zfn Spin<Self>: Bool::AsTrait {{
                Spin::Call<Self>
            }}
        }}
    }}
    "#
    );
    let out = env.compile_inline("assoc_nonterm", &non_terminating, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "a non-terminating associated zfn should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] potential non-termination in `Bool::Spin`"),
        "expected the termination diagnostic on the associated zfn:\n{stderr}"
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

    let plain_guard = r#"
#[cfg(du_t3_driver)]
compile_error!("non-du-t3 crate must not go through du-t3-driver-impl");

pub const DRIVER_ACTIVE: bool = cfg!(du_t3_driver);
"#;
    let file = env.out_dir.join("wrapper_plain_check.rs");
    fs::write(&file, plain_guard).expect("write plain cfg check");
    let out_file = env.out_dir.join("libwrapper_plain_check.rmeta");
    let out = Command::new(&env.driver)
        .arg("rustc")
        .arg("--edition=2024")
        .arg("--crate-type=lib")
        .arg("--crate-name=wrapper_plain_check")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(&out_file)
        .arg(&file)
        .env("DU_T3_DRIVER_IMPL", "/nonexistent/du-t3-driver-impl")
        .output()
        .expect("spawn wrapper plain compile");
    assert!(
        out.status.success(),
        "non-du-t3 crate must pass straight through to plain rustc:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let cfg_guard = r#"
#[cfg(not(du_t3_driver))]
compile_error!("du_t3_driver cfg was not injected!");

pub const DRIVER_ACTIVE: bool = cfg!(du_t3_driver);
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
        .arg("-L")
        .arg(format!("dependency={}", env.deps_dir.display()))
        .arg("--extern")
        .arg(format!("du_t3={}", env.kernel_rlib.display()))
        .arg(&file)
        .output()
        .expect("spawn wrapper compile");
    assert!(
        out.status.success(),
        "du-t3 crate must dispatch to the driver with cfg(du_t3_driver):\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let file = env.out_dir.join("wrapper_force_check.rs");
    fs::write(&file, cfg_guard).expect("write force cfg check");
    let out_file = env.out_dir.join("libwrapper_force_check.rmeta");
    let out = Command::new(&env.driver)
        .arg("rustc")
        .arg("--edition=2024")
        .arg("--crate-type=lib")
        .arg("--crate-name=wrapper_force_check")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(&out_file)
        .arg(&file)
        .env("DU_T3_DRIVER_FORCE", "1")
        .output()
        .expect("spawn forced wrapper compile");
    assert!(
        out.status.success(),
        "DU_T3_DRIVER_FORCE=1 must dispatch to the driver with cfg(du_t3_driver):\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let facade = workspace_root().join("crates/du-t3/src/lib.rs");
    let require_rlib = env.out_dir.join("libdu_t3_require_driver.rlib");
    let build = Command::new(&rustc)
        .arg("--edition=2024")
        .arg("--crate-type=rlib")
        .arg("--crate-name=du_t3")
        .arg("--cfg")
        .arg("feature=\"require-driver\"")
        .arg("-o")
        .arg(&require_rlib)
        .arg("-L")
        .arg(format!("dependency={}", env.deps_dir.display()))
        .arg("--extern")
        .arg(format!("du_t3_core={}", env.core_rlib.display()))
        .arg("--extern")
        .arg(format!("du_t3_macros={}", env.macros_lib.display()))
        .arg("--extern")
        .arg(format!("du_t3_builtins={}", env.builtins_lib.display()))
        .arg(&facade)
        .output()
        .expect("compile du-t3 with require-driver");
    assert!(
        build.status.success(),
        "failed to build the require-driver facade:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let fixture = r#"
du_t3::setup!();

pub fn ok() {}
"#;
    let fixture_file = env.out_dir.join("require_driver_fixture.rs");
    fs::write(&fixture_file, fixture).expect("write require-driver fixture");

    let plain_out = Command::new(&rustc)
        .arg("--edition=2024")
        .arg("--crate-type=lib")
        .arg("--crate-name=require_driver_plain")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(env.out_dir.join("librequire_driver_plain.rmeta"))
        .arg("-L")
        .arg(format!("dependency={}", env.deps_dir.display()))
        .arg("--extern")
        .arg(format!("du_t3={}", require_rlib.display()))
        .arg(&fixture_file)
        .output()
        .expect("compile require-driver fixture under plain rustc");
    let stderr = String::from_utf8_lossy(&plain_out.stderr);
    assert!(
        !plain_out.status.success(),
        "the require-driver fixture must fail under plain rustc"
    );
    assert!(
        stderr.contains("du-t3 feature `require-driver` is enabled"),
        "unexpected stderr under plain rustc:\n{stderr}"
    );

    let driver_out = Command::new(&env.driver)
        .arg("--edition=2024")
        .arg("--crate-type=lib")
        .arg("--crate-name=require_driver_ok")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(env.out_dir.join("librequire_driver_ok.rmeta"))
        .arg("-L")
        .arg(format!("dependency={}", env.deps_dir.display()))
        .arg("--extern")
        .arg(format!("du_t3={}", require_rlib.display()))
        .arg(&fixture_file)
        .output()
        .expect("compile require-driver fixture under du-t3-driver");
    let stderr = String::from_utf8_lossy(&driver_out.stderr);
    assert!(
        driver_out.status.success(),
        "the require-driver fixture must compile under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics under du-t3-driver:\n{stderr}"
    );
}

/// The shim never invokes `du-t3-driver-impl` for a crate that does not link
/// `du_t3`: even with `DU_T3_DRIVER_IMPL` pointing at a nonexistent binary and
/// `DU_T3_DRIVER_FORCE` absent, a plain Rust crate compiles cleanly through
/// the shim and `cfg!(du_t3_driver)` stays false.
#[test]
fn shim_passthrough_non_du_t3_crate() {
    let env = Env::new();

    let source = r#"
#[cfg(du_t3_driver)]
compile_error!("a non-du-t3 crate must not receive --cfg du_t3_driver");

pub const DRIVER_ACTIVE: bool = cfg!(du_t3_driver);
"#;
    let file = env.out_dir.join("shim_passthrough_plain.rs");
    fs::write(&file, source).expect("write plain shim fixture");
    let out_file = env.out_dir.join("libshim_passthrough_plain.rmeta");
    let out = Command::new(&env.driver)
        .arg("rustc")
        .arg("--edition=2024")
        .arg("--crate-type=lib")
        .arg("--crate-name=shim_passthrough_plain")
        .arg("--emit=metadata")
        .arg("-o")
        .arg(&out_file)
        .arg(&file)
        .env("DU_T3_DRIVER_IMPL", "/nonexistent/du-t3-driver-impl")
        .output()
        .expect("spawn shim passthrough compile");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "a non-du-t3 crate must compile through the shim without the impl binary:\n{stderr}"
    );
    assert!(
        !stderr.contains("[dtt]"),
        "the shim must not report an impl error for a non-du-t3 crate:\n{stderr}"
    );
}

/// Full `cargo du-t3 check` flow against an external Cargo package that
/// depends on `du-t3` with `features = ["require-driver"]`.
#[test]
fn cargo_du_t3_check_e2e() {
    const VALID: &str = r#"
du_t3::setup!();

du_t3::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }
}

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

pub fn check() {
    assert_defeq::<Nat::Zero, Nat::Zero>();
    assert_defeq::<Nat::Succ<Nat::Zero>, Nat::Succ<Nat::Zero>>();
}
"#;
    const NON_EXHAUSTIVE: &str = r#"
du_t3::setup!();

du_t3::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    /// A deliberately non-exhaustive match: the `Succ` arm is missing.
    zfn OnlyZero<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N {
            Zero => Zero,
        }
    }
}
"#;

    let pkg = RequireDriverPackage::new("cargo-du-t3-e2e", VALID);

    let out = pkg.cargo_du_t3(&["du-t3", "check", "--offline"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "cargo du-t3 check must succeed on a valid require-driver crate:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics on a valid crate under cargo du-t3:\n{stderr}"
    );

    let out = pkg.cargo(&["check", "--offline"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "plain cargo check must fail for a require-driver crate without the driver"
    );
    assert!(
        stderr.contains("du-t3 feature `require-driver` is enabled"),
        "expected the require-driver diagnostic under plain cargo:\n{stderr}"
    );

    pkg.write_source(NON_EXHAUSTIVE);
    let out = pkg.cargo_du_t3(&["du-t3", "check", "--offline"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "a non-exhaustive match must fail under cargo du-t3 check"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match"),
        "expected the exhaustiveness diagnostic under cargo du-t3:\n{stderr}"
    );
    assert!(
        !stderr.contains("E0046"),
        "the driver must preempt E0046:\n{stderr}"
    );
}

/// The standard library itself is written in `du_t3::program!`, so every one
/// of its domains and operations is discovered and verified by the driver:
/// exhaustiveness, strict arm bounds, explicit ATB index bindings, the closed
/// world, Size-Change Termination (including `Reverse`, which recurses through
/// `Snoc`, and `Index`, which recurses on its `Fin` index), and the Phase 2B
/// solver checks. It must compile cleanly, with no diagnostic at all.
#[test]
fn std_compiles_cleanly_under_driver() {
    let env = Env::new();
    let out = env.compile_std();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "du-t3-std failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for du-t3-std under du-t3-driver:\n{stderr}"
    );
}

/// Stateful `zstruct` runtime methods (`&self`, `&mut self`, default bodies,
/// `AsDynTrait`) and lifetime-parameterized `zenum` / `zstruct` / `decl zfn` /
/// `zfn` compile cleanly under `du-t3-driver`, with no diagnostic at all.
#[test]
fn stateful_zstruct_and_lifetimes_under_driver() {
    let env = Env::new();

    let passing = r#"
du_t3::setup!();
use du_t3_corpus::{BorrowOp, Borrowed, BorrowedList, Handler, Nat};

struct Counter;
impl Handler::Interface for Counter {
    const ID: usize = 1;
    fn kind() -> &'static str { "counter" }
    fn bump(&mut self, by: usize) -> usize { by }
    fn consume(self) -> usize { 0 }
}

fn check_stateful() {
    use Handler::AsTrait as _;
    let mut h = Handler::Data::new(Counter);
    let _ = h.describe();
    let _ = h.label();
    let _ = h.bump(2);
    let dyn_h: &dyn Handler::AsDynTrait = &h;
    let _ = dyn_h.label();
}

struct StrRef<'a>(&'a str);
impl<'a> Borrowed::Interface<'a> for StrRef<'a> {
    fn get(&self) -> &'a str { self.0 }
}

du_t3::program! {
    /// The length of a lifetime-parameterized borrowed list.
    zfn BorrowLen<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait {
        use BorrowedList::intro::*;
        match L as BorrowedList::AsTrait<'a> {
            BNil<'a> => Nat::Zero,
            BCons<'a, Head: Nat::AsTrait, Tail: BorrowedList::AsTrait<'a>> =>
                Nat::Succ<BorrowLen::Call<'a, Tail>>,
        }
    }

    /// A lifetime-carrying `decl zfn` implementation via ad-hoc attachment.
    zfn BorrowOpImpl<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait {
        BorrowLen::Call<'a, L>
    }
    impl<'a, L: BorrowedList::AsTrait<'a>> BorrowOpImpl<'a, L> as BorrowOp<'a>(L);
}

type BOne = BorrowedList::BCons<'static, Nat::Zero, BorrowedList::BNil<'static>>;

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
pub fn checks() {
    use Borrowed::AsTrait as _;
    check_stateful();
    assert_defeq::<BorrowLen::Call<'static, BOne>, Nat::Succ<Nat::Zero>>();
    assert_defeq::<BorrowOp::Call<'static, BorrowOp::Lambda<'static, BorrowOpImpl::AsTerm>, BOne>, Nat::Succ<Nat::Zero>>();
    let owned = String::from("borrowed");
    let record = Borrowed::Data::new(StrRef(owned.as_str()));
    let _ = record.len();
}
"#;
    let out = env.compile_inline("stateful_lifetime_passing", passing, true);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "stateful zstruct and lifetimes should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics under du-t3-driver:\n{stderr}"
    );
}

/// A downstream crate uses the standard library through the facade
/// `du_t3::std`: its literal macros, its associated operations, and matches
/// on its upstream domains (including the indexed `Vec` with an explicit
/// `N = ...` binding) all pass the driver's checks.
#[test]
fn std_downstream_crate_under_driver() {
    let env = Env::new();

    let passing = r#"
du_t3::setup!();
use du_t3::std::{TBool, TFin, TList, TNat, TOption, TPair, TResult, TVec};

du_t3::program! {
    /// The sum of a downstream vector of natural numbers.
    zfn Total<V: TVec::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<TNat::AsType, N: TNat::AsTrait = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::AsTrait, Tail: TVec::AsTrait<TNat::AsType>> =>
                TNat::Add::Call<Head, Total::Call<Tail>>,
        }
    }
}

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
pub fn checks() {
    type Two = TNat::lit!(2);
    type Three = TNat::lit!(3);
    assert_defeq::<TNat::Add::Call<Two, Three>, TNat::lit!(5)>();
    assert_defeq::<TNat::Mul::Call<Two, Three>, TNat::lit!(6)>();
    assert_defeq::<TNat::Sub::Call<TNat::lit!(5), Two>, Three>();
    assert_defeq::<TNat::Lt::Call<Two, Three>, TBool::True>();
    assert_defeq::<TNat::EqNat::Call<Two, Two>, TBool::True>();

    type Evens = TList::lit![TNat::AsType; TNat::Zero, Two];
    assert_defeq::<TList::Reverse::Call<TNat::AsType, Evens>, TList::lit![TNat::AsType; Two, TNat::Zero]>();

    type Ab = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8)];
    type Ba = TVec::lit![TNat::AsType; TNat::lit!(8), TNat::lit!(9)];
    assert_defeq::<TVec::Reverse::Call<TNat::AsType, Ab>, Ba>();
    assert_defeq::<TVec::Index::Call<TNat::AsType, Ab, TFin::lit!(1 below 2)>, TNat::lit!(8)>();
    assert_defeq::<TVec::Index::Call<TNat::AsType, Ba, TFin::lit!(1 below 2)>, TNat::lit!(9)>();
    assert_defeq::<
        TVec::Index::Call<TNat::AsType, TVec::Append::Call<TNat::AsType, Ab, Ba>, TFin::lit!(2 below 4)>,
        TNat::lit!(8),
    >();
    assert_defeq::<Total::Call<Ab>, TNat::lit!(17)>();

    assert_defeq::<TOption::IsSome::Call<TNat::AsType, TOption::Some<TNat::AsType, Two>>, TBool::True>();
    assert_defeq::<TOption::UnwrapOr::Call<TNat::AsType, TOption::None<TNat::AsType>, Two>, Two>();
    assert_defeq::<
        TResult::IsOk::Call<TNat::AsType, TBool::AsType, TResult::Err<TNat::AsType, TBool::AsType, TBool::True>>,
        TBool::False,
    >();

    type Vec1 = TVec::lit![TNat::AsType; One];
    type Vec3 = TVec::lit![TNat::AsType; Three];
    type PairNat = TPair::AsType<TNat::AsType, TNat::AsType>;
    type Zipped = TVec::Zip::Call<TNat::AsType, TNat::AsType, Vec3, Vec1>;
    type ZHead = TVec::Head::Call<PairNat, TNat::Zero, Zipped>;
    type Swapped = TPair::Swap::Call<TNat::AsType, TNat::AsType, ZHead>;
    assert_defeq::<TPair::Fst<TNat::AsType, TNat::AsType, Swapped>, Three>();
    assert_defeq::<TPair::Snd<TNat::AsType, TNat::AsType, Swapped>, One>();
}
type One = TNat::Succ<TNat::Zero>;
"#;
    let out = env.compile_inline("std_downstream_passing", passing, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "downstream use of du_t3::std should compile cleanly under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for downstream use of du_t3::std:\n{stderr}"
    );

    let missing_arm = r#"
du_t3::setup!();
use du_t3::std::{TNat, TOption};

du_t3::program! {
    zfn Partial<O: TOption::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TOption::intro::*;
        match O as TOption::AsTrait<TNat::AsType> {
            Some<TNat::AsType, Val: TNat::AsTrait> => Val,
        }
    }
}
"#;
    let out = env.compile_inline("std_downstream_missing_arm", missing_arm, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "a non-exhaustive match on du_t3::std::TOption should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] non-exhaustive match") && stderr.contains("missing `None`"),
        "expected the exhaustiveness diagnostic on the upstream Option domain:\n{stderr}"
    );
    for forbidden in ["E0046", "E0275"] {
        assert!(
            !stderr.contains(forbidden),
            "did not expect `{forbidden}` (Phase 2A should have preempted it):\n{stderr}"
        );
    }

    let missing_atb = r#"
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zfn Length<V: TVec::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<TNat::AsType> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::AsTrait, Tail: TVec::AsTrait<TNat::AsType>> => TNat::Zero,
        }
    }
}
"#;
    let out = env.compile_inline("std_downstream_missing_atb", missing_atb, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "omitting `N = ...` on a match over du_t3::std::TVec should fail under du-t3-driver"
    );
    assert!(
        stderr.contains("[dtt] match on indexed domain") && stderr.contains("must explicitly bind index `N`"),
        "expected the ATB diagnostic on the upstream Vec domain:\n{stderr}"
    );
}

/// The `examples/tensor` showcase expresses its shape algebra in
/// `du_t3::program!` over `du_t3::std`'s `TList`, `TNat`, and `TBool`, and its
/// runtime storage in plain Rust (`TensorBuf::Data`, `DenseTensor`, matrix
/// kernels). Every emitted module and every runtime helper must compile
/// cleanly under `du-t3-driver`, with no warning and no `[dtt]` diagnostic.
#[test]
fn showcase_tensor_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/tensor/src/lib.rs");
    let out = env.compile("du_t3_example_tensor_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/tensor failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/tensor under du-t3-driver:\n{stderr}"
    );
}

/// The `examples/protocol` showcase indexes a protocol handle by a phase and a
/// credit count, computes `CanSend` / `IsClosed` / `Grant` over those indices,
/// and drives a lifetime-parameterized `zstruct` transport. Every emitted
/// module must compile cleanly under `du-t3-driver`, with no warning and no
/// `[dtt]` diagnostic.
#[test]
fn showcase_protocol_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/protocol/src/lib.rs");
    let out = env.compile("du_t3_example_protocol_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/protocol failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/protocol under du-t3-driver:\n{stderr}"
    );
}

/// The `examples/bytecode` showcase indexes every instruction by its operand
/// stack depth before and after execution, composes programs through `Seq`
/// only at matching depths, and drives a stateful `Executable` record plus the
/// `Chunk` runtime. Every emitted module must compile cleanly under
/// `du-t3-driver`, with no warning and no `[dtt]` diagnostic.
#[test]
fn showcase_bytecode_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/bytecode/src/lib.rs");
    let out = env.compile("du_t3_example_bytecode_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/bytecode failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/bytecode under du-t3-driver:\n{stderr}"
    );
}

/// The `examples/registry` showcase computes each table's row width and
/// nullable-column count from a `TVec` schema of `ColSpec` records, indexes
/// runtime columns through bounded `TFin` indices, and dispatches a
/// heterogeneous `Vec<Box<dyn ColSpec::AsDynTrait>>`. Every emitted module and
/// every runtime helper must compile cleanly under `du-t3-driver`, with no
/// warning and no `[dtt]` diagnostic.
#[test]
fn showcase_registry_compiles_cleanly_under_driver() {
    let env = Env::new();
    let src = workspace_root().join("examples/registry/src/lib.rs");
    let out = env.compile("du_t3_example_registry_driver_check", &src, false);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "examples/registry failed under du-t3-driver:\n{stderr}"
    );
    assert!(
        !stderr.contains("warning") && !stderr.contains("[dtt]"),
        "unexpected diagnostics for examples/registry under du-t3-driver:\n{stderr}"
    );
}

/// The inline fixture for the missing-ATB snapshot and JSON tests.
const MISSING_ATB_VEC_FIXTURE: &str = r#"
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
const SCT_MUTUAL_CYCLE_FIXTURE: &str = r#"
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
const LITERAL_FOLD_FIXTURE: &str = r#"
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

/// An inline fixture whose body returns a `Fn1` application projection from a
/// mismatched function, so Phase 2B renders it through the driver-gated
/// `pretty_ty` in exact surface argument order.
const FN1_APPLY_FIXTURE: &str = r#"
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
/// Phase 3 `AssertEq` enrichment.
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

/// In-process structured diagnostics: repeated worker-thread `rustc_driver`
/// runs, full-field `serde` round-tripping, and end-to-end `pretty_ty` folding
/// (including exact `Fn1::Apply<...>` surface argument order).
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
            .is_some_and(|expected| expected.contains("Mode::AsTrait")),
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
        bad_let.message.contains("Double::Call<N>"),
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
    for term in [expected, found] {
        assert!(
            !term.contains("::intro::") && !term.contains("::formation::"),
            "pretty term still contains ABI segments: {term}"
        );
    }
    assert!(
        expected.contains("Cons<AsType, Zero") && found.contains("Succ<Succ<Zero>>") && expected != found,
        "expected distinct normalized list terms in IsDefEq diagnostic: expected={expected}, found={found}"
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

    let file = env.out_dir.join("proc_fn1_apply.rs");
    fs::write(&file, FN1_APPLY_FIXTURE).expect("write Fn1 apply fixture");
    let args = env.compile_args("proc_fn1_apply", &file, true);
    let (ok, diags) = du_t3_driver::run_collecting(&args);
    assert!(!ok, "Fn1 apply fixture should fail in-process");
    assert!(
        diags.iter().any(|diag| {
            diag.message
                .contains("TFn::Call<T, U, F, Head>")
        }),
        "pretty_ty must render `TFn::Call<T, U, F, Head>` in exact surface order: {diags:?}"
    );
}
