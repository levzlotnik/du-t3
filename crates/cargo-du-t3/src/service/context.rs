//! Cargo workspace and crate context discovery.
//!
//! Given a project directory (and an optional package name), this module runs
//! `cargo metadata`, picks the target library or binary, builds dependencies
//! into an isolated `<target>/du-t3-service` directory via
//! `cargo check --message-format=json`, and extracts exact `--extern` artifact
//! paths directly from Cargo's `compiler-artifact` messages. Isolating the
//! target directory prevents external `-Znext-solver`, `--no-default-features`,
//! or `--features` builds from polluting or invalidating the live service.
//!
//! Every nested Cargo invocation runs under [`super::process`]: its own Unix
//! process group, concurrent stdout/stderr drains, a wall-clock deadline
//! (`DU_T3_CARGO_TIMEOUT_SECS`), and a `SIGTERM`/`SIGKILL` group kill on
//! expiry. The dependency build stops the moment every direct dependency
//! artifact (and the target's `build-script-executed`, when it has a
//! `build.rs`) has been observed, so Cargo never wastes time compiling the
//! target crate's own sources with plain `rustc`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::deps::{DepInfo, build_dependencies, target_is_lib};
use super::process;

/// A file's identity for staleness checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    /// Modification time.
    pub(crate) modified: Option<SystemTime>,
    /// File length in bytes.
    pub(crate) len: u64,
}

impl FileStamp {
    /// Read the stamp of `path`, or `None` when the file is absent.
    pub(crate) fn read(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            modified: meta.modified().ok(),
            len: meta.len(),
        })
    }

    /// Feed the stamp into a stable fingerprint hasher.
    fn hash_into<H: Hasher>(&self, state: &mut H) {
        self.len.hash(state);
        let nanos = self
            .modified
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        nanos.hash(state);
    }
}

/// The resolved compilation context of one Cargo package.
#[derive(Clone, Debug)]
pub(crate) struct CrateContext {
    /// Canonical project directory.
    pub(crate) project_dir: PathBuf,
    /// Rust crate name of the target.
    pub(crate) crate_name: String,
    /// Crate root source file (`src/lib.rs` or a binary root).
    pub(crate) root_src: PathBuf,
    /// Package manifest path (the exact `cargo metadata` `manifest_path`).
    pub(crate) manifest_path: PathBuf,
    /// `Cargo.toml` stamp at resolution time.
    pub(crate) manifest_stamp: Option<FileStamp>,
    /// Workspace-root `Cargo.lock` path, the same path checked by
    /// [`CrateContext::is_fresh`].
    pub(crate) lock_path: PathBuf,
    /// `Cargo.lock` stamp at resolution time.
    pub(crate) lock_stamp: Option<FileStamp>,
    /// File stamps of all dependency artifacts (direct and transitive) produced
    /// by Cargo into the isolated service target directory.
    pub(crate) dep_stamps: BTreeMap<PathBuf, Option<FileStamp>>,
    /// Package directories of reachable local path/workspace dependencies
    /// (excluding the target package itself).
    pub(crate) path_dep_roots: Vec<PathBuf>,
    /// Metadata stamp fingerprint of all reachable local path dependencies at
    /// resolution time.
    pub(crate) path_dep_fingerprint: u64,
    /// Exact rustc argument vector (without the program name).
    pub(crate) rustc_args: Vec<String>,
}

impl CrateContext {
    /// Whether the cached context still matches the manifest, lock, local path
    /// dependency sources, and every direct + transitive dependency artifact on
    /// disk.
    pub(crate) fn is_fresh(&self) -> bool {
        if FileStamp::read(&self.manifest_path) != self.manifest_stamp {
            return false;
        }
        if self.lock_stamp() != self.lock_stamp {
            return false;
        }
        if fingerprint_path_deps(&self.path_dep_roots) != self.path_dep_fingerprint {
            return false;
        }
        self.dep_stamps.iter().all(|(path, recorded)| {
            path.is_file()
                && recorded
                    .zip(FileStamp::read(path))
                    .is_some_and(|(prev, cur)| prev == cur)
        })
    }

    /// Read the current workspace-root `Cargo.lock` stamp.
    pub(crate) fn lock_stamp(&self) -> Option<FileStamp> {
        FileStamp::read(&self.lock_path)
    }

