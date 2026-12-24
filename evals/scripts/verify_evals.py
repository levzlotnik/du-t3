#!/usr/bin/env python3
"""Verify evals/manifest.json integrity, seed hygiene, and optional crate builds.

Default mode performs fast offline structural verification across all 22 tasks:
  - Seed & solved crate paths exist and declare valid `du-t3` path dependencies
  - `Cargo.toml` package.name matches `manifest.json` `crate_name`
  - `.eval-ro` matches `manifest.json` `ro_paths` exactly
  - Declared `writable_files`, `runtime_tests`, and `?hole` markers exist
  - For paired dataset tasks, `_unsolved/` and `_solved/` have byte-identical
    `tests/` trees and `.eval-ro` manifests

Optional compilation checks:
  --check-solved   Run `cargo-du-t3 check`, `cargo-du-t3 test`, and
                   `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` on all 14
                   `_solved` crates (into a temporary target dir).
  --check-holes    Run `cargo-du-t3 list-holes --json` on all 6 `fill_holes`
                   seeds and confirm exact hole counts and zero non-hole errors.

Standard-library Python 3 only.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

PKG_NAME_RE = re.compile(r'^\s*name\s*=\s*"([^"]+)"\s*$')
DEP_PATH_RE = re.compile(r'^\s*du-t3\s*=\s*\{\s*path\s*=\s*"([^"]+)"')


def repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def parse_eval_ro(path: Path) -> list[str]:
    entries: list[str] = []
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.split("#", 1)[0].strip().lstrip("./").rstrip("/")
        if line:
            entries.append(line)
    return entries


def check_cargo_toml(crate_dir: Path, expected_name: str, root: Path, errors: list[str]) -> None:
    toml_path = crate_dir / "Cargo.toml"
    if not toml_path.is_file():
        errors.append(f"{crate_dir}: missing Cargo.toml")
        return
    in_pkg = False
    found_name = None
    found_dep = None
    for line in toml_path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped.startswith("[package]"):
            in_pkg = True
            continue
        if stripped.startswith("["):
            in_pkg = False
        if in_pkg and found_name is None:
            m = PKG_NAME_RE.match(line)
            if m:
                found_name = m.group(1)
        if found_dep is None:
            m = DEP_PATH_RE.match(line)
            if m:
                found_dep = m.group(1)
    if found_name != expected_name:
        errors.append(f"{toml_path}: package.name={found_name!r}, expected {expected_name!r}")
    if found_dep is None:
        errors.append(f"{toml_path}: missing du-t3 path dependency")
    else:
        resolved = (crate_dir / found_dep).resolve()
        expected = (root / "crates" / "du-t3").resolve()
        if resolved != expected:
            errors.append(f"{toml_path}: du-t3 path resolves to {resolved}, expected {expected}")


def dir_snapshot(base: Path) -> dict[str, bytes]:
    snap: dict[str, bytes] = {}
    for p in sorted(base.rglob("*")):
        if p.is_file():
            snap[str(p.relative_to(base))] = p.read_bytes()
    return snap


def verify_structure(manifest: dict[str, Any], root: Path) -> list[str]:
    errors: list[str] = []
    seen_ids: set[str] = set()
    seen_short: set[str] = set()

    for task in manifest["tasks"]:
        tid = task["id"]
        sid = task["short_id"]
        if tid in seen_ids:
            errors.append(f"duplicate task id: {tid}")
        seen_ids.add(tid)
        if sid in seen_short:
            errors.append(f"duplicate short_id: {sid}")
        seen_short.add(sid)

        seed_dir = root / task["seed_path"]
        if not seed_dir.is_dir():
            errors.append(f"{tid}: missing seed_path {seed_dir}")
            continue

        check_cargo_toml(seed_dir, task["crate_name"], root, errors)

        eval_ro_path = seed_dir / ".eval-ro"
        if not eval_ro_path.is_file():
            errors.append(f"{tid}: missing {eval_ro_path}")
        else:
            ro_actual = parse_eval_ro(eval_ro_path)
            if ro_actual != task["ro_paths"]:
                errors.append(
                    f"{tid}: .eval-ro {ro_actual} != manifest ro_paths {task['ro_paths']}"
                )

        for wf in task["writable_files"]:
            if "*" in wf:
                continue
            if not (seed_dir / wf).is_file():
                errors.append(f"{tid}: missing writable file {seed_dir / wf}")

        for rt in task["runtime_tests"]:
            if not (seed_dir / rt).is_file():
                errors.append(f"{tid}: missing runtime test {seed_dir / rt}")

        if task["holes"]:
            src_text = "\n".join(
                p.read_text(encoding="utf-8") for p in sorted((seed_dir / "src").rglob("*.rs"))
            )
            for hole in task["holes"]:
                if f"?{hole}" not in src_text:
                    errors.append(f"{tid}: declared hole ?{hole} not found under {seed_dir / 'src'}")

        solved_rel = task.get("solved_path")
        if solved_rel:
            solved_dir = root / solved_rel
            if not solved_dir.is_dir():
                errors.append(f"{tid}: missing solved_path {solved_dir}")
                continue
            check_cargo_toml(solved_dir, task["crate_name"], root, errors)
            solved_ro = solved_dir / ".eval-ro"
            if not solved_ro.is_file():
                errors.append(f"{tid}: missing {solved_ro}")
            elif eval_ro_path.is_file() and solved_ro.read_bytes() != eval_ro_path.read_bytes():
                errors.append(f"{tid}: .eval-ro differs between _unsolved and _solved")
            if dir_snapshot(seed_dir / "tests") != dir_snapshot(solved_dir / "tests"):
                errors.append(f"{tid}: tests/ tree differs between _unsolved and _solved")

    return errors


def find_cargo_du_t3(override: str | None, root: Path) -> str:
    if override:
        return override
    release_bin = root / "target" / "release" / "cargo-du-t3"
    if release_bin.is_file():
        return str(release_bin)
    found = shutil.which("cargo-du-t3")
    if found:
        return found
    raise SystemExit("cargo-du-t3 binary not found; build it or pass --cargo-du-t3 <path>")


def run_cmd(cmd: list[str], cwd: Path, env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(cmd, cwd=cwd, env=env, text=True, capture_output=True, check=False)


def check_solved(manifest: dict[str, Any], root: Path, bin_path: str) -> list[str]:
    errors: list[str] = []
    target_dir = Path("/tmp/opencode/evals-verify-target")
    target_dir.mkdir(parents=True, exist_ok=True)
    base_env = os.environ.copy()
    base_env["CARGO_TARGET_DIR"] = str(target_dir)

    solved_tasks = [t for t in manifest["tasks"] if t.get("solved_path")]
    for task in solved_tasks:
        tid = task["id"]
        crate_dir = root / task["solved_path"]
        lock_existed = (crate_dir / "Cargo.lock").exists()
        t0 = time.monotonic()
        try:
            for label, cmd, extra_env in (
                ("check", [bin_path, "du-t3", "check"], {}),
                ("test", [bin_path, "du-t3", "test"], {}),
                ("doc", ["cargo", "doc", "--no-deps"], {"RUSTDOCFLAGS": "-D warnings"}),
            ):
                env = {**base_env, **extra_env}
                res = run_cmd(cmd, crate_dir, env)
                if res.returncode != 0:
                    errors.append(
                        f"{tid} (_solved) {label} failed (rc={res.returncode}):\n{res.stderr[-800:]}"
                    )
                    break
            else:
                print(f"[ok]   {tid:<28} (_solved check+test+doc in {time.monotonic() - t0:.1f}s)")
        finally:
            if not lock_existed and (crate_dir / "Cargo.lock").exists():
                (crate_dir / "Cargo.lock").unlink()
    return errors


def check_holes(manifest: dict[str, Any], root: Path, bin_path: str) -> list[str]:
    errors: list[str] = []
    target_dir = Path("/tmp/opencode/evals-verify-target")
    target_dir.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target_dir)

    hole_tasks = [t for t in manifest["tasks"] if t["workflow"] == "fill_holes"]
    for task in hole_tasks:
        tid = task["id"]
        crate_dir = root / task["seed_path"]
        lock_existed = (crate_dir / "Cargo.lock").exists()
        t0 = time.monotonic()
        try:
            res = run_cmd([bin_path, "du-t3", "list-holes", "--json"], crate_dir, env)
            if res.returncode != 0:
                errors.append(f"{tid} list-holes failed (rc={res.returncode}):\n{res.stderr[-800:]}")
                continue
            try:
                payload = json.loads(res.stdout)
            except json.JSONDecodeError as exc:
                errors.append(f"{tid} list-holes invalid JSON: {exc}")
                continue
            holes = payload.get("holes") or []
            expected = len(task["holes"])
            if len(holes) != expected:
                errors.append(f"{tid}: list-holes found {len(holes)} holes, expected {expected}")
            else:
                print(f"[ok]   {tid:<28} ({len(holes)}/{expected} holes in {time.monotonic() - t0:.1f}s)")
        finally:
            if not lock_existed and (crate_dir / "Cargo.lock").exists():
                (crate_dir / "Cargo.lock").unlink()
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-solved", action="store_true", help="Compile & test all 14 _solved crates")
    parser.add_argument("--check-holes", action="store_true", help="Check hole counts on all 6 fill_holes seeds")
    parser.add_argument("--cargo-du-t3", default=None, help="Explicit path to cargo-du-t3 binary")
    args = parser.parse_args(argv)

    root = repo_root()
    manifest = json.loads((root / "evals" / "manifest.json").read_text(encoding="utf-8"))

    errors = verify_structure(manifest, root)
    if errors:
        print(f"Structural verification FAILED ({len(errors)} error(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    print(f"[ok]   structural verification passed for all {len(manifest['tasks'])} tasks in evals/manifest.json")

    if args.check_solved or args.check_holes:
        bin_path = find_cargo_du_t3(args.cargo_du_t3, root)
        if args.check_holes:
            errors.extend(check_holes(manifest, root, bin_path))
        if args.check_solved:
            errors.extend(check_solved(manifest, root, bin_path))

    if errors:
        print(f"\nVerification FAILED ({len(errors)} error(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
