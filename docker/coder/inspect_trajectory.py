#!/usr/bin/env python3
"""Host-side trajectory viewer for `docker/coder` runs (never bundled in the image).

Reads a log directory (`semantics_probes/coder_logs/<run>/`) or an individual
`session-*.json` exported by OpenCode and renders full verbatim reasoning,
tool calls & outputs, assistant messages, token counts, gates, and diffs.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path


def indent(text: str, prefix: str = "    ") -> str:
    return "\n".join(prefix + line for line in text.splitlines()) if text else prefix + "<empty>"


def clip(text: str, limit: int | None) -> str:
    if limit is None or len(text) <= limit:
        return text
    return text[:limit] + f"\n... [truncated {len(text) - limit} chars; pass --full to see all]"


def render_tool_output(part: dict, limit: int | None) -> str:
    state = part.get("state") or {}
    chunks: list[str] = []
    for item in state.get("content") or []:
        if isinstance(item, dict) and item.get("type") == "text":
            chunks.append(item.get("text") or "")
        else:
            chunks.append(json.dumps(item, indent=2))
    if not chunks:
        return "    output: <empty>"
    body = clip("\n".join(chunks), limit)
    return "    output:\n" + indent(body, "      ")


def render_session(
    path: Path,
    *,
    reasoning_only: bool = False,
    tools_only: bool = False,
    turn_filter: int | None = None,
    output_limit: int | None = None,
) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    info = data.get("info") or {}
    model = info.get("model") or {}
    tokens = info.get("tokens") or {}
    cache = tokens.get("cache") or {}
    messages = data.get("messages") or []

    print(f"=== SESSION: {info.get('id', path.name)} ===")
    if info.get("title"):
        print(f"title:   {info['title']}")
    print(f"model:   {model.get('providerID', '?')}/{model.get('id', '?')}")
    print(f"outcome: {info.get('outcome', '?')}")
    print(
        "tokens:  "
        f"input={tokens.get('input', 0)} "
        f"output={tokens.get('output', 0)} "
        f"reasoning={tokens.get('reasoning', 0)} "
        f"cache_read={cache.get('read', 0)} "
        f"cache_write={cache.get('write', 0)}"
    )
    print(f"turns:   {len(messages)}\n")

    for idx, msg in enumerate(messages, start=1):
        if turn_filter is not None and idx != turn_filter:
            continue

        mtype = msg.get("type", "unknown")
        if mtype == "user":
            if reasoning_only or tools_only:
                continue
            print(f"--- [#{idx} USER] ---")
            print(msg.get("text") or "")
            print()
            continue

        if mtype != "assistant":
            if reasoning_only or tools_only:
                continue
            print(f"--- [#{idx} {mtype.upper()}] ---")
            print(json.dumps(msg, indent=2))
            print()
            continue

        mtok = msg.get("tokens") or {}
        parts = msg.get("content") or []
        if reasoning_only:
            parts = [p for p in parts if p.get("type") == "reasoning"]
            if not parts:
                continue
        elif tools_only:
            parts = [p for p in parts if p.get("type") == "tool"]
            if not parts:
                continue

        print(
            f"--- [#{idx} ASSISTANT agent={msg.get('agent', '?')} "
            f"finish={msg.get('finish', '?')} "
            f"tokens=(in:{mtok.get('input', 0)} out:{mtok.get('output', 0)} "
            f"reason:{mtok.get('reasoning', 0)})] ---"
        )
        for part in parts:
            ptype = part.get("type", "unknown")
            if ptype == "reasoning":
                print("  [REASONING]")
                print(indent(part.get("text") or ""))
            elif ptype == "text":
                print("  [TEXT]")
                print(indent(part.get("text") or ""))
            elif ptype == "tool":
                state = part.get("state") or {}
                print(f"  [TOOL] {part.get('name', '?')} ({state.get('status', '?')})")
                print(f"    input: {json.dumps(state.get('input'))}")
                print(render_tool_output(part, output_limit))
            else:
                print(f"  [{ptype.upper()}] {json.dumps(part)}")
        print()


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Inspect docker/coder trajectories including full model reasoning."
    )
    parser.add_argument("target", help="Log directory or session-*.json file")
    parser.add_argument("--reasoning-only", action="store_true", help="Show only reasoning blocks")
    parser.add_argument("--tools-only", action="store_true", help="Show only tool calls & outputs")
    parser.add_argument("--turn", type=int, default=None, help="Show only 1-based turn N")
    parser.add_argument(
        "--max-tool-output",
        type=int,
        default=None,
        help="Optional character cap per tool output (default: full untruncated output)",
    )
    parser.add_argument("--no-diff", action="store_true", help="Skip printing changes.diff")
    args = parser.parse_args()

    target = Path(args.target)
    if target.is_file():
        render_session(
            target,
            reasoning_only=args.reasoning_only,
            tools_only=args.tools_only,
            turn_filter=args.turn,
            output_limit=args.max_tool_output,
        )
        return 0

    if not target.is_dir():
        sys.stderr.write(f"[inspect_trajectory] path not found: {target}\n")
        return 2

    show_extras = not (args.reasoning_only or args.tools_only or args.turn is not None)
    meta_path = target / "meta.json"
    if show_extras and meta_path.is_file():
        print(f"=== META ({meta_path}) ===")
        print(meta_path.read_text(encoding="utf-8").rstrip())
        print()

    sessions = sorted(target.glob("session-*.json"))
    if not sessions:
        sys.stderr.write(f"[inspect_trajectory] WARNING: no session-*.json found in {target}\n")
    for s in sessions:
        render_session(
            s,
            reasoning_only=args.reasoning_only,
            tools_only=args.tools_only,
            turn_filter=args.turn,
            output_limit=args.max_tool_output,
        )

    if show_extras:
        for label, fname in (("SUMMARY", "summary.json"), ("GATES", "gates.json")):
            p = target / fname
            if p.is_file():
                print(f"=== {label} ({p}) ===")
                print(p.read_text(encoding="utf-8").rstrip())
                print()
        diff_path = target / "changes.diff"
        if not args.no_diff and diff_path.is_file() and diff_path.stat().st_size > 0:
            print(f"=== CHANGES DIFF ({diff_path}) ===")
            print(diff_path.read_text(encoding="utf-8").rstrip())

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