    /// Compute a stable fingerprint of the target crate's sources plus active
    /// in-memory overlays. Any edit changes the fingerprint, so the service
    /// automatically re-analyzes live agent edits.
    pub(crate) fn source_fingerprint(&self, overlays: &BTreeMap<PathBuf, String>) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.crate_name.hash(&mut hasher);
        self.manifest_stamp
            .map(|s| s.hash_into(&mut hasher))
            .unwrap_or_default();
        self.lock_stamp
            .map(|s| s.hash_into(&mut hasher))
            .unwrap_or_default();
        self.path_dep_fingerprint.hash(&mut hasher);
        for (path, stamp) in &self.dep_stamps {
            path.hash(&mut hasher);
            if let Some(s) = stamp {
                s.hash_into(&mut hasher);
            }
        }

        let crate_src = self
            .manifest_path
            .parent()
            .map(|dir| dir.join("src"))
            .filter(|dir| dir.is_dir());
        let src_root = crate_src
            .or_else(|| self.root_src.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| self.project_dir.clone());
        let mut files: Vec<PathBuf> = Vec::new();
        collect_rust_files(&src_root, &mut files);
        files.sort();
        for file in files {
            file.hash(&mut hasher);
            if let Some(stamp) = FileStamp::read(&file) {
                stamp.hash_into(&mut hasher);
            }
            if let Ok(bytes) = std::fs::read(&file) {
                bytes.hash(&mut hasher);
            }
        }

        for (path, content) in overlays {
            path.hash(&mut hasher);
            content.hash(&mut hasher);
        }
        hasher.finish()
    }
}

/// Recursively collect regular `.rs` files under `dir`.
///
/// Uses `DirEntry::file_type`, which does NOT follow symlinks: symlinked
/// directories are never recursed into (preventing symlink-loop hangs) and
/// only regular files are collected (FIFOs, sockets, device nodes, and
/// symlinks are skipped without ever being opened — opening a FIFO for
/// reading would block forever).
fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_rust_files(&entry.path(), out);
        } else if file_type.is_file()
            && entry.path().extension().and_then(|e| e.to_str()) == Some("rs")
        {
            out.push(entry.path());
        }
    }
}

/// Compute a fast metadata-only fingerprint over the `Cargo.toml`, `build.rs`,
/// and `src/**/*.rs` files of every reachable local path dependency.
fn fingerprint_path_deps(roots: &[PathBuf]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for root in roots {
        root.hash(&mut hasher);
        for top in ["Cargo.toml", "build.rs"] {
            let file = root.join(top);
            if let Some(stamp) = FileStamp::read(&file) {
                file.hash(&mut hasher);
                stamp.hash_into(&mut hasher);
            }
        }
        let src = root.join("src");
        if src.is_dir() {
            let mut files = Vec::new();
            collect_rust_files(&src, &mut files);
            files.sort();
            for file in files {
                file.hash(&mut hasher);
                if let Some(stamp) = FileStamp::read(&file) {
                    stamp.hash_into(&mut hasher);
                }
            }
        }
    }
    hasher.finish()
}

/// The cached rustc sysroot.
static SYSROOT: OnceLock<Option<String>> = OnceLock::new();

/// Resolve (and cache) the rustc sysroot matching this driver build.
pub(crate) fn sysroot() -> Option<String> {
    SYSROOT
        .get_or_init(|| {
            if !crate::BUILT_SYSROOT.is_empty() && crate::built_rustc().is_some() {
                return Some(crate::BUILT_SYSROOT.to_string());
            }
            if let Ok(value) = std::env::var("SYSROOT") {
                if !value.is_empty() {
                    return Some(value);
                }
            }
            let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
            let out = Command::new(rustc)
                .args(["--print", "sysroot"])
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            Some(String::from_utf8(out.stdout).ok()?.trim().to_string())
        })
        .clone()
}

