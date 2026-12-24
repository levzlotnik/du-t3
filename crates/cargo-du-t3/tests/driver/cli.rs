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
        .arg("rustc")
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
        Succ<N: Nat::Value>,
    }
}

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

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
        Succ<N: Nat::Value>,
    }

    /// A deliberately non-exhaustive match: the `Succ` arm is missing.
    zfn OnlyZero<N: Nat::Value>: Nat::Value {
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

/// End-to-end test for `cargo du-t3 doctor --json` and all direct CLI query
/// subcommands (`list`, `holes`, `check --json`, `eval`, `check-eq`,
/// `suggest-arms`, `inspect-goal`).
#[test]
fn cargo_du_t3_doctor_and_cli_queries_e2e() {
    use serde_json::Value;

    const FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add as _;

    zenum Shape {
        Circle,
        Square,
    }

    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    zfn Todo<N: TNat::Value>: TNat::Value {
        TNat::Succ<?inner>
    }
}
"#;

    let pkg = RequireDriverPackage::new("cargo-du-t3-queries", FIXTURE);

    let doc_out = pkg.cargo_du_t3(&["du-t3", "doctor", "--json"]);
    assert!(
        doc_out.status.success(),
        "doctor failed:\n{}",
        String::from_utf8_lossy(&doc_out.stderr)
    );
    let doc_json: Value = serde_json::from_slice(&doc_out.stdout).expect("parse doctor json");
    assert_eq!(doc_json["ok"], Value::Bool(true));
    assert_eq!(doc_json["toolchain_match"], Value::Bool(true));
    assert_eq!(doc_json["has_rustc_driver"], Value::Bool(true));
    assert_eq!(doc_json["has_rust_src"], Value::Bool(true));

    let list_out = pkg.cargo_du_t3(&["du-t3", "list-program", "--json"]);
    assert!(
        list_out.status.success(),
        "list-program failed:\n{}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let list_json: Value = serde_json::from_slice(&list_out.stdout).expect("parse list json");
    assert!(list_json["items"]
        .as_array()
        .expect("items")
        .iter()
        .any(|z| z["name"].as_str().is_some_and(|n| n.ends_with("Shape"))));
    assert!(list_json["counts"]["zenums"].as_u64().unwrap_or(0) >= 1);

    let holes_out = pkg.cargo_du_t3(&["du-t3", "list-holes", "--json"]);
    assert!(
        holes_out.status.success(),
        "list-holes failed:\n{}",
        String::from_utf8_lossy(&holes_out.stderr)
    );
    let holes_json: Value = serde_json::from_slice(&holes_out.stdout).expect("parse holes json");
    assert_eq!(holes_json["total"], 1);
    assert_eq!(holes_json["holes"][0]["key"], "Todo::inner");

    let inspect_out = pkg.cargo_du_t3(&["du-t3", "inspect-hole", "inner", "--json"]);
    assert!(
        inspect_out.status.success(),
        "inspect-hole failed:\n{}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );
    let inspect_json: Value =
        serde_json::from_slice(&inspect_out.stdout).expect("parse inspect-hole json");
    assert_eq!(inspect_json["key"], "Todo::inner");
    assert_eq!(inspect_json["name"], "inner");
    assert_eq!(inspect_json["owner"], "Todo");
    assert_eq!(
        inspect_json["goal"]["direct"][0],
        "du_t3::std::TNat::Value"
    );

    let check_out = pkg.cargo_du_t3(&["du-t3", "check", "--json"]);
    assert!(
        !check_out.status.success(),
        "check --json must exit non-zero when a hole is present"
    );
    let check_json: Value = serde_json::from_slice(&check_out.stdout).expect("parse check json");
    assert_eq!(check_json["ok"], Value::Bool(false));
    assert_eq!(check_json["holes_summary"]["total"], 1);
    assert!(!check_json["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .any(|d| d["kind"] == "typed_hole"));
    let check_holes_out = pkg.cargo_du_t3(&["du-t3", "check", "--json", "--include-holes"]);
    let check_holes_json: Value =
        serde_json::from_slice(&check_holes_out.stdout).expect("parse check holes json");
    assert!(check_holes_json["diagnostics"]
        .as_array()
        .expect("diagnostics")
        .iter()
        .any(|d| d["kind"] == "typed_hole"));

    let domain_out = pkg.cargo_du_t3(&["du-t3", "list-domain", "Shape", "--json"]);
    assert!(
        domain_out.status.success(),
        "list-domain failed:\n{}",
        String::from_utf8_lossy(&domain_out.stderr)
    );
    let domain_json: Value =
        serde_json::from_slice(&domain_out.stdout).expect("parse list-domain json");
    assert_eq!(domain_json["kind"], "zenum");
    assert_eq!(domain_json["constructors"].as_array().expect("ctors").len(), 2);

    let find_out = pkg.cargo_du_t3(&["du-t3", "find-by-type", "--returns", "TNat", "--json"]);
    assert!(
        find_out.status.success(),
        "find-by-type failed:\n{}",
        String::from_utf8_lossy(&find_out.stderr)
    );
    let find_json: Value = serde_json::from_slice(&find_out.stdout).expect("parse find-by-type json");
    assert!(find_json["items"]
        .as_array()
        .expect("items")
        .iter()
        .any(|e| e["name"].as_str().is_some_and(|n| n.ends_with("Double"))));

    let eval_out = pkg.cargo_du_t3(&[
        "du-t3",
        "eval",
        "Double<TNat::lit!(3)>",
        "--json",
    ]);
    assert!(
        eval_out.status.success(),
        "eval failed:\n{}",
        String::from_utf8_lossy(&eval_out.stderr)
    );
    let eval_json: Value = serde_json::from_slice(&eval_out.stdout).expect("parse eval json");
    assert_eq!(eval_json["ok"], Value::Bool(true));
    assert!(eval_json["normalized"]
        .as_str()
        .is_some_and(|s| s.ends_with("TNat::lit!(6)")));

    let eq_ok = pkg.cargo_du_t3(&[
        "du-t3",
        "check-eq",
        "Double<TNat::lit!(2)>",
        "TNat::lit!(4)",
        "--json",
    ]);
    assert!(eq_ok.status.success(), "equal check-eq must exit 0");
    let eq_ok_json: Value = serde_json::from_slice(&eq_ok.stdout).expect("parse eq_ok json");
    assert_eq!(eq_ok_json["equal"], Value::Bool(true));

    let eq_no = pkg.cargo_du_t3(&[
        "du-t3",
        "check-eq",
        "Double<TNat::lit!(2)>",
        "TNat::lit!(5)",
        "--json",
    ]);
    assert!(!eq_no.status.success(), "unequal check-eq must exit 1");
    let eq_no_json: Value = serde_json::from_slice(&eq_no.stdout).expect("parse eq_no json");
    assert_eq!(eq_no_json["equal"], Value::Bool(false));

    let arms_out = pkg.cargo_du_t3(&["du-t3", "suggest-arms", "Shape", "--json"]);
    assert!(
        arms_out.status.success(),
        "suggest-arms failed:\n{}",
        String::from_utf8_lossy(&arms_out.stderr)
    );
    let arms_json: Value = serde_json::from_slice(&arms_out.stdout).expect("parse arms json");
    assert_eq!(arms_json["arms"].as_array().expect("arms").len(), 2);

    let loc = format!("{}:18:10", pkg.root().join("src/lib.rs").display());
    let goal_out = pkg.cargo_du_t3(&["du-t3", "inspect-goal", &loc, "--json"]);
    assert!(
        goal_out.status.success(),
        "inspect-goal failed:\n{}",
        String::from_utf8_lossy(&goal_out.stderr)
    );
    let goal_json: Value = serde_json::from_slice(&goal_out.stdout).expect("parse goal json");
    assert_eq!(goal_json["enclosing_fn"], "Todo");
}

/// End-to-end test for `cargo du-t3 init`:
/// 1. Bootstrapping an empty directory creates `Cargo.toml` and `src/lib.rs`
///    (without forcing `rust-toolchain.toml`, `.mcp.json`, or Agent Skill) and
///    passes both plain `cargo test` and `cargo du-t3 test`.
/// 2. Opt-in `--with-mcp --with-skill` adds `.mcp.json` and
///    `.agents/skills/du-t3/SKILL.md`.
/// 3. Running `init` inside an existing plain Cargo project adds `du-t3` to
///    `[dependencies]` without creating `rust-toolchain.toml` or overwriting `src/lib.rs`.
#[test]
fn cargo_du_t3_init_bootstrap_and_existing_project_e2e() {
    use crate::common::unique_temp_dir;

    let du_t3_path = workspace_root().join("crates/du-t3");
    let cargo_du_t3 = env!("CARGO_BIN_EXE_cargo-du-t3");

    let new_dir = unique_temp_dir("init-new");
    let out = Command::new(cargo_du_t3)
        .args(["du-t3", "init"])
        .arg(&new_dir)
        .arg("--du-t3-path")
        .arg(&du_t3_path)
        .output()
        .expect("spawn cargo-du-t3 init new");
    assert!(
        out.status.success(),
        "init new failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(new_dir.join("Cargo.toml").is_file());
    assert!(new_dir.join("src/lib.rs").is_file());
    assert!(
        !new_dir.join("rust-toolchain.toml").exists(),
        "init must not force rust-toolchain.toml into user projects"
    );
    assert!(
        !new_dir.join(".mcp.json").exists(),
        ".mcp.json must be opt-in (--with-mcp)"
    );
    assert!(
        !new_dir.join(".agents/skills/du-t3/SKILL.md").exists(),
        "Agent Skill must be opt-in (--with-skill)"
    );

    let lock = workspace_root().join("Cargo.lock");
    if lock.is_file() {
        fs::copy(&lock, new_dir.join("Cargo.lock")).expect("copy lock");
    }
    let test_out = Command::new(cargo_du_t3)
        .args(["du-t3", "test", "--offline"])
        .current_dir(&new_dir)
        .env("CARGO_TARGET_DIR", new_dir.join("target"))
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .output()
        .expect("run cargo du-t3 test on bootstrapped crate");
    assert!(
        test_out.status.success(),
        "bootstrapped crate must pass `cargo du-t3 test`:\n{}\n{}",
        String::from_utf8_lossy(&test_out.stdout),
        String::from_utf8_lossy(&test_out.stderr)
    );

    let optin_out = Command::new(cargo_du_t3)
        .args(["du-t3", "init"])
        .arg(&new_dir)
        .args(["--with-mcp", "--with-skill"])
        .output()
        .expect("spawn cargo-du-t3 init opt-in");
    assert!(optin_out.status.success());
    assert!(new_dir.join(".mcp.json").is_file());
    let mcp_json = fs::read_to_string(new_dir.join(".mcp.json")).expect("read .mcp.json");
    assert!(
        mcp_json.contains("\"du_t3_mcp\""),
        ".mcp.json must register the server under the `du_t3_mcp` key: {mcp_json}"
    );
    assert!(new_dir.join(".agents/skills/du-t3/SKILL.md").is_file());
    let _ = fs::remove_dir_all(&new_dir);

    let existing = unique_temp_dir("init-existing");
    fs::create_dir_all(existing.join("src")).expect("create src");
    fs::write(
        existing.join("Cargo.toml"),
        "[package]\nname = \"existing_app\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n",
    )
    .expect("write existing Cargo.toml");
    fs::write(existing.join("src/lib.rs"), "pub fn untouched() {}\n")
        .expect("write existing lib.rs");

    let ex_out = Command::new(cargo_du_t3)
        .args(["du-t3", "init"])
        .arg(&existing)
        .arg("--du-t3-path")
        .arg(&du_t3_path)
        .output()
        .expect("spawn cargo-du-t3 init existing");
    assert!(
        ex_out.status.success(),
        "init existing failed:\n{}",
        String::from_utf8_lossy(&ex_out.stderr)
    );
    let updated_toml = fs::read_to_string(existing.join("Cargo.toml")).expect("read Cargo.toml");
    assert!(
        updated_toml.contains("du-t3 = {"),
        "du-t3 dependency must be added to existing Cargo.toml:\n{updated_toml}"
    );
    assert!(
        !existing.join("rust-toolchain.toml").exists(),
        "init must not create rust-toolchain.toml in existing projects"
    );
    assert_eq!(
        fs::read_to_string(existing.join("src/lib.rs")).expect("read lib.rs"),
        "pub fn untouched() {}\n"
    );
    let _ = fs::remove_dir_all(&existing);
}

/// End-to-end test for full-block `eval` (`{ let ...; match ... }` and inline
/// `zstruct` literals), `show-definition`, and `fill-holes` (bad fill rejected,
/// progressive sub-hole refinement, and `--apply` writing a verified fill).
#[test]
fn cargo_du_t3_block_eval_show_def_and_fill_holes_e2e() {
    use serde_json::Value;

    const FIXTURE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add as _;

    /// Execution mode.
    zenum Mode {
        Fast,
        Safe,
    }

    /// Record with a mode tag.
    zstruct Config {
        type Tag: Mode::Value;
    }

    /// Double a type-level natural number.
    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    /// Unfinished function with a named typed hole.
    zfn Todo<N: TNat::Value>: TNat::Value {
        TNat::Succ<?inner>
    }
}
"#;

    let pkg = RequireDriverPackage::new("cargo-du-t3-dx", FIXTURE);

    let block_let = pkg.cargo_du_t3(&[
        "du-t3",
        "eval",
        "{ let A: TNat::Value = TNat::lit!(2); let B: TNat::Value = TNat::lit!(3); TNat::Add<A, B> }",
        "--json",
    ]);
    assert!(
        block_let.status.success(),
        "block let eval failed:\n{}\n{}",
        String::from_utf8_lossy(&block_let.stdout),
        String::from_utf8_lossy(&block_let.stderr)
    );
    let let_json: Value = serde_json::from_slice(&block_let.stdout).expect("parse block let json");
    assert_eq!(let_json["ok"], Value::Bool(true));
    assert!(let_json["normalized"]
        .as_str()
        .is_some_and(|s| s.ends_with("TNat::lit!(5)")));
    assert!(let_json["inferred_type"]
        .as_str()
        .is_some_and(|s| s.ends_with("TNat::AsType")));

    let unbraced_let = pkg.cargo_du_t3(&[
        "du-t3",
        "eval",
        "let A: TNat::Value = TNat::lit!(2); TNat::Add<A, A>",
        "--json",
    ]);
    assert!(
        unbraced_let.status.success(),
        "unbraced let eval failed:\n{}\n{}",
        String::from_utf8_lossy(&unbraced_let.stdout),
        String::from_utf8_lossy(&unbraced_let.stderr)
    );
    let unbraced_json: Value =
        serde_json::from_slice(&unbraced_let.stdout).expect("parse unbraced let json");
    assert_eq!(unbraced_json["ok"], Value::Bool(true));
    assert!(unbraced_json["normalized"]
        .as_str()
        .is_some_and(|s| s.ends_with("TNat::lit!(4)")));

    let block_match = pkg.cargo_du_t3(&[
        "du-t3",
        "eval",
        "{ let A: TNat::Value = TNat::lit!(2); match A as TNat::Value { TNat::Zero => TNat::Zero, TNat::Succ<P: TNat::Value> => Double<P> } }",
        "--json",
    ]);
    assert!(
        block_match.status.success(),
        "block match eval failed:\n{}\n{}",
        String::from_utf8_lossy(&block_match.stdout),
        String::from_utf8_lossy(&block_match.stderr)
    );
    let match_json: Value =
        serde_json::from_slice(&block_match.stdout).expect("parse block match json");
    assert!(match_json["normalized"]
        .as_str()
        .is_some_and(|s| s.ends_with("TNat::lit!(2)")));

    let block_struct = pkg.cargo_du_t3(&[
        "du-t3",
        "eval",
        "{ let C: Config::Value = Config::Value { type Tag = Mode::Safe; }; Config::Tag<C> }",
        "--json",
    ]);
    assert!(
        block_struct.status.success(),
        "inline zstruct eval failed:\n{}\n{}",
        String::from_utf8_lossy(&block_struct.stdout),
        String::from_utf8_lossy(&block_struct.stderr)
    );
    let struct_json: Value =
        serde_json::from_slice(&block_struct.stdout).expect("parse block struct json");
    assert!(struct_json["normalized"]
        .as_str()
        .is_some_and(|s| s.ends_with("Mode::Safe")));
    assert!(struct_json["inferred_type"]
        .as_str()
        .is_some_and(|s| s.ends_with("Mode::AsType")));

    let def_out = pkg.cargo_du_t3(&["du-t3", "show-definition", "Double", "--json"]);
    assert!(
        def_out.status.success(),
        "show-definition failed:\n{}",
        String::from_utf8_lossy(&def_out.stderr)
    );
    let def_json: Value = serde_json::from_slice(&def_out.stdout).expect("parse def json");
    assert_eq!(def_json["kind"], "zfn");
    let def_src = def_json["source"].as_str().expect("source snippet");
    assert!(def_src.contains("/// Double a type-level natural number."));
    assert!(def_src.contains("zfn Double<N: TNat::Value>: TNat::Value"));
    assert!(def_src.contains("TNat::Add<N, N>"));

    let bad_fill = pkg.cargo_du_t3(&[
        "du-t3",
        "fill-holes",
        "inner",
        "Mode::Safe",
        "--apply",
        "--json",
    ]);
    assert!(
        !bad_fill.status.success(),
        "ill-typed fill must exit non-zero\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&bad_fill.stdout),
        String::from_utf8_lossy(&bad_fill.stderr)
    );
    let bad_json: Value = serde_json::from_slice(&bad_fill.stdout).expect("parse bad fill json");
    assert_eq!(bad_json["typechecks"], Value::Bool(false));
    assert_eq!(bad_json["applied"], Value::Bool(false));
    assert!(!bad_json["errors"].as_array().expect("errors").is_empty());
    assert!(
        fs::read_to_string(pkg.root().join("src/lib.rs"))
            .expect("read lib.rs")
            .contains("?inner"),
        "failed fill with --apply must never modify disk"
    );

    let refine = pkg.cargo_du_t3(&[
        "du-t3",
        "fill-holes",
        "--fill",
        "inner=TNat::Succ<?rest>",
        "--json",
    ]);
    assert!(
        refine.status.success(),
        "progressive sub-hole fill must typecheck:\n{}\n{}",
        String::from_utf8_lossy(&refine.stdout),
        String::from_utf8_lossy(&refine.stderr)
    );
    let refine_json: Value = serde_json::from_slice(&refine.stdout).expect("parse refine json");
    assert_eq!(refine_json["typechecks"], Value::Bool(true));
    assert_eq!(refine_json["crate_ok"], Value::Bool(false));
    assert_eq!(refine_json["applied"], Value::Bool(false));
    assert!(refine_json["new_holes"]
        .as_array()
        .expect("new_holes")
        .iter()
        .any(|key| key == "Todo::rest"));
    assert_eq!(
        refine_json["remaining_holes_in_touched_files"]["Todo::rest"]["goal"]["direct"][0],
        "du_t3::std::TNat::Value"
    );

    let good_fill = pkg.cargo_du_t3(&[
        "du-t3",
        "fill-holes",
        "Todo::inner",
        "N",
        "--apply",
        "--json",
    ]);
    assert!(
        good_fill.status.success(),
        "valid fill --apply must succeed:\n{}",
        String::from_utf8_lossy(&good_fill.stdout)
    );
    let good_json: Value = serde_json::from_slice(&good_fill.stdout).expect("parse good fill json");
    assert_eq!(good_json["typechecks"], Value::Bool(true));
    assert_eq!(good_json["crate_ok"], Value::Bool(true));
    assert_eq!(good_json["applied"], Value::Bool(true));
    assert!(good_json["remaining_holes_in_touched_files"]
        .as_object()
        .expect("remaining_holes_in_touched_files")
        .is_empty());

    let final_check = pkg.cargo_du_t3(&["du-t3", "check", "--json"]);
    assert!(
        final_check.status.success(),
        "crate must pass check --json after applied fill:\n{}",
        String::from_utf8_lossy(&final_check.stdout)
    );
}

/// Compiling an integration-test target that links a library crate defining
/// `du_t3::program!` zfns must not panic while walking the external crate's
/// `module_children` (regression for the `__scope` crate-root import ICE).
#[test]
fn cargo_du_t3_integration_test_target_with_external_zfn_no_ice() {
    let root = crate::common::unique_temp_dir("integration-zfn");
    fs::create_dir_all(root.join("src")).expect("create src");
    fs::create_dir_all(root.join("tests")).expect("create tests");
    let du_t3_dir = workspace_root().join("crates/du-t3");
    fs::write(
        root.join("Cargo.toml"),
        format!(
            "[package]\n\
             name = \"wrapper_it\"\n\
             version = \"0.1.0\"\n\
             edition = \"2024\"\n\
             \n\
             [workspace]\n\
             \n\
             [dependencies]\n\
             du-t3 = {{ path = \"{}\" }}\n",
            du_t3_dir.display()
        ),
    )
    .expect("write Cargo.toml");
    fs::write(
        root.join("src/lib.rs"),
        "du_t3::setup!();\n\
         use du_t3::std::TNat;\n\
         \n\
         du_t3::program! {\n\
             use zenum TNat;\n\
         \n\
             zfn AddOne<N: TNat::Value>: TNat::Value {\n\
                 TNat::Succ<N>\n\
             }\n\
         }\n",
    )
    .expect("write src/lib.rs");
    fs::write(
        root.join("tests/it.rs"),
        "use du_t3::{IsDefEq, OfType, Type};\n\
         use du_t3::std::TNat;\n\
         use wrapper_it::AddOne;\n\
         \n\
         fn assert_defeq<T: Type, L: OfType<T> + IsDefEq<R>, R: OfType<T>>() {}\n\
         \n\
         #[test]\n\
         fn integration_test_sees_external_zfn() {\n\
             assert_defeq::<TNat::AsType, AddOne<TNat::lit!(2)>, TNat::lit!(3)>();\n\
         }\n",
    )
    .expect("write tests/it.rs");
    let lock = workspace_root().join("Cargo.lock");
    if lock.is_file() {
        fs::copy(lock, root.join("Cargo.lock")).expect("copy Cargo.lock");
    }
    let toolchain = workspace_root().join("rust-toolchain.toml");
    if toolchain.is_file() {
        fs::copy(toolchain, root.join("rust-toolchain.toml")).expect("copy rust-toolchain.toml");
    }
    let cargo_du_t3 = env!("CARGO_BIN_EXE_cargo-du-t3");
    let out = Command::new(cargo_du_t3)
        .args(["du-t3", "test", "--offline"])
        .current_dir(&root)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .output()
        .expect("spawn cargo-du-t3 test for integration target");
    assert!(
        out.status.success(),
        "integration test target with external zfn must pass without ICE:\n--- stdout ---\n{}\n--- stderr ---\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = fs::remove_dir_all(&root);
}
