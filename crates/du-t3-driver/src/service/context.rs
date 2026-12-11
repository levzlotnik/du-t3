//! Cargo workspace and crate context discovery.
//!
//! Given a project directory (and an optional package name), this module runs
//! `cargo metadata`, picks the target library, discovers every direct
//! dependency artifact in `<target>/debug/deps`, and builds the exact `rustc`
//! argument vector the in-process compiler pass needs. Dependency artifacts are
//! built on demand with `cargo check`; a failing target crate is fine because
//! Cargo still builds all of its dependencies before it fails on the target.

use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::SystemTime;

use serde_json::Value;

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
    /// Direct dependency artifacts that must be passed via `--extern`.
    pub(crate) dep_artifacts: BTreeMap<String, PathBuf>,
    /// File stamps of direct dependency artifacts at resolution time.
    pub(crate) dep_stamps: BTreeMap<String, Option<FileStamp>>,
    /// Exact rustc argument vector (without the program name).
    pub(crate) rustc_args: Vec<String>,
}

impl CrateContext {
    /// Whether the cached context still matches the manifest, lock, and dep
    /// artifacts on disk.
    pub(crate) fn is_fresh(&self) -> bool {
        let manifest = FileStamp::read(&self.manifest_path);
        if manifest != self.manifest_stamp {
            return false;
        }
        let lock = self.lock_stamp();
        if lock != self.lock_stamp {
            return false;
        }
        self.dep_artifacts.iter().all(|(name, path)| {
            path.is_file()
                && self
                    .dep_stamps
                    .get(name)
                    .copied()
                    .flatten()
                    .zip(FileStamp::read(path))
                    .is_some_and(|(recorded, current)| recorded == current)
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
        for (name, stamp) in &self.dep_stamps {
            name.hash(&mut hasher);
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

/// Recursively collect `.rs` files under `dir`.
fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// The cached rustc sysroot.
static SYSROOT: OnceLock<Option<String>> = OnceLock::new();

/// Resolve (and cache) the active rustc sysroot.
pub(crate) fn sysroot() -> Option<String> {
    SYSROOT
        .get_or_init(|| {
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

/// The Cargo executable to use.
fn cargo_bin() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string())
}

/// Strip environment variables that would make a nested Cargo command run
/// through the DTT wrapper.
fn clean_cargo_env(cmd: &mut Command) {
    cmd.env_remove("RUSTC_WORKSPACE_WRAPPER")
        .env_remove("DU_T3_DRIVER")
        .env_remove("DU_T3_DRIVER_IMPL")
        .env_remove("DU_T3_DRIVER_FORCE");
}

/// A selected Cargo target.
#[derive(Clone, Debug)]
struct TargetInfo {
    name: String,
    src_path: PathBuf,
    edition: String,
    is_lib: bool,
}

/// A selected Cargo package.
#[derive(Clone, Debug)]
struct PackageInfo {
    id: String,
    manifest_path: PathBuf,
    target: TargetInfo,
}

/// A resolved direct dependency.
#[derive(Clone, Debug)]
struct DepInfo {
    extern_name: String,
    lib_name: String,
    is_proc_macro: bool,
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
    let deps_dir = target_dir.join("debug/deps");
    let workspace_root = metadata
        .get("workspace_root")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| project_dir.clone());
    let lock_path = workspace_root.join("Cargo.lock");

    let deps = direct_dependencies(&metadata, packages, &package_info)?;
    let dep_artifacts = ensure_dependencies(
        &package_info,
        &deps,
        &deps_dir,
        &lock_path,
        &project_dir,
        offline,
    )?;

    let mut rustc_args: Vec<String> = vec![
        format!("--edition={}", package_info.target.edition),
        "--crate-type=lib".to_string(),
        format!("--crate-name={}", package_info.target.name),
        "--emit=metadata".to_string(),
        "--cap-lints=allow".to_string(),
        "-L".to_string(),
        format!("dependency={}", deps_dir.display()),
    ];
    let out_dir = std::env::temp_dir().join(format!(
        "du-t3-mcp-{}-{}",
        std::process::id(),
        package_info.target.name
    ));
    std::fs::create_dir_all(&out_dir)
        .map_err(|err| format!("cannot create output directory: {err}"))?;
    rustc_args.push("-o".to_string());
    rustc_args.push(
        out_dir
            .join(format!("lib{}.rmeta", package_info.target.name))
            .display()
            .to_string(),
    );
    for (name, artifact) in &dep_artifacts {
        rustc_args.push("--extern".to_string());
        rustc_args.push(format!("{name}={}", artifact.display()));
    }
    rustc_args.push("--cfg".to_string());
    rustc_args.push("du_t3_driver".to_string());
    rustc_args.push("--check-cfg=cfg(du_t3_driver)".to_string());
    if let Some(sysroot) = sysroot() {
        rustc_args.push("--sysroot".to_string());
        rustc_args.push(sysroot);
    }
    rustc_args.push(package_info.target.src_path.display().to_string());

    let dep_stamps = dep_artifacts
        .iter()
        .map(|(name, path)| (name.clone(), FileStamp::read(path)))
        .collect();

    Ok(CrateContext {
        project_dir,
        crate_name: package_info.target.name,
        root_src: package_info.target.src_path,
        manifest_stamp: FileStamp::read(&package_info.manifest_path),
        manifest_path: package_info.manifest_path,
        lock_stamp: FileStamp::read(&lock_path),
        lock_path,
        dep_artifacts,
        dep_stamps,
        rustc_args,
    })
}

/// Run `cargo metadata`, falling back to `--offline`.
fn cargo_metadata(project_dir: &Path, manifest: &Path) -> Result<(Value, bool), String> {
    let run = |offline: bool| -> Result<Output, std::io::Error> {
        let mut cmd = Command::new(cargo_bin());
        cmd.arg("metadata")
            .arg("--format-version")
            .arg("1")
            .arg("--manifest-path")
            .arg(manifest)
            .current_dir(project_dir)
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .stdout(Stdio::piped());
        if offline {
            cmd.arg("--offline");
        }
        clean_cargo_env(&mut cmd);
        cmd.output()
    };

    let first = run(false).map_err(|err| format!("cannot run cargo metadata: {err}"))?;
    if first.status.success() {
        let value = serde_json::from_slice(&first.stdout)
            .map_err(|err| format!("cannot parse cargo metadata: {err}"))?;
        return Ok((value, false));
    }
    let second = run(true).map_err(|err| format!("cannot run cargo metadata --offline: {err}"))?;
    if second.status.success() {
        let value = serde_json::from_slice(&second.stdout)
            .map_err(|err| format!("cannot parse cargo metadata --offline: {err}"))?;
        return Ok((value, true));
    }
    Err(format!(
        "cargo metadata failed:\n{}",
        String::from_utf8_lossy(&second.stderr)
    ))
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

    Ok(PackageInfo {
        id,
        manifest_path,
        target: TargetInfo {
            name: target_name,
            src_path,
            edition,
            is_lib,
        },
    })
}

/// Whether a `cargo metadata` target is a library-shaped target.
fn target_is_lib(target: &Value) -> bool {
    target
        .get("kind")
        .and_then(Value::as_array)
        .is_some_and(|kinds| {
            kinds.iter().filter_map(Value::as_str).any(|kind| {
                matches!(
                    kind,
                    "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
                )
            })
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

/// Resolve the target package's enabled normal dependencies to extern names,
/// library names, and proc-macro-ness.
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
    let Some(node) = nodes
        .as_array()
        .and_then(|nodes| {
            nodes.iter().find(|n| {
                n.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id == package.id)
            })
        })
    else {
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
        let is_proc_macro = target
            .get("kind")
            .and_then(Value::as_array)
            .is_some_and(|kinds| {
                kinds
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|kind| kind == "proc-macro")
            });
        out.push(DepInfo {
            extern_name: extern_name.to_string(),
            lib_name: lib_name.to_string(),
            is_proc_macro,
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

/// The dynamic-library suffix for proc-macro crates on this platform.
fn proc_macro_suffix() -> &'static str {
    if cfg!(target_os = "macos") {
        ".dylib"
    } else if cfg!(target_os = "windows") {
        ".dll"
    } else {
        ".so"
    }
}

/// Find the newest artifact in `deps_dir` matching `lib<name>-*<suffix>`.
///
/// Proc-macro dependencies load from their dynamic library. Metadata-only
/// dependencies may be either `.rlib` artifacts (after `cargo build`) or
/// `.rmeta` artifacts (after `cargo check`); both are valid `--extern` inputs
/// for a `--emit=metadata` compilation.
fn find_artifact(deps_dir: &Path, name: &str, proc_macro: bool) -> Option<PathBuf> {
    let suffixes: &[&str] = if proc_macro {
        &[proc_macro_suffix()]
    } else {
        &[".rlib", ".rmeta"]
    };
    let prefix = format!("lib{name}-");
    let entries = std::fs::read_dir(deps_dir).ok()?;
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };
        if !file_name.starts_with(&prefix)
            || !suffixes
                .iter()
                .any(|suffix| file_name.ends_with(suffix))
        {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().is_none_or(|(time, _)| modified >= *time) {
            best = Some((modified, entry.path()));
        }
    }
    best.map(|(_, path)| path)
}

/// Ensure every direct dependency artifact exists, running `cargo check` once
/// when any are missing or the manifest is newer than the artifacts.
fn ensure_dependencies(
    package: &PackageInfo,
    deps: &[DepInfo],
    deps_dir: &Path,
    lock_path: &Path,
    project_dir: &Path,
    offline: bool,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut artifacts = BTreeMap::new();
    let mut missing = false;
    let mut oldest_artifact: Option<SystemTime> = None;
    for dep in deps {
        match find_artifact(deps_dir, &dep.lib_name, dep.is_proc_macro) {
            Some(path) => {
                let modified = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                oldest_artifact = Some(match oldest_artifact {
                    Some(current) if current < modified => current,
                    _ => modified,
                });
                artifacts.insert(dep.extern_name.clone(), path);
            }
            None => missing = true,
        }
    }
    if deps.is_empty() {
        return Ok(artifacts);
    }

    let manifest_newer = match (FileStamp::read(&package.manifest_path), oldest_artifact) {
        (Some(stamp), Some(oldest)) => stamp.modified.is_some_and(|modified| modified > oldest),
        (Some(_), None) => true,
        _ => true,
    };
    let lock_newer = FileStamp::read(lock_path)
        .zip(oldest_artifact)
        .is_some_and(|(stamp, oldest)| stamp.modified.is_some_and(|modified| modified > oldest));

    if missing || manifest_newer || lock_newer {
        let output = run_cargo_check(package, project_dir, offline)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            artifacts.clear();
            for dep in deps {
                match find_artifact(deps_dir, &dep.lib_name, dep.is_proc_macro) {
                    Some(path) => {
                        artifacts.insert(dep.extern_name.clone(), path);
                    }
                    None => {
                        return Err(format!(
                            "dependency `{}` was not built into {} after `cargo check`:\n{stderr}",
                            dep.extern_name,
                            deps_dir.display()
                        ));
                    }
                }
            }
            return Ok(artifacts);
        }
        artifacts.clear();
        for dep in deps {
            let path = find_artifact(deps_dir, &dep.lib_name, dep.is_proc_macro)
                .ok_or_else(|| {
                    format!(
                        "dependency `{}` is missing from {} after `cargo check`",
                        dep.extern_name,
                        deps_dir.display()
                    )
                })?;
            artifacts.insert(dep.extern_name.clone(), path);
        }
    }
    Ok(artifacts)
}

/// Run `cargo check` for the target package so its dependencies land in
/// `<target>/debug/deps`.
fn run_cargo_check(
    package: &PackageInfo,
    project_dir: &Path,
    offline: bool,
) -> Result<Output, String> {
    let mut cmd = Command::new(cargo_bin());
    cmd.arg("check")
        .arg("--manifest-path")
        .arg(&package.manifest_path)
        .current_dir(project_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if package.target.is_lib {
        cmd.arg("--lib");
    } else {
        cmd.arg("--bin").arg(&package.target.name);
    }
    if offline {
        cmd.arg("--offline");
    }
    clean_cargo_env(&mut cmd);
    cmd.output()
        .map_err(|err| format!("cannot run cargo check: {err}"))
}