/// The Cargo executable to use, preferring [`crate::BUILT_SYSROOT`]'s `cargo`
/// so the service stays decoupled from the ambient Rust toolchain.
pub(crate) fn cargo_bin() -> String {
    if let Some(cargo) = crate::built_cargo() {
        return cargo.display().to_string();
    }
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

/// Strip environment variables that would make a nested Cargo command run
/// through the DTT wrapper or build incompatible `-Z` / `RUSTFLAGS` metadata,
/// and pin `RUSTC`/`RUSTDOC` to [`crate::BUILT_SYSROOT`].
pub(crate) fn clean_cargo_env(cmd: &mut Command) {
    cmd.env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("DU_T3_DRIVER")
        .env_remove("DU_T3_DRIVER_IMPL")
        .env_remove("DU_T3_DRIVER_FORCE")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTC_BOOTSTRAP");
    crate::pin_built_toolchain(cmd);
}

/// A selected Cargo target.
#[derive(Clone, Debug)]
pub(crate) struct TargetInfo {
    /// Target name as declared in Cargo.
    pub(crate) name: String,
    /// Crate root source file.
    pub(crate) src_path: PathBuf,
    /// Edition of the target.
    pub(crate) edition: String,
    /// Whether the target is library-shaped.
    pub(crate) is_lib: bool,
}

/// A selected Cargo package.
#[derive(Clone, Debug)]
pub(crate) struct PackageInfo {
    /// Exact Cargo package id.
    pub(crate) id: String,
    /// Package manifest path.
    pub(crate) manifest_path: PathBuf,
    /// The selected library or binary target.
    pub(crate) target: TargetInfo,
    /// Whether the package declares a `custom-build` (`build.rs`) target.
    pub(crate) has_build_script: bool,
}

/// Resolve the compilation context for `project_dir` and optional `package`.
pub(crate) fn resolve(project_dir: &Path, package: Option<&str>) -> Result<CrateContext, String> {
    let project_dir = std::fs::canonicalize(project_dir)
        .map_err(|err| format!("cannot resolve project directory: {err}"))?;
    let manifest = project_dir.join("Cargo.toml");
    if !manifest.is_file() {
        return Err(format!("no Cargo.toml in {}", project_dir.display()));
    }

    let (metadata, offline) = cargo_metadata(&project_dir, &manifest)?;
    let packages = metadata
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| "cargo metadata returned no packages".to_string())?;
    let workspace_members: Vec<String> = metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let package_info = select_package(packages, &workspace_members, &project_dir, package)?;
    let target_dir = metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| "cargo metadata returned no target directory".to_string())?;
    let service_target_dir = target_dir.join("du-t3-service");
    let deps_dir = service_target_dir.join("debug/deps");
    let workspace_root = metadata
        .get("workspace_root")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| project_dir.clone());
    let lock_path = workspace_root.join("Cargo.lock");

    let deps = direct_dependencies(&metadata, packages, &package_info)?;
    let enabled_features = resolved_features(&metadata, &package_info.id);
    let path_dep_roots = reachable_path_dep_roots(&metadata, packages, &package_info.id);
    let path_dep_fingerprint = fingerprint_path_deps(&path_dep_roots);

    let built = build_dependencies(
        &package_info,
        &deps,
        &service_target_dir,
        &project_dir,
        offline,
    )?;

    let crate_type = if package_info.target.is_lib {
        "--crate-type=lib"
    } else {
        "--crate-type=bin"
    };
    let crate_name = package_info.target.name.replace('-', "_");
    let mut rustc_args: Vec<String> = vec![
        format!("--edition={}", package_info.target.edition),
        crate_type.to_string(),
        format!("--crate-name={crate_name}"),
        "--emit=metadata".to_string(),
        "--cap-lints=allow".to_string(),
        "-L".to_string(),
        format!("dependency={}", deps_dir.display()),
    ];
    let out_dir = service_target_dir.join("rmeta");
    std::fs::create_dir_all(&out_dir)
        .map_err(|err| format!("cannot create output directory: {err}"))?;
    rustc_args.push("-o".to_string());
    rustc_args.push(
        out_dir
            .join(format!("lib{crate_name}-{}.rmeta", std::process::id()))
            .display()
            .to_string(),
    );
    for (name, artifact) in &built.direct {
        rustc_args.push("--extern".to_string());
        rustc_args.push(format!("{name}={}", artifact.display()));
    }
    for feature in &enabled_features {
        rustc_args.push("--cfg".to_string());
        rustc_args.push(format!("feature=\"{feature}\""));
    }
    for cfg in &built.build_script_cfgs {
        rustc_args.push("--cfg".to_string());
        rustc_args.push(cfg.clone());
    }
    rustc_args.push("--cfg".to_string());
    rustc_args.push("du_t3_driver".to_string());
    rustc_args.push("--check-cfg=cfg(du_t3_driver)".to_string());
    if let Some(sysroot) = sysroot() {
        rustc_args.push("--sysroot".to_string());
        rustc_args.push(sysroot);
    }
    rustc_args.push(package_info.target.src_path.display().to_string());

    let mut dep_stamps = BTreeMap::new();
    for path in built.all_artifacts {
        dep_stamps.insert(path.clone(), FileStamp::read(&path));
    }
    for path in built.direct.values() {
        dep_stamps
            .entry(path.clone())
            .or_insert_with(|| FileStamp::read(path));
    }

    Ok(CrateContext {
        project_dir,
        crate_name,
        root_src: package_info.target.src_path,
        manifest_stamp: FileStamp::read(&package_info.manifest_path),
        manifest_path: package_info.manifest_path,
        lock_stamp: FileStamp::read(&lock_path),
        lock_path,
        dep_stamps,
        path_dep_roots,
        path_dep_fingerprint,
        rustc_args,
    })
}

