//! Failing-compilation corpus runner: compiles every `.rs` fixture under
//! `tests/ui/` against the freshly built `du_t3` facade, `du_t3_macros`, and
//! `du_t3_corpus` crates using the pinned `rustc` toolchain and asserts that
//! every fixture fails with its declared error codes and diagnostic substrings
//! (`//! EXPECT_ERROR:` / `//! EXPECT_SUBSTRING:`), and that no `//! EXPECT_ABSENT:`
//! error code appears.
//!
//! Only the facade is passed with `--extern`; the kernel (`du_t3_core`) and
//! the builtin proc-macro library (`du_t3_builtins`) that it links are found
//! through `-L dependency=<deps dir>`, exactly as a downstream build finds
//! the transitive dependencies of `du-t3`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

/// Anchor `du_t3`, `du_t3_macros`, and `du_t3_corpus` so Cargo always builds
/// all three artifacts into `target/.../deps` before running this test binary
/// (building `du_t3` also builds `du_t3_core` and `du_t3_builtins` into the
/// same directory). The re-exported `du_t3::program!` reaches the proc-macro
/// crate through the facade, so this crate needs no direct dependency on
/// `du-t3-macros`.
fn anchor_workspace_crates() {
    du_t3::program! {};
    let _ = core::mem::size_of::<du_t3::Unit::AsType>();
    let _ = core::mem::size_of::<du_t3_corpus::Nat::Zero>();
}

/// Collect all directories that may hold compiled crate artifacts: either
/// `deps_dir` alone (Cargo <= 1.101 `target/<profile>/deps`) or every
/// `<profile>/build/<pkg>/<hash>/out` directory (Cargo 1.102+ new layout).
fn collect_artifact_dirs(deps_dir: &Path) -> Vec<PathBuf> {
    if deps_dir.file_name().is_some_and(|n| n == "deps") {
        return vec![deps_dir.to_path_buf()];
    }
    let mut dirs = vec![deps_dir.to_path_buf()];
    if let Some(build_dir) = deps_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
    {
        if build_dir.file_name().is_some_and(|n| n == "build") {
            if let Ok(pkgs) = fs::read_dir(build_dir) {
                for pkg in pkgs.flatten() {
                    if let Ok(hashes) = fs::read_dir(pkg.path()) {
                        for hash in hashes.flatten() {
                            let out = hash.path().join("out");
                            if out.is_dir() {
                                dirs.push(out);
                            }
                        }
                    }
                }
            }
        }
    }
    dirs
}

/// Find the most recently modified file across `dirs` whose filename starts
/// with `prefix` and ends with `suffix`.
fn find_artifact(dirs: &[PathBuf], prefix: &str, suffix: &str) -> PathBuf {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for dir in dirs {
        for entry in fs::read_dir(dir).expect("read artifact dir") {
            let entry = entry.expect("dir entry");
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            if name_str.starts_with(prefix) && name_str.ends_with(suffix) {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if best.as_ref().is_none_or(|(t, _)| mtime >= *t) {
                    best = Some((mtime, entry.path()));
                }
            }
        }
    }
    best.unwrap_or_else(|| panic!("missing artifact {prefix}*{suffix} in {dirs:?}"))
        .1
}

/// Expected error directives parsed from a fixture's `//!` header lines.
struct Expectations {
    /// Expected rustc error codes (`E0046`, `E0277`, etc.).
    errors: Vec<String>,
    /// Expected verbatim substrings in `rustc` stderr.
    substrings: Vec<String>,
    /// rustc error codes that must NOT appear in `rustc` stderr (e.g. a
    /// solver overflow that a lowering was meant to avoid).
    absent: Vec<String>,
}

/// Parse `//! EXPECT_ERROR:`, `//! EXPECT_SUBSTRING:`, and
/// `//! EXPECT_ABSENT:` directives.
fn parse_expectations(src: &str) -> Expectations {
    let mut errors = Vec::new();
    let mut substrings = Vec::new();
    let mut absent = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if let Some(code) = trimmed.strip_prefix("//! EXPECT_ERROR:") {
            errors.push(code.trim().to_string());
        } else if let Some(sub) = trimmed.strip_prefix("//! EXPECT_SUBSTRING:") {
            substrings.push(sub.trim().to_string());
        } else if let Some(code) = trimmed.strip_prefix("//! EXPECT_ABSENT:") {
            absent.push(code.trim().to_string());
        }
    }
    Expectations {
        errors,
        substrings,
        absent,
    }
}

