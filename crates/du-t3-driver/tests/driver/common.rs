//! Shared driver test harness: artifact discovery, `Env`, snapshot
//! normalization, and the temporary `RequireDriverPackage` fixture.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

/// Anchor workspace crates so Cargo builds `du_t3`, `du_t3_macros`, and
/// `du_t3_corpus` into `target/debug/deps` before this test runs (which also
/// builds the kernel `du_t3_core` and the `du_t3_builtins` proc-macro crate
/// that the facade links). The re-exported `du_t3::program!` reaches the
/// proc-macro crate through the facade, so this crate needs no direct
/// dependency on `du-t3-macros`.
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
pub(crate) struct Env {
    pub(crate) driver: PathBuf,
    pub(crate) deps_dir: PathBuf,
    /// The `du_t3` facade rlib; the `du_t3_core` kernel rlib and the
    /// `du_t3_builtins` proc-macro library it links are found through
    /// `-L dependency=<deps_dir>`.
    pub(crate) kernel_rlib: PathBuf,
    pub(crate) macros_lib: PathBuf,
    pub(crate) corpus_rlib: PathBuf,
    /// The direct dependencies of the `du-t3` crate (the kernel rlib and the
    /// two proc-macro libraries), used to compile `du_t3` (including
    /// `du_t3::std`) under the driver exactly as Cargo does.
    pub(crate) core_rlib: PathBuf,
    pub(crate) builtins_lib: PathBuf,
    pub(crate) out_dir: PathBuf,
}

impl Env {
    pub(crate) fn new() -> Self {
        anchor_deps();
        let driver = PathBuf::from(env!("CARGO_BIN_EXE_cargo-du-t3"));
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

    /// Compile the sources of `du-t3` (with `feature="std"`) under
    /// `du-t3-driver` against the crate's own direct dependencies, so every
    /// domain and operation of `du_t3::std` passes the driver's Phase 2A/2B
    /// checks.
    pub(crate) fn compile_std(&self) -> Output {
        let src = workspace_root().join("crates/du-t3/src/lib.rs");
        let out_file = self.out_dir.join("libdu_t3_std_driver_check.rmeta");
        Command::new(&self.driver)
            .arg("rustc")
            .arg("--edition=2024")
            .arg("--crate-type=lib")
            .arg("--crate-name=du_t3")
            .arg("--cfg")
            .arg("feature=\"std\"")
            .arg("--check-cfg=cfg(feature, values(\"std\", \"require-driver\"))")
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
            .expect("spawn du-t3-driver for du-t3::std")
    }

    /// Build the plain `rustc` argument vector for `src_file`, linking
    /// `du_t3`, `du_t3_macros`, and optionally `du_t3_corpus`.
    pub(crate) fn compile_args(
        &self,
        crate_name: &str,
        src_file: &Path,
        with_corpus: bool,
    ) -> Vec<String> {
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

    /// Build the `cargo-du-t3` wrapper command for `src_file`.
    pub(crate) fn compile_command(
        &self,
        crate_name: &str,
        src_file: &Path,
        with_corpus: bool,
    ) -> Command {
        let mut cmd = Command::new(&self.driver);
        cmd.arg("rustc");
        cmd.args(self.compile_args(crate_name, src_file, with_corpus));
        cmd
    }

    /// Compile `src_file` with `du-t3-driver`.
    pub(crate) fn compile(&self, crate_name: &str, src_file: &Path, with_corpus: bool) -> Output {
        self.compile_command(crate_name, src_file, with_corpus)
            .output()
            .expect("spawn du-t3-driver")
    }

    /// Write an inline Rust fixture to `out_dir` and compile it with
    /// `du-t3-driver`.
    pub(crate) fn compile_inline(&self, crate_name: &str, code: &str, with_corpus: bool) -> Output {
        let file = self.out_dir.join(format!("{crate_name}.rs"));
        fs::write(&file, code).expect("write inline fixture");
        self.compile(crate_name, &file, with_corpus)
    }
}

/// Workspace root directory.
pub(crate) fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

/// Create a unique temporary directory for a test fixture.
pub(crate) fn unique_temp_dir(tag: &str) -> PathBuf {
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
pub(crate) fn normalize_stderr(raw: &str, workspace: &Path, out_dir: &Path) -> String {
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
pub(crate) fn assert_snapshot(name: &str, actual: &str) {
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
pub(crate) struct RequireDriverPackage {
    root: PathBuf,
    target_dir: PathBuf,
}

impl RequireDriverPackage {
    pub(crate) fn new(tag: &str, source: &str) -> Self {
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

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn write_source(&self, source: &str) {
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

    pub(crate) fn cargo_du_t3(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_cargo-du-t3"), args)
            .output()
            .expect("spawn cargo-du-t3")
    }

    pub(crate) fn cargo(&self, args: &[&str]) -> Output {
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
