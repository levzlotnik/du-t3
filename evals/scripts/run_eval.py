#!/usr/bin/env python3
"""Run one, a suite, or all du-t3 agent evals inside docker/coder/run.sh.

Reads task definitions (seed path, workflow, prompt, writable/RO rules) from
`evals/manifest.json`, copies each golden seed into an isolated scratch
directory under `/tmp/opencode/`, launches `docker/coder/run.sh` in parallel up
to `--jobs`, preserves every trajectory under `semantics_probes/dx_loop_logs/`
(or `--log-root`), and runs `audit_scope.py` on the finished trials.

Standard-library Python 3 only.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import datetime as _dt
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import audit_scope  # noqa: E402

SUITE_ALIASES: dict[str, set[str]] = {
    "tier1": {"tier1"},
    "tier2": {"tier2"},
    "userspace": {"userspace"},
    "workflows": {"workflows"},
    "benchmarks": {"tier1", "tier2"},
    "dataset": {"userspace", "workflows"},
    "all": {"tier1", "tier2", "userspace", "workflows"},
}


def select_tasks(
    manifest: dict[str, Any], suites: list[str], task_ids: list[str]
) -> list[dict[str, Any]]:
    tasks = manifest["tasks"]
    selected: list[dict[str, Any]] = []
    seen: set[str] = set()

    if suites:
        allowed_suites: set[str] = set()
        for s in suites:
            key = s.lower()
            if key not in SUITE_ALIASES:
                raise SystemExit(f"unknown suite '{s}' (valid: {', '.join(sorted(SUITE_ALIASES))})")
            allowed_suites |= SUITE_ALIASES[key]
        for t in tasks:
            if t["suite"] in allowed_suites and t["id"] not in seen:
                selected.append(t)
                seen.add(t["id"])

    if task_ids:
        by_key: dict[str, dict[str, Any]] = {}
        for t in tasks:
            by_key[t["id"].lower()] = t
            by_key[t["short_id"].lower()] = t
        for raw in task_ids:
            t = by_key.get(raw.lower())
            if t is None:
                raise SystemExit(f"unknown task id '{raw}'")
            if t["id"] not in seen:
                selected.append(t)
                seen.add(t["id"])

    return selected


def copy_seed_to_scratch(seed_dir: Path, scratch_dir: Path) -> None:
    if scratch_dir.exists():
        shutil.rmtree(scratch_dir)
    scratch_dir.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(
        seed_dir,
        scratch_dir,
        ignore=shutil.ignore_patterns("target", "Cargo.lock"),
    )


def run_one_task(
    task: dict[str, Any],
    *,
    root: Path,
    model: str,
    image: str,
    campaign: str,
    iteration: int,
    timeout: int,
    log_root: Path,
    stamp: str,
    cpus: str | None,
    memory: str | None,
    host_network: bool,
    add_host_gateway: bool,
    keep_scratch: bool,
    dry_run: bool,
) -> tuple[dict[str, Any], Path, int, float]:
    task_id = task["id"]
    seed_dir = root / task["seed_path"]
    scratch_dir = Path("/tmp/opencode") / f"eval-trial-{campaign}-{task_id}-iter-{iteration:02d}-{stamp}"
    log_dir = log_root / f"{campaign}-{task_id}-iter-{iteration:02d}-{stamp}"

    cmd = [
        str(root / "docker" / "coder" / "run.sh"),
        str(scratch_dir),
        "--port",
        "0",
        "--workflow",
        task["workflow"],
        "--ro-tests",
        "--timeout",
        str(timeout),
        "--log-dir",
        str(log_dir),
    ]
    if cpus:
        cmd.extend(["--cpus", cpus])
    if memory:
        cmd.extend(["--memory", memory])
    if host_network:
        cmd.append("--host-network")
    if add_host_gateway:
        cmd.append("--add-host-gateway")
    cmd.extend(["--model", model, task["prompt"]])

    if dry_run:
        res_info = []
        if cpus:
            res_info.append(f"cpus={cpus}")
        if memory:
            res_info.append(f"memory={memory}")
        extra = f" ({', '.join(res_info)})" if res_info else ""
        print(f"[dry-run] {task['short_id']} ({task_id}) -> {log_dir}{extra}")
        print(f"          seed={seed_dir} workflow={task['workflow']} image={image}")
        return task, log_dir, 0, 0.0

    copy_seed_to_scratch(seed_dir, scratch_dir)
    env = os.environ.copy()
    env["DU_T3_CODER_IMAGE"] = image
    container_name = f"du-t3-eval-{campaign}-{task_id}-iter-{iteration:02d}-{stamp}"
    env["DU_T3_CODER_CONTAINER_NAME"] = container_name

    t0 = time.monotonic()
    print(f"[start] {task['short_id']} ({task_id}) -> {log_dir}", flush=True)
    try:
        proc = subprocess.run(cmd, cwd=root, env=env, check=False)
        rc = proc.returncode
    finally:
        subprocess.run(
            ["docker", "rm", "-f", container_name],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        if not keep_scratch and scratch_dir.exists():
            shutil.rmtree(scratch_dir, ignore_errors=True)
    elapsed = time.monotonic() - t0
    print(
        f"[done]  {task['short_id']} ({task_id}) exit={rc} wall={elapsed:.1f}s",
        flush=True,
    )
    return task, log_dir, rc, elapsed


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tasks", nargs="*", help="Task IDs or short IDs (e.g. b1_numerics B2 u5_units_ledger)")
    parser.add_argument(
        "--suite",
        action="append",
        default=[],
        help="Suite(s) to run: tier1, tier2, userspace, workflows, benchmarks, dataset, all",
    )
    parser.add_argument("--list", action="store_true", help="List all tasks in manifest.json and exit")
    parser.add_argument("--model", default=None, help="OpenCode provider/model identifier (required unless --list)")
    parser.add_argument(
        "--image",
        default=os.environ.get("DU_T3_CODER_IMAGE", "du-t3-coder:latest"),
        help="Docker image tag (default: $DU_T3_CODER_IMAGE or du-t3-coder:latest)",
    )
    parser.add_argument("--campaign", default="eval", help="Campaign prefix for trial log directory names")
    parser.add_argument("--iter", type=int, default=1, help="Iteration number for log directory naming")
    parser.add_argument("--jobs", type=int, default=4, help="Max concurrent Docker containers (default: 4)")
    parser.add_argument("--timeout", type=int, default=1800, help="Per-trial timeout in seconds (default: 1800)")
    parser.add_argument(
        "--log-root",
        type=Path,
        default=None,
        help="Base trajectory log directory (default: <repo>/semantics_probes/dx_loop_logs)",
    )
    parser.add_argument("--cpus", default=None, help="Per-container CPU limit forwarded to docker/coder/run.sh (e.g. 2)")
    parser.add_argument("--memory", default=None, help="Per-container memory limit forwarded to docker/coder/run.sh (e.g. 8g)")
    parser.add_argument("--host-network", action="store_true", help="Pass --host-network to docker/coder/run.sh")
    parser.add_argument("--add-host-gateway", action="store_true", help="Pass --add-host-gateway to docker/coder/run.sh")
    parser.add_argument("--keep-scratch", action="store_true", help="Keep /tmp/opencode/eval-trial-* scratch dirs")
    parser.add_argument("--dry-run", action="store_true", help="Print planned runs without executing Docker")
    args = parser.parse_args(argv)

    root = audit_scope.repo_root()
    manifest = audit_scope.load_manifest()

    if args.list:
        print(f"{'ID':<28} {'Short':<6} {'Suite':<10} {'Workflow':<12} {'Holes':>5}  Seed")
        print("-" * 96)
        for t in manifest["tasks"]:
            print(
                f"{t['id']:<28} {t['short_id']:<6} {t['suite']:<10} "
                f"{t['workflow']:<12} {len(t['holes']):>5}  {t['seed_path']}"
            )
        return 0

    selected = select_tasks(manifest, args.suite, args.tasks)
    if not selected:
        parser.error("select at least one task or --suite (or pass --list)")
    if not args.model and not args.dry_run:
        parser.error("--model <provider>/<model> is required")

    model = args.model or "<provider>/<model>"
    log_root = (args.log_root or (root / "semantics_probes" / "dx_loop_logs")).expanduser().resolve()
    stamp = _dt.datetime.now(_dt.timezone.utc).strftime("%Y%m%d-%H%M%S")

    results: list[tuple[dict[str, Any], Path, int, float]] = []
    if args.dry_run or args.jobs <= 1:
        for task in selected:
            results.append(
                run_one_task(
                    task,
                    root=root,
                    model=model,
                    image=args.image,
                    campaign=args.campaign,
                    iteration=args.iter,
                    timeout=args.timeout,
                    log_root=log_root,
                    stamp=stamp,
                    cpus=args.cpus,
                    memory=args.memory,
                    host_network=args.host_network,
                    add_host_gateway=args.add_host_gateway,
                    keep_scratch=args.keep_scratch,
                    dry_run=args.dry_run,
                )
            )
    else:
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.jobs) as pool:
            futs = [
                pool.submit(
                    run_one_task,
                    task,
                    root=root,
                    model=model,
                    image=args.image,
                    campaign=args.campaign,
                    iteration=args.iter,
                    timeout=args.timeout,
                    log_root=log_root,
                    stamp=stamp,
                    cpus=args.cpus,
                    memory=args.memory,
                    host_network=args.host_network,
                    add_host_gateway=args.add_host_gateway,
                    keep_scratch=args.keep_scratch,
                    dry_run=False,
                )
                for task in selected
            ]
            for fut in concurrent.futures.as_completed(futs):
                results.append(fut.result())

    if args.dry_run:
        print(f"\nPlanned {len(results)} eval(s).")
        return 0

    audit_results = [
        audit_scope.audit_trial(log_dir, manifest["tasks"], explicit_task=task)
        for task, log_dir, _, _ in sorted(results, key=lambda x: x[0]["id"])
    ]
    print()
    print(audit_scope.render_markdown(audit_results))
    return 0 if all(r["passed"] for r in audit_results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
