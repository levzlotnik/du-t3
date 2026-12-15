//! Shared in-process driver test harness: artifact discovery, `Env`, and inline
//! fixtures for `du_t3_driver::run_collecting` / `run_with_program`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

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

/// Anchor workspace crates so Cargo builds `du_t3`, `du_t3_macros`, and
/// `du_t3_corpus` into `target/debug/deps` before this test runs.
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

/// Resolved paths for invoking `du_t3_driver` in-process against workspace artifacts.
pub(crate) struct Env {
    pub(crate) deps_dir: PathBuf,
    pub(crate) kernel_rlib: PathBuf,
    pub(crate) macros_lib: PathBuf,
    pub(crate) corpus_rlib: PathBuf,
    pub(crate) out_dir: PathBuf,
}

impl Env {
    pub(crate) fn new() -> Self {
        anchor_deps();
        let exe = std::env::current_exe().expect("current test exe");
        let deps_dir = exe.parent().expect("deps dir").to_path_buf();
        let kernel_rlib = find_artifact(&deps_dir, "libdu_t3-", ".rlib");
        let macros_ext = if cfg!(target_os = "macos") {
            ".dylib"
        } else if cfg!(target_os = "windows") {
            ".dll"
        } else {
            ".so"
        };
        let macros_lib = find_artifact(&deps_dir, "libdu_t3_macros-", macros_ext);
        let corpus_rlib = find_artifact(&deps_dir, "libdu_t3_corpus-", ".rlib");
        let out_dir = std::env::temp_dir().join("du-t3-driver-inproc-test-out");
        fs::create_dir_all(&out_dir).expect("create out dir");
        Self {
            deps_dir,
            kernel_rlib,
            macros_lib,
            corpus_rlib,
            out_dir,
        }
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
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("du-t3-{tag}-{}-{stamp}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}
