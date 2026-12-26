//! Build script for `cargo-du-t3`: validates the pinned `rustc` toolchain and
//! `rustc-dev` component, records the exact `rustc -vV` fingerprint and
//! sysroot path, and wires the sysroot rpath so `librustc_driver` resolves at
//! runtime without `LD_LIBRARY_PATH`.

use std::path::Path;
use std::process::Command;

/// Exact `rustc` release supported by `src/compat.rs` (`rustc_private` ABI).
const REQUIRED_RUSTC_RELEASE: &str = "1.99.1";

/// Emit a Cargo build-script error and abort with exit code 1.
fn fail(lines: &[&str]) -> ! {
    for line in lines {
        println!("cargo::error={line}");
    }
    std::process::exit(1);
}

/// Extract the `release: <ver>` value from `rustc -vV` output.
fn parse_release(v_output: &str) -> Option<&str> {
    for line in v_output.lines() {
        if let Some(rest) = line.trim().strip_prefix("release:") {
            return Some(rest.trim());
        }
    }
    None
}

/// Check whether `dir` contains a `librustc_driver` shared library.
fn dir_has_rustc_driver(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else {
            continue;
        };
        if s.starts_with("librustc_driver") && (s.ends_with(".so") || s.ends_with(".dylib")) {
            return true;
        }
    }
    false
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    for var in [
        "RUSTC",
        "RUSTUP_TOOLCHAIN",
        "RUSTC_WRAPPER",
        "TARGET",
        "DU_T3_ALLOW_UNSUPPORTED_RUSTC",
    ] {
        println!("cargo::rerun-if-env-changed={var}");
    }

    if std::env::var_os("CARGO_CFG_UNIX").is_none() {
        fail(&[
            "cargo-du-t3 currently targets Unix (Linux / macOS / WSL2).",
            "The `du-t3` library crate itself is 100% stable Rust and works on Windows without cargo-du-t3.",
        ]);
    }

    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());

    let version_text = match Command::new(&rustc).arg("-vV").output() {
        Ok(out) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout).into_owned();
            let single_line = ver.lines().collect::<Vec<_>>().join(" | ");
            println!("cargo::rustc-env=DU_T3_RUSTC_VERSION={single_line}");
            ver
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            fail(&[
                &format!("`{rustc} -vV` failed with status {}", out.status),
                stderr.trim(),
            ]);
        }
        Err(err) => fail(&[&format!("cannot execute `{rustc} -vV`: {err}")]),
    };

    let allow_unsupported = matches!(
        std::env::var("DU_T3_ALLOW_UNSUPPORTED_RUSTC").ok().as_deref(),
        Some("1") | Some("true")
    );
    if !allow_unsupported {
        let release = parse_release(&version_text).unwrap_or("unknown");
        if release != REQUIRED_RUSTC_RELEASE {
            fail(&[
                &format!(
                    "cargo-du-t3 links `rustc_private` and requires rustc {REQUIRED_RUSTC_RELEASE}, \
                     but found rustc {release}."
                ),
                &format!(
                    "Install the matching toolchain: rustup toolchain install {REQUIRED_RUSTC_RELEASE} \
                     --component rustc-dev --component rust-src"
                ),
                &format!(
                    "Then install with: RUSTC_BOOTSTRAP=1 cargo +{REQUIRED_RUSTC_RELEASE} install cargo-du-t3"
                ),
            ]);
        }
    }

    let sysroot = match Command::new(&rustc).args(["--print", "sysroot"]).output() {
        Ok(out) if out.status.success() => {
            let sr = String::from_utf8_lossy(&out.stdout).trim().to_string();
            println!("cargo::rustc-env=DU_T3_BUILT_SYSROOT={sr}");
            sr
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            fail(&[
                &format!("`{rustc} --print sysroot` failed with status {}", out.status),
                stderr.trim(),
            ]);
        }
        Err(err) => fail(&[&format!("cannot execute `{rustc} --print sysroot`: {err}")]),
    };

    let lib_dir = Path::new(&sysroot).join("lib");
    let target = std::env::var("TARGET").ok();
    let target_lib_dir = target
        .as_deref()
        .map(|t| Path::new(&sysroot).join("lib/rustlib").join(t).join("lib"));

    let has_driver = dir_has_rustc_driver(&lib_dir)
        || target_lib_dir
            .as_deref()
            .is_some_and(dir_has_rustc_driver);
    if !has_driver {
        fail(&[
            &format!(
                "missing `rustc-dev` component (`librustc_driver` not found in sysroot `{sysroot}`)."
            ),
            &format!(
                "Install it with: rustup component add rustc-dev rust-src --toolchain {REQUIRED_RUSTC_RELEASE}"
            ),
        ]);
    }

    let lib_dir_str = lib_dir.display();
    println!("cargo::rustc-link-search=native={lib_dir_str}");
    println!("cargo::rustc-link-arg=-Wl,-rpath,{lib_dir_str}");
    if let Some(target_lib) = target_lib_dir {
        let target_lib_str = target_lib.display();
        println!("cargo::rustc-link-search=native={target_lib_str}");
        println!("cargo::rustc-link-arg=-Wl,-rpath,{target_lib_str}");
    }
}