#[test]
fn failing_corpus() {
    anchor_workspace_crates();

    let exe = std::env::current_exe().expect("current test exe");
    let deps_dir = exe
        .parent()
        .expect("deps dir containing integration test binary");

    let artifact_dirs = collect_artifact_dirs(deps_dir);
    let prefer_rmeta = |rlib: PathBuf| {
        let rmeta = rlib.with_extension("rmeta");
        if rmeta.is_file() { rmeta } else { rlib }
    };
    let kernel_rlib = prefer_rmeta(find_artifact(&artifact_dirs, "libdu_t3-", ".rlib"));
    let macros_ext = if cfg!(target_os = "macos") {
        ".dylib"
    } else if cfg!(target_os = "windows") {
        ".dll"
    } else {
        ".so"
    };
    let macros_lib = find_artifact(&artifact_dirs, "libdu_t3_macros-", macros_ext);
    let corpus_rlib = prefer_rmeta(find_artifact(&artifact_dirs, "libdu_t3_corpus-", ".rlib"));

    let ui_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui");
    let mut fixtures: Vec<PathBuf> = fs::read_dir(&ui_dir)
        .expect("read tests/ui")
        .map(|e| e.expect("ui entry").path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "rs"))
        .collect();
    fixtures.sort();
    assert!(
        !fixtures.is_empty(),
        "expected failing fixtures in {}",
        ui_dir.display()
    );

    let out_dir = std::env::temp_dir().join("du-t3-corpus-ui-out");
    fs::create_dir_all(&out_dir).expect("create temp output dir");

    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let mut failures = Vec::new();

    for fixture in &fixtures {
        let src = fs::read_to_string(fixture).expect("read fixture");
        let exp = parse_expectations(&src);
        assert!(
            !exp.errors.is_empty() || !exp.substrings.is_empty(),
            "fixture {} must declare at least one EXPECT_ERROR or EXPECT_SUBSTRING",
            fixture.display()
        );

        let stem = fixture
            .file_stem()
            .and_then(|s| s.to_str())
            .expect("fixture file stem");
        let out_file = out_dir.join(format!("libui_{stem}.rmeta"));

        let mut cmd = Command::new(&rustc);
        if std::env::var("RUSTFLAGS")
            .unwrap_or_default()
            .contains("-Znext-solver")
        {
            cmd.arg("-Znext-solver");
        }
        cmd.arg("--edition=2024")
            .arg("--crate-type=lib")
            .arg(format!("--crate-name=ui_{stem}"))
            .arg("--emit=metadata")
            .arg("-o")
            .arg(&out_file);
        for d in &artifact_dirs {
            cmd.arg("-L").arg(format!("dependency={}", d.display()));
        }
        let output = cmd
            .arg("--extern")
            .arg(format!("du_t3={}", kernel_rlib.display()))
            .arg("--extern")
            .arg(format!("du_t3_macros={}", macros_lib.display()))
            .arg("--extern")
            .arg(format!("du_t3_corpus={}", corpus_rlib.display()))
            .arg(fixture)
            .output()
            .expect("spawn rustc");

        let stderr = String::from_utf8_lossy(&output.stderr);

        if output.status.success() {
            failures.push(format!(
                "{}: unexpectedly compiled successfully!",
                fixture.display()
            ));
            continue;
        }

        for code in &exp.errors {
            let matched = code
                .split('|')
                .map(str::trim)
                .any(|c| stderr.contains(&format!("error[{c}]")));
            if !matched {
                failures.push(format!(
                    "{}: expected `error[{code}]` in stderr.\n--- stderr ---\n{stderr}",
                    fixture.display()
                ));
            }
        }
        for sub in &exp.substrings {
            if !stderr.contains(sub) {
                failures.push(format!(
                    "{}: expected substring `{sub}` in stderr.\n--- stderr ---\n{stderr}",
                    fixture.display()
                ));
            }
        }
        for code in &exp.absent {
            let needle = format!("error[{code}]");
            if stderr.contains(&needle) {
                failures.push(format!(
                    "{}: did not expect `{needle}` in stderr.\n--- stderr ---\n{stderr}",
                    fixture.display()
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "failing corpus mismatches ({}/{}):\n\n{}",
        failures.len(),
        fixtures.len(),
        failures.join("\n\n")
    );
}
