//! `RUSTC_WORKSPACE_WRAPPER` shim protocol, `--cfg du_t3_driver` injection,
//! passthrough, and `cargo du-t3 check` E2E tests.

use std::fs;
use std::process::Command;

use crate::common::{Env, RequireDriverPackage, workspace_root};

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