/// Run `cargo metadata`, retrying with `--offline` when network access is
/// unavailable.
///
/// The nested Cargo runs in its own Unix process group under a wall-clock
/// deadline (`DU_T3_CARGO_TIMEOUT_SECS`, default 120s): stdout and stderr are
/// drained concurrently and the whole process group is SIGTERM/SIGKILL'd and
/// reaped on expiry, so a wedged Cargo can never hang the service forever.
fn cargo_metadata(project_dir: &Path, manifest: &Path) -> Result<(Value, bool), String> {
    let timeout =
        Duration::from_secs(process::env_timeout_secs("DU_T3_CARGO_TIMEOUT_SECS", 120));
    let run = |offline: bool| -> Result<process::BoundedRun, String> {
        let mut cmd = Command::new(cargo_bin());
        cmd.arg("metadata")
            .arg("--format-version")
            .arg("1")
            .arg("--manifest-path")
            .arg(manifest)
            .current_dir(project_dir);
        if offline {
            cmd.arg("--offline");
        }
        clean_cargo_env(&mut cmd);
        process::run_bounded(&mut cmd, timeout)
    };

    let first = run(false).map_err(|err| format!("cannot run cargo metadata: {err}"))?;
    if first.timed_out {
        return Err(format!(
            "cargo metadata timed out after {}s and was killed:\n{}",
            timeout.as_secs(),
            first.stderr_tail.trim()
        ));
    }
    if first.success() {
        let value = serde_json::from_slice(&first.stdout)
            .map_err(|err| format!("cannot parse cargo metadata: {err}"))?;
        return Ok((value, false));
    }
    let second = run(true).map_err(|err| format!("cannot run cargo metadata --offline: {err}"))?;
    if second.timed_out {
        return Err(format!(
            "cargo metadata --offline timed out after {}s and was killed:\n{}",
            timeout.as_secs(),
            second.stderr_tail.trim()
        ));
    }
    if second.success() {
        let value = serde_json::from_slice(&second.stdout)
            .map_err(|err| format!("cannot parse cargo metadata --offline: {err}"))?;
        return Ok((value, true));
    }
    let stderr = if second.stderr_tail.trim().is_empty() {
        first.stderr_tail.trim()
    } else {
        second.stderr_tail.trim()
    };
    Err(format!("cargo metadata failed:\n{stderr}"))
}

/// Select the target package: an exact name match, the package rooted at
/// `project_dir`, the single workspace member, or the first member that depends
/// on `du-t3` / `du-t3-core`.
fn select_package(
    packages: &[Value],
    workspace_members: &[String],
    project_dir: &Path,
    package: Option<&str>,
) -> Result<PackageInfo, String> {
    let wanted_manifest = std::fs::canonicalize(project_dir.join("Cargo.toml")).ok();

    let mut chosen: Option<&Value> = None;
    if let Some(name) = package {
        chosen = packages.iter().find(|p| {
            p.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n == name)
        });
        if chosen.is_none() {
            return Err(format!("package `{name}` not found in the workspace"));
        }
    }
    if chosen.is_none() {
        chosen = packages.iter().find(|p| {
            p.get("manifest_path")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .and_then(|path| std::fs::canonicalize(path).ok())
                .zip(wanted_manifest.as_ref())
                .is_some_and(|(a, b)| &a == b)
        });
    }
    if chosen.is_none() && workspace_members.len() == 1 {
        chosen = packages.iter().find(|p| {
            p.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| id == workspace_members[0])
        });
    }
    if chosen.is_none() {
        chosen = packages.iter().find(|p| {
            let id = p.get("id").and_then(Value::as_str).unwrap_or("");
            workspace_members.iter().any(|m| m == id) && depends_on_du_t3(p)
        });
    }
    if chosen.is_none() {
        chosen = packages.iter().find(|p| {
            let id = p.get("id").and_then(Value::as_str).unwrap_or("");
            workspace_members.iter().any(|m| m == id)
        });
    }
    let package = chosen.ok_or_else(|| "no Cargo package to analyze".to_string())?;

    let id = package
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "package has no id".to_string())?
        .to_string();
    let manifest_path = package
        .get("manifest_path")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| "package has no manifest path".to_string())?;

    let targets = package
        .get("targets")
        .and_then(Value::as_array)
        .ok_or_else(|| "package has no targets".to_string())?;
    let target = targets
        .iter()
        .find(|t| target_is_lib(t))
        .or_else(|| targets.first())
        .ok_or_else(|| "package has no usable target".to_string())?;
    let target_name = target
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "target has no name".to_string())?
        .to_string();
    let src_path = target
        .get("src_path")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| "target has no source path".to_string())?;
    let edition = target
        .get("edition")
        .and_then(Value::as_str)
        .unwrap_or("2024")
        .to_string();
    let is_lib = target_is_lib(target);
    let has_build_script = targets.iter().any(target_is_custom_build);

    Ok(PackageInfo {
        id,
        manifest_path,
        target: TargetInfo {
            name: target_name,
            src_path,
            edition,
            is_lib,
        },
        has_build_script,
    })
}

