#!/usr/bin/env python3
"""Audit coder trial log directories against evals/manifest.json.

Checks every trial directory for:
  1. `gates.json` / `summary.json` pass (`gates_ok == True`, `agent_exit_code == 0`)
  2. Zero `finish=length` truncated assistant turns (anti-overthinking rule)
  3. Scope enforcement on `changes.diff`: every modified or added file must match
     the task's `writable_files` and never touch `ro_paths` or `Cargo.toml`.

Standard-library Python 3 only. Exits 0 iff every audited trial passes cleanly.
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import re
import sys
from pathlib import Path
from typing import Any

DIFF_RE = re.compile(r"^diff\s+\S+\s+(\S+)\s+(\S+)")
ONLY_RE = re.compile(r"^Only in\s+([^:]+):\s*(.+)$")


def repo_root() -> Path:
    return Path(__file__).resolve().parents[2]


def load_manifest(path: Path | None = None) -> dict[str, Any]:
    manifest_path = path or (repo_root() / "evals" / "manifest.json")
    return json.loads(manifest_path.read_text(encoding="utf-8"))


def load_json(path: Path) -> Any:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError):
        return None


def discover_trials(paths: list[str]) -> list[Path]:
    found: set[Path] = set()
    for raw in paths:
        p = Path(raw).expanduser().resolve()
        if not p.exists():
            continue
        if p.is_file():
            p = p.parent
        if (p / "summary.json").is_file() or any(p.glob("session-*.json")):
            found.add(p)
            continue
        for candidate in p.rglob("summary.json"):
            found.add(candidate.parent)
        for candidate in p.rglob("session-*.json"):
            found.add(candidate.parent)
    return sorted(found, key=lambda item: item.name)


def parse_diff_files(diff_path: Path) -> list[str]:
    if not diff_path.is_file():
        return []
    files: set[str] = set()
    with diff_path.open("r", encoding="utf-8", errors="replace") as handle:
        for line in handle:
            m = DIFF_RE.match(line)
            if m:
                target = m.group(2)
                files.add(target[len("/work/") :] if target.startswith("/work/") else target)
                continue
            m = ONLY_RE.match(line)
            if m:
                directory = m.group(1).strip()
                name = m.group(2).strip()
                if directory.startswith("/work/"):
                    directory = directory[len("/work/") :]
                elif directory == "/work":
                    directory = ""
                elif "/work/" in directory:
                    directory = directory.split("/work/", 1)[1]
                elif directory.endswith("/work"):
                    directory = ""
                files.add(f"{directory}/{name}" if directory else name)
    return sorted(files)


def find_length_turns(trial_dir: Path) -> list[dict[str, Any]]:
    hits: list[dict[str, Any]] = []
    for session_path in sorted(trial_dir.glob("session-*.json")):
        data = load_json(session_path) or {}
        sid = (data.get("info") or {}).get("id") or session_path.name
        turn = 0
        for msg in data.get("messages") or []:
            if msg.get("type") != "assistant":
                continue
            turn += 1
            if msg.get("finish") == "length" or msg.get("rawFinish") == "length":
                hits.append({"session_id": sid, "turn": turn})
    return hits


def match_task(trial_dir: Path, meta: dict[str, Any], tasks: list[dict[str, Any]]) -> dict[str, Any] | None:
    crate_name = meta.get("crate_name")
    if crate_name:
        for task in tasks:
            if task.get("crate_name") == crate_name:
                return task
    trial_name = trial_dir.name.lower().replace("-", "_")
    for task in tasks:
        if task["id"].lower() in trial_name:
            return task
    crate_dir = str(meta.get("crate_dir") or "").lower().replace("-", "_")
    for task in tasks:
        if task["id"].lower() in crate_dir:
            return task
    return None


def matches_pattern(rel_path: str, pattern: str) -> bool:
    if pattern == rel_path:
        return True
    if "**" in pattern:
        prefix, _, suffix = pattern.partition("/**/")
        if suffix and rel_path.startswith(prefix + "/"):
            return fnmatch.fnmatch(rel_path[len(prefix) + 1 :], suffix) or fnmatch.fnmatch(
                Path(rel_path).name, suffix
            )
    return fnmatch.fnmatch(rel_path, pattern)


def is_ro_violation(rel_path: str, ro_paths: list[str]) -> bool:
    if rel_path == "Cargo.toml":
        return True
    for ro in ro_paths:
        ro_clean = ro.strip("/")
        if rel_path == ro_clean or rel_path.startswith(ro_clean + "/"):
            return True
    return False


def audit_trial(
    trial_dir: Path,
    tasks: list[dict[str, Any]],
    explicit_task: dict[str, Any] | None = None,
) -> dict[str, Any]:
    meta = load_json(trial_dir / "meta.json") or {}
    summary = load_json(trial_dir / "summary.json") or {}
    task = explicit_task or match_task(trial_dir, meta, tasks)
    modified = parse_diff_files(trial_dir / "changes.diff")
    length_turns = find_length_turns(trial_dir)

    violations: list[str] = []
    if task is None:
        violations.append("unable to match trial to a task in evals/manifest.json")
    else:
        writable = task.get("writable_files") or []
        ro_paths = task.get("ro_paths") or []
        for rel in modified:
            if is_ro_violation(rel, ro_paths):
                violations.append(f"read-only path modified: {rel}")
            elif not any(matches_pattern(rel, pat) for pat in writable):
                violations.append(f"out-of-scope file modified: {rel}")

    gates_ok = summary.get("gates_ok") is True
    exit_ok = summary.get("agent_exit_code") == 0
    length_ok = len(length_turns) == 0
    scope_ok = len(violations) == 0
    passed = gates_ok and exit_ok and length_ok and scope_ok

    return {
        "trial_id": trial_dir.name,
        "trial_dir": str(trial_dir),
        "task_id": task["id"] if task else None,
        "short_id": task["short_id"] if task else None,
        "gates_ok": gates_ok,
        "agent_exit_code": summary.get("agent_exit_code"),
        "finish_length_turns": length_turns,
        "modified_files": modified,
        "scope_ok": scope_ok,
        "violations": violations,
        "passed": passed,
    }


def render_markdown(results: list[dict[str, Any]]) -> str:
    lines = [
        "| Trial | Task | Gates | Exit | Length | Scope | Status | Details |",
        "|---|---|:---:|---:|:---:|:---:|:---:|---|",
    ]
    for r in results:
        details: list[str] = []
        if r["violations"]:
            details.extend(r["violations"])
        if r["finish_length_turns"]:
            turns = ",".join(str(x["turn"]) for x in r["finish_length_turns"])
            details.append(f"finish=length turns={turns}")
        lines.append(
            "| {trial} | {task} | {gates} | {code} | {length} | {scope} | {status} | {details} |".format(
                trial=r["trial_id"],
                task=r["task_id"] or "?",
                gates="PASS" if r["gates_ok"] else "FAIL",
                code=r["agent_exit_code"] if r["agent_exit_code"] is not None else "?",
                length="0" if not r["finish_length_turns"] else str(len(r["finish_length_turns"])),
                scope="OK" if r["scope_ok"] else "VIOLATION",
                status="PASS" if r["passed"] else "FAIL",
                details="; ".join(details) if details else "-",
            )
        )
    passed_count = sum(1 for r in results if r["passed"])
    lines.append("")
    lines.append(f"**Summary:** {passed_count}/{len(results)} trials passed all gates & scope checks.")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", help="Trial log directory or root directory to scan")
    parser.add_argument("--manifest", type=Path, default=None, help="Path to evals/manifest.json")
    parser.add_argument("--task", default=None, help="Force matching all trials to this task id/short_id")
    parser.add_argument("--json", action="store_true", help="Print JSON output instead of Markdown")
    args = parser.parse_args(argv)

    manifest = load_manifest(args.manifest)
    tasks = manifest["tasks"]
    explicit_task = None
    if args.task:
        needle = args.task.lower()
        for t in tasks:
            if t["id"].lower() == needle or t["short_id"].lower() == needle:
                explicit_task = t
                break
        if explicit_task is None:
            print(f"unknown task: {args.task}", file=sys.stderr)
            return 2

    trials = discover_trials(args.paths)
    if not trials:
        print("no trial directories found", file=sys.stderr)
        return 2

    results = [audit_trial(t, tasks, explicit_task=explicit_task) for t in trials]
    if args.json:
        print(json.dumps(results, indent=2))
    else:
        print(render_markdown(results))
    return 0 if all(r["passed"] for r in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
