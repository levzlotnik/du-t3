//! Bounded Cargo verification (`check`, `test`, `doc`) for the 13-tool service.

use std::time::Duration;

use super::context;
use super::process;
use super::types::{CargoVerifyMode, CargoVerifyResult};
use super::WorkspaceService;

/// Configure the wrapper environment for a nested Cargo verification run.
fn configure_wrapper(cmd: &mut std::process::Command) -> Result<(), String> {
    match std::env::current_exe() {
        Ok(exe)
            if exe
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem == "cargo-du-t3") =>
        {
            cmd.env("RUSTC_WORKSPACE_WRAPPER", exe);
        }
        Ok(_) => {
            if let Ok(wrapper) = std::env::var("DU_T3_WRAPPER_BIN") {
                if !wrapper.trim().is_empty() {
                    cmd.env("RUSTC_WORKSPACE_WRAPPER", wrapper);
                }
            }
        }
        Err(err) => {
            return Err(format!("cannot resolve the current executable: {err}"));
        }
    }
    Ok(())
}

impl WorkspaceService {
    /// Run a bounded `cargo check` / `cargo test` / `cargo doc --no-deps`
    /// verification pass in `project_dir`, bounded by a wall-clock deadline
    /// (`timeout_secs`, falling back to `DU_T3_CARGO_CHECK_TIMEOUT_SECS`,
    /// default 600s) in its own Unix process group with concurrent stdout /
    /// stderr capture and a SIGTERM/SIGKILL group kill on expiry.
    pub fn cargo_verify(
        &self,
        mode: CargoVerifyMode,
        test_filter: Option<&str>,
        package: Option<&str>,
        timeout_secs: Option<u64>,
    ) -> Result<CargoVerifyResult, String> {
        let project_dir = self.project_dir();
        let manifest = project_dir.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(format!("no Cargo.toml in {}", project_dir.display()));
        }
        let timeout = Duration::from_secs(
            timeout_secs
                .filter(|secs| *secs > 0)
                .unwrap_or_else(|| {
                    process::env_timeout_secs("DU_T3_CARGO_CHECK_TIMEOUT_SECS", 600)
                }),
        );

        let mut cmd = std::process::Command::new(context::cargo_bin());
        match mode {
            CargoVerifyMode::Check => {
                cmd.arg("check");
            }
            CargoVerifyMode::Test => {
                cmd.arg("test");
                if let Some(filter) = test_filter.map(str::trim).filter(|s| !s.is_empty()) {
                    cmd.arg(filter);
                }
                let mut flags = std::env::var("RUSTDOCFLAGS").unwrap_or_default();
                if !flags.contains("du_t3_driver") {
                    if !flags.is_empty() {
                        flags.push(' ');
                    }
                    flags.push_str("--cfg du_t3_driver --check-cfg=cfg(du_t3_driver)");
                }
                cmd.env("RUSTDOCFLAGS", flags);
            }
            CargoVerifyMode::Doc => {
                cmd.arg("doc");
                cmd.arg("--no-deps");
                let mut flags = std::env::var("RUSTDOCFLAGS").unwrap_or_default();
                if !flags.contains("-D warnings") {
                    if !flags.is_empty() {
                        flags.push(' ');
                    }
                    flags.push_str("-D warnings");
                }
                if !flags.contains("du_t3_driver") {
                    flags.push_str(" --cfg du_t3_driver --check-cfg=cfg(du_t3_driver)");
                }
                cmd.env("RUSTDOCFLAGS", flags);
            }
        }
        cmd.arg("--manifest-path").arg(&manifest);
        if let Some(package) = package {
            cmd.arg("-p").arg(package);
        }
        cmd.current_dir(project_dir);
        crate::pin_built_toolchain(&mut cmd);
        configure_wrapper(&mut cmd)?;

        let run = process::run_bounded(&mut cmd, timeout)
            .map_err(|err| format!("cannot run cargo verify: {err}"))?;
        if run.timed_out {
            let stderr = run.stderr_tail.trim();
            return Err(format!(
                "cargo verify timed out after {}s and was killed:\n{stderr}",
                timeout.as_secs()
            ));
        }
        Ok(CargoVerifyResult {
            ok: run.success(),
            exit_code: run.exit_code,
            stdout_tail: process::tail_text(&run.stdout),
            stderr_tail: run.stderr_tail,
        })
    }
}