/// Whether a `cargo metadata` target is a `custom-build` (`build.rs`) target.
fn target_is_custom_build(target: &Value) -> bool {
    target
        .get("kind")
        .and_then(Value::as_array)
        .is_some_and(|kinds| {
            kinds
                .iter()
                .filter_map(Value::as_str)
                .any(|kind| kind == "custom-build")
        })
}

/// Whether a package lists `du-t3` or `du-t3-core` as a dependency.
fn depends_on_du_t3(package: &Value) -> bool {
    package
        .get("dependencies")
        .and_then(Value::as_array)
        .is_some_and(|deps| {
            deps.iter().any(|dep| {
                dep.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| name == "du-t3" || name == "du-t3-core")
            })
        })
}

/// Return the resolved enabled feature names for `pkg_id`.
fn resolved_features(metadata: &Value, pkg_id: &str) -> Vec<String> {
    let Some(nodes) = metadata
        .get("resolve")
        .and_then(|r| r.get("nodes"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let Some(node) = nodes.iter().find(|n| {
        n.get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| id == pkg_id)
    }) else {
        return Vec::new();
    };
    node.get("features")
        .and_then(Value::as_array)
        .map(|feats| {
            feats
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Return sorted package root directories of all reachable local path
/// dependencies of `root_pkg_id` (excluding `root_pkg_id` itself).
fn reachable_path_dep_roots(
    metadata: &Value,
    packages: &[Value],
    root_pkg_id: &str,
) -> Vec<PathBuf> {
    let Some(nodes) = metadata
        .get("resolve")
        .and_then(|r| r.get("nodes"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    let node_by_id: HashMap<&str, &Value> = nodes
        .iter()
        .filter_map(|n| Some((n.get("id")?.as_str()?, n)))
        .collect();
    let pkg_by_id: HashMap<&str, &Value> = packages
        .iter()
        .filter_map(|p| Some((p.get("id")?.as_str()?, p)))
        .collect();

    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(root_pkg_id.to_string());
    queue.push_back(root_pkg_id.to_string());

    let mut roots = Vec::new();
    while let Some(id) = queue.pop_front() {
        let Some(node) = node_by_id.get(id.as_str()) else {
            continue;
        };
        let Some(deps) = node.get("deps").and_then(Value::as_array) else {
            continue;
        };
        for dep in deps {
            if !dependency_is_normal(dep) {
                continue;
            }
            let Some(dep_id) = dep.get("pkg").and_then(Value::as_str) else {
                continue;
            };
            if !visited.insert(dep_id.to_string()) {
                continue;
            }
            queue.push_back(dep_id.to_string());
            let Some(pkg) = pkg_by_id.get(dep_id) else {
                continue;
            };
            if pkg.get("source").is_some_and(|s| !s.is_null()) {
                continue;
            }
            if let Some(dir) = pkg
                .get("manifest_path")
                .and_then(Value::as_str)
                .and_then(|p| Path::new(p).parent())
            {
                roots.push(dir.to_path_buf());
            }
        }
    }
    roots.sort();
    roots.dedup();
    roots
}

/// Resolve the target package's enabled normal dependencies to extern names,
/// package IDs, library names, and proc-macro-ness.
fn direct_dependencies(
    metadata: &Value,
    packages: &[Value],
    package: &PackageInfo,
) -> Result<Vec<DepInfo>, String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let Some(nodes) = metadata.get("resolve").and_then(|r| r.get("nodes")) else {
        return Ok(out);
    };
    let Some(node) = nodes.as_array().and_then(|nodes| {
        nodes.iter().find(|n| {
            n.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| id == package.id)
        })
    }) else {
        return Ok(out);
    };
    let Some(deps) = node.get("deps").and_then(Value::as_array) else {
        return Ok(out);
    };
    for dep in deps {
        if !dependency_is_normal(dep) {
            continue;
        }
        let Some(extern_name) = dep.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !seen.insert(extern_name.to_string()) {
            continue;
        }
        let Some(pkg_id) = dep.get("pkg").and_then(Value::as_str) else {
            continue;
        };
        let Some(dep_pkg) = packages.iter().find(|p| {
            p.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| id == pkg_id)
        }) else {
            continue;
        };
        let Some(targets) = dep_pkg.get("targets").and_then(Value::as_array) else {
            continue;
        };
        let Some(target) = targets.iter().find(|t| target_is_lib(t)) else {
            continue;
        };
        let Some(lib_name) = target.get("name").and_then(Value::as_str) else {
            continue;
        };
        out.push(DepInfo {
            extern_name: extern_name.to_string(),
            pkg_id: pkg_id.to_string(),
            lib_name: lib_name.to_string(),
        });
    }
    Ok(out)
}

/// Whether a resolved dependency edge is a normal (not dev or build) edge.
fn dependency_is_normal(dep: &Value) -> bool {
    let Some(kinds) = dep.get("dep_kinds").and_then(Value::as_array) else {
        return true;
    };
    if kinds.is_empty() {
        return true;
    }
    kinds.iter().any(|kind| {
        kind.get("kind")
            .and_then(Value::as_str)
            .is_none_or(|k| k == "normal")
    })
}

#[cfg(test)]
mod tests {
    use super::collect_rust_files;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Create a unique temporary directory for one test.
    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "du-t3-ctx-test-{}-{tag}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    /// `collect_rust_files` must skip FIFOs (opening one for reading would
    /// block forever) and symlinked directories (recursing through one would
    /// loop forever), collecting only regular `.rs` files.
    #[test]
    fn collect_rust_files_skips_fifos_and_symlink_loops() {
        let dir = temp_dir("collect");
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("sub")).expect("create src dirs");
        std::fs::write(src.join("a.rs"), "pub fn a() {}\n").expect("write a.rs");
        std::fs::write(src.join("sub/b.rs"), "pub fn b() {}\n").expect("write sub/b.rs");
        std::fs::write(src.join("not-rs.txt"), "ignored\n").expect("write not-rs.txt");

        let fifo = src.join("fifo.rs");
        let mkfifo = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("run mkfifo(1)");
        assert!(mkfifo.success(), "mkfifo(1) must succeed");
        std::os::unix::fs::symlink(&src, src.join("loop_dir")).expect("symlink loop dir");
        std::os::unix::fs::symlink("a.rs", src.join("linked.rs")).expect("symlink file");

        let mut found = Vec::new();
        collect_rust_files(&src, &mut found);
        found.sort();

        let names: Vec<String> = found
            .iter()
            .map(|path| {
                path.strip_prefix(&src)
                    .expect("found file under src")
                    .display()
                    .to_string()
            })
            .collect();
        assert_eq!(
            names,
            vec![
                "a.rs".to_string(),
                format!("sub{sep}b.rs", sep = std::path::MAIN_SEPARATOR)
            ],
            "only regular .rs files may be collected, got {names:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A symlinked directory pointing at an ancestor must not turn recursive
    /// collection into an infinite loop.
    #[test]
    fn collect_rust_files_survives_ancestor_symlink_loop() {
        let dir = temp_dir("symlink-loop");
        std::fs::write(dir.join("root.rs"), "pub fn root() {}\n").expect("write root.rs");
        std::os::unix::fs::symlink(".", dir.join("self_link")).expect("symlink self");
        std::os::unix::fs::symlink("..", dir.join("up_link")).expect("symlink parent");

        let mut found = Vec::new();
        collect_rust_files(&dir, &mut found);
        assert_eq!(
            found.len(),
            1,
            "exactly one regular .rs file must be collected, got {found:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
