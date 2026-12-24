#!/usr/bin/env python3
"""Extract trajectory, token, latency, and throughput metrics from coder trials.

Accepts one or more trial log directories (containing ``session-*.json``) or a
root directory such as ``semantics_probes/dx_loop_logs`` and recursively
discovers every trial beneath it.  Standard-library Python 3 only.

Exact provider-reported fields (``tokens.input``, ``tokens.output``,
``tokens.reasoning``, ``tokens.cache.read``/``write``) are kept separate from
estimated splits.  OpenCode's ``tokens.output`` lumps visible assistant text and
tool-call tokens together, so the visible-text/tool-call split is exact for
single-category turns and a character-proportional estimate for mixed turns;
the record marks this explicitly.
"""

from __future__ import annotations

import argparse
import collections
import datetime as _dt
import json
import math
import re
import sqlite3
import sys
from pathlib import Path
from typing import Any

TRIAL_RE = re.compile(
    r"^(?P<campaign>[^-]+)-(?P<eval>.+)-iter-(?P<iter>\d+)-(?P<ts>\d{8}-\d{6})$"
)
DIFF_RE = re.compile(r"^diff\s+\S+\s+(\S+)\s+(\S+)")
ONLY_RE = re.compile(r"^Only in\s+([^:]+):\s*(.+)$")


def load_json(path: Path) -> Any:
    try:
        with path.open("r", encoding="utf-8") as handle:
            return json.load(handle)
    except (OSError, json.JSONDecodeError):
        return None


def parse_iso(value: str | None) -> _dt.datetime | None:
    if not value:
        return None
    try:
        return _dt.datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None


def percentile(sorted_values: list[float], fraction: float) -> float:
    if not sorted_values:
        return 0.0
    index = max(0, math.ceil(fraction * len(sorted_values)) - 1)
    return float(sorted_values[index])


def distribution(values: list[float]) -> dict[str, float | int]:
    if not values:
        return {"count": 0, "min": 0.0, "mean": 0.0, "median": 0.0, "p95": 0.0, "max": 0.0}
    ordered = sorted(values)
    count = len(ordered)
    return {
        "count": count,
        "min": round(ordered[0], 3),
        "mean": round(sum(ordered) / count, 3),
        "median": round(percentile(ordered, 0.5), 3),
        "p95": round(percentile(ordered, 0.95), 3),
        "max": round(ordered[-1], 3),
    }


def discover_trials(paths: list[str]) -> list[Path]:
    trials: set[Path] = set()
    for raw in paths:
        path = Path(raw).expanduser().resolve()
        if not path.exists():
            continue
        if path.is_file():
            path = path.parent
        if any(path.glob("session-*.json")) or (path / "summary.json").is_file():
            trials.add(path)
            continue
        for candidate in path.rglob("session-*.json"):
            trials.add(candidate.parent)
        for candidate in path.rglob("summary.json"):
            trials.add(candidate.parent)
    return sorted(trials, key=lambda item: item.name)


def parse_diff(path: Path) -> tuple[list[str], dict[str, int]]:
    if not path.is_file():
        return [], {"files": 0, "added": 0, "removed": 0}
    files: set[str] = set()
    added = 0
    removed = 0
    with path.open("r", encoding="utf-8", errors="replace") as handle:
        for line in handle:
            match = DIFF_RE.match(line)
            if match:
                target = match.group(2)
                files.add(target[len("/work/") :] if target.startswith("/work/") else target)
                continue
            match = ONLY_RE.match(line)
            if match:
                directory = match.group(1).strip()
                name = match.group(2).strip()
                if directory.startswith("/work/"):
                    directory = directory[len("/work/") :]
                elif directory == "/work":
                    directory = ""
                files.add(f"{directory}/{name}" if directory else name)
                continue
            if line.startswith("+") and not line.startswith("+++"):
                added += 1
            elif line.startswith("-") and not line.startswith("---"):
                removed += 1
    return sorted(files), {"files": len(files), "added": added, "removed": removed}


def mcp_elapsed_ms(state: dict[str, Any]) -> float | None:
    content = state.get("content")
    texts: list[str] = []
    if isinstance(content, str):
        texts.append(content)
    elif isinstance(content, list):
        for item in content:
            if isinstance(item, dict) and isinstance(item.get("text"), str):
                texts.append(item["text"])
    for text in texts:
        try:
            payload = json.loads(text)
        except json.JSONDecodeError:
            continue
        if isinstance(payload, dict) and isinstance(payload.get("elapsed_ms"), (int, float)):
            return float(payload["elapsed_ms"])
    return None


def tool_latency_ms(tool: dict[str, Any]) -> tuple[float | None, float | None]:
    timing = tool.get("time")
    if not isinstance(timing, dict):
        return None, None
    created = timing.get("created")
    ran = timing.get("ran")
    completed = timing.get("completed")
    queue = float(ran - created) if isinstance(ran, (int, float)) and isinstance(created, (int, float)) else None
    execution = (
        float(completed - ran)
        if isinstance(completed, (int, float)) and isinstance(ran, (int, float))
        else float(completed - created)
        if isinstance(completed, (int, float)) and isinstance(created, (int, float))
        else None
    )
    return queue, execution


def split_output_tokens(output_tokens: int, text_chars: int, tool_chars: int) -> tuple[int, int, bool]:
    if output_tokens <= 0:
        return 0, 0, False
    if text_chars and not tool_chars:
        return output_tokens, 0, False
    if tool_chars and not text_chars:
        return 0, output_tokens, False
    if not text_chars and not tool_chars:
        return 0, 0, False
    text_tokens = int(round(output_tokens * text_chars / (text_chars + tool_chars)))
    return text_tokens, output_tokens - text_tokens, True


def process_session(path: Path) -> dict[str, Any]:
    data = load_json(path) or {}
    info = data.get("info") or {}
    messages = data.get("messages") or []
    turns: list[dict[str, Any]] = []
    finish_reasons: collections.Counter[str] = collections.Counter()
    length_turns: list[int] = []
    tool_counts: collections.Counter[str] = collections.Counter()
    tool_errors: collections.Counter[str] = collections.Counter()
    tool_exec_ms: dict[str, list[float]] = collections.defaultdict(list)
    tool_mcp_ms: dict[str, list[float]] = collections.defaultdict(list)
    tool_exec_values: dict[str, list[float]] = collections.defaultdict(list)
    tool_mcp_values: dict[str, list[float]] = collections.defaultdict(list)
    turn_tps: list[float] = []
    generation_seconds = 0.0
    generated_tokens = 0
    visible_text_tokens = 0
    tool_call_tokens = 0
    estimated_split_turns = 0
    peak_reasoning = (0, 0)
    peak_output = (0, 0)
    turn_index = 0

    for message in messages:
        if message.get("type") != "assistant":
            continue
        turn_index += 1
        tokens = message.get("tokens") or {}
        cache = tokens.get("cache") or {}
        input_tokens = int(tokens.get("input") or 0)
        output_tokens = int(tokens.get("output") or 0)
        reasoning_tokens = int(tokens.get("reasoning") or 0)
        cache_read = int(cache.get("read") or 0)
        cache_write = int(cache.get("write") or 0)
        finish = message.get("finish") or message.get("rawFinish") or "unknown"
        finish_reasons[finish] += 1
        if finish == "length" or message.get("rawFinish") == "length":
            length_turns.append(turn_index)

        content = message.get("content") or []
        text_chars = sum(len(part.get("text") or "") for part in content if part.get("type") == "text")
        reasoning_chars = sum(
            len(part.get("text") or "") for part in content if part.get("type") == "reasoning"
        )
        tool_parts = [part for part in content if part.get("type") == "tool"]
        tool_chars = sum(
            len(json.dumps((part.get("state") or {}).get("input") or {}, sort_keys=True))
            for part in tool_parts
        )
        text_split, tool_split, estimated = split_output_tokens(
            output_tokens, text_chars, tool_chars
        )
        visible_text_tokens += text_split
        tool_call_tokens += tool_split
        if estimated:
            estimated_split_turns += 1

        if reasoning_tokens > peak_reasoning[1]:
            peak_reasoning = (turn_index, reasoning_tokens)
        if output_tokens > peak_output[1]:
            peak_output = (turn_index, output_tokens)

        timing = message.get("time") or {}
        created = timing.get("created")
        first_token = timing.get("firstToken")
        streamed = timing.get("streamed")
        completed = timing.get("completed")
        generation_ms = (
            float(streamed - first_token)
            if isinstance(streamed, (int, float)) and isinstance(first_token, (int, float))
            else None
        )
        tool_ms = (
            float(completed - streamed)
            if isinstance(completed, (int, float)) and isinstance(streamed, (int, float))
            else None
        )
        turn_generated = output_tokens + reasoning_tokens
        if generation_ms and generation_ms > 0:
            generation_seconds += generation_ms / 1000.0
            generated_tokens += turn_generated
            turn_tps.append(turn_generated * 1000.0 / generation_ms)

        tools: list[dict[str, Any]] = []
        for part in tool_parts:
            name = str(part.get("name") or "unknown")
            state = part.get("state") or {}
            status = str(state.get("status") or "unknown")
            tool_counts[name] += 1
            if status == "error":
                tool_errors[name] += 1
            queue_ms, exec_ms = tool_latency_ms(part)
            if exec_ms is not None:
                tool_exec_ms[name].append(exec_ms)
                tool_exec_values[name].append(exec_ms)
            elapsed = mcp_elapsed_ms(state)
            if elapsed is not None:
                tool_mcp_ms[name].append(elapsed)
                tool_mcp_values[name].append(elapsed)
            tools.append(
                {
                    "name": name,
                    "status": status,
                    "input": state.get("input"),
                    "error": state.get("error"),
                    "mcp_elapsed_ms": elapsed,
                    "queue_ms": queue_ms,
                    "exec_ms": exec_ms,
                    "time": part.get("time"),
                }
            )

        turns.append(
            {
                "turn": turn_index,
                "session_id": info.get("id"),
                "finish": finish,
                "raw_finish": message.get("rawFinish"),
                "tokens": {
                    "input": input_tokens,
                    "output": output_tokens,
                    "reasoning": reasoning_tokens,
                    "cache_read": cache_read,
                    "cache_write": cache_write,
                },
                "timing": {
                    "created": created,
                    "first_token": first_token,
                    "streamed": streamed,
                    "completed": completed,
                    "ttft_ms": (first_token - created)
                    if isinstance(first_token, (int, float)) and isinstance(created, (int, float))
                    else None,
                    "generation_ms": generation_ms,
                    "tool_ms": tool_ms,
                    "total_ms": (completed - created)
                    if isinstance(completed, (int, float)) and isinstance(created, (int, float))
                    else None,
                },
                "text_chars": text_chars,
                "reasoning_chars": reasoning_chars,
                "tool_input_chars": tool_chars,
                "visible_text_tokens_split": text_split,
                "tool_call_tokens_split": tool_split,
                "token_split_estimated": estimated,
                "generation_tps": round(turn_generated * 1000.0 / generation_ms, 3)
                if generation_ms and generation_ms > 0
                else None,
                "tools": tools,
            }
        )

    info_tokens = info.get("tokens") or {}
    info_cache = info_tokens.get("cache") or {}
    total_input = int(info_tokens.get("input") or 0) + int(info_cache.get("read") or 0) + int(
        info_cache.get("write") or 0
    )
    return {
        "session_id": info.get("id"),
        "agent": info.get("agent"),
        "model": info.get("model"),
        "outcome": info.get("outcome"),
        "title": info.get("title"),
        "time": info.get("time"),
        "tokens": {
            "input_uncached": int(info_tokens.get("input") or 0),
            "cache_read": int(info_cache.get("read") or 0),
            "cache_write": int(info_cache.get("write") or 0),
            "total_input": total_input,
            "cache_hit_ratio": round(int(info_cache.get("read") or 0) / total_input, 6)
            if total_input
            else 0.0,
            "output_exact": int(info_tokens.get("output") or 0),
            "reasoning_exact": int(info_tokens.get("reasoning") or 0),
            "visible_text_tokens": visible_text_tokens,
            "tool_call_tokens": tool_call_tokens,
            "token_split_estimated": estimated_split_turns > 0,
            "estimated_split_turns": estimated_split_turns,
            "peak_turn_reasoning": {"turn": peak_reasoning[0], "tokens": peak_reasoning[1]},
            "peak_turn_output": {"turn": peak_output[0], "tokens": peak_output[1]},
        },
        "finish_reasons": dict(finish_reasons),
        "finish_length_turns": length_turns,
        "turns": turns,
        "tool_counts": dict(tool_counts),
        "tool_errors": dict(tool_errors),
        "tool_exec_ms": {name: distribution(values) for name, values in tool_exec_ms.items()},
        "tool_mcp_elapsed_ms": {
            name: distribution(values) for name, values in tool_mcp_ms.items()
        },
        "tool_exec_ms_values": dict(tool_exec_values),
        "tool_mcp_elapsed_ms_values": dict(tool_mcp_values),
        "throughput": {
            "generation_seconds": round(generation_seconds, 3),
            "generated_tokens": generated_tokens,
            "weighted_tps": round(generated_tokens / generation_seconds, 3)
            if generation_seconds > 0
            else 0.0,
            "per_turn_tps": distribution(turn_tps),
        },
    }


def inspect_db(path: Path) -> dict[str, Any] | None:
    if not path.is_file():
        return None
    try:
        connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    except sqlite3.Error:
        return {"path": str(path), "error": "unreadable"}
    try:
        tables = [
            row[0]
            for row in connection.execute(
                "select name from sqlite_master where type='table' order by name"
            )
        ]
        sessions: list[dict[str, Any]] = []
        if "session_v2" in tables:
            required = {
                "id",
                "agent",
                "model",
                "tokens_input",
                "tokens_output",
                "tokens_reasoning",
                "tokens_cache_read",
                "tokens_cache_write",
                "time_created",
                "time_updated",
                "time_busy",
                "time_idle",
                "idle_outcome",
            }
            available = {
                row[1] for row in connection.execute("pragma table_info(session_v2)")
            }
            if required <= available:
                for row in connection.execute(
                    "select id, agent, model, tokens_input, tokens_output, "
                    "tokens_reasoning, tokens_cache_read, tokens_cache_write, "
                    "time_created, time_updated, time_busy, time_idle, idle_outcome "
                    "from session_v2"
                ):
                    model = row[2]
                    if isinstance(model, str):
                        try:
                            model = json.loads(model)
                        except json.JSONDecodeError:
                            pass
                    sessions.append(
                        {
                            "id": row[0],
                            "agent": row[1],
                            "model": model,
                            "tokens_input": row[3],
                            "tokens_output": row[4],
                            "tokens_reasoning": row[5],
                            "tokens_cache_read": row[6],
                            "tokens_cache_write": row[7],
                            "time_created": row[8],
                            "time_updated": row[9],
                            "time_busy": row[10],
                            "time_idle": row[11],
                            "idle_outcome": row[12],
                        }
                    )
        counts: dict[str, int] = {}
        for table in ("session_message", "session_part", "event"):
            if table in tables:
                counts[table] = connection.execute(
                    f"select count(*) from {table}"
                ).fetchone()[0]
    except sqlite3.Error as error:
        return {"path": str(path), "error": str(error)}
    finally:
        connection.close()
    return {
        "path": str(path),
        "tables": tables,
        "trajectory_tables": [
            name
            for name in ("session_v2", "session_message", "session_part", "event")
            if name in tables
        ],
        "sessions": sessions,
        "row_counts": counts,
        "note": (
            "session_v2 carries the same token/timing fields as session-*.json; "
            "session_message/session_part data mirrors the exported JSON, so no "
            "additional visible-text/tool-call token split is available"
        ),
    }


def process_trial(trial_dir: Path) -> dict[str, Any]:
    summary = load_json(trial_dir / "summary.json") or {}
    meta = load_json(trial_dir / "meta.json") or {}
    gates = load_json(trial_dir / "gates.json")
    entrypoint_debug = load_json(trial_dir / "entrypoint-debug.json")
    modified_files, diff_stats = parse_diff(trial_dir / "changes.diff")
    session_paths = sorted(trial_dir.glob("session-*.json"))
    sessions = [process_session(path) for path in session_paths]
    primary = max(sessions, key=lambda item: len(item["turns"])) if sessions else None

    match = TRIAL_RE.match(trial_dir.name)
    parts = match.groupdict() if match else {}
    started = parse_iso(meta.get("started_utc"))
    finished = parse_iso(summary.get("finished_utc"))
    wall_seconds = (finished - started).total_seconds() if started and finished else None
    if wall_seconds is None and primary:
        timing = primary.get("time") or {}
        created = timing.get("created")
        idle = timing.get("idle") or timing.get("updated")
        if isinstance(created, (int, float)) and isinstance(idle, (int, float)):
            wall_seconds = (idle - created) / 1000.0

    all_turns = [turn for session in sessions for turn in session["turns"]]
    finish_reasons: collections.Counter[str] = collections.Counter()
    tool_counts: collections.Counter[str] = collections.Counter()
    tool_errors: collections.Counter[str] = collections.Counter()
    length_turns: list[dict[str, Any]] = []
    for session in sessions:
        finish_reasons.update(session["finish_reasons"])
        tool_counts.update(session["tool_counts"])
        tool_errors.update(session["tool_errors"])
        for turn in session["finish_length_turns"]:
            length_turns.append({"session_id": session["session_id"], "turn": turn})

    tokens = {
        "input_uncached": sum(session["tokens"]["input_uncached"] for session in sessions),
        "cache_read": sum(session["tokens"]["cache_read"] for session in sessions),
        "cache_write": sum(session["tokens"]["cache_write"] for session in sessions),
        "output_exact": sum(session["tokens"]["output_exact"] for session in sessions),
        "reasoning_exact": sum(session["tokens"]["reasoning_exact"] for session in sessions),
        "visible_text_tokens": sum(session["tokens"]["visible_text_tokens"] for session in sessions),
        "tool_call_tokens": sum(session["tokens"]["tool_call_tokens"] for session in sessions),
        "token_split_estimated": any(
            session["tokens"]["token_split_estimated"] for session in sessions
        ),
        "estimated_split_turns": sum(
            session["tokens"]["estimated_split_turns"] for session in sessions
        ),
        "peak_turn_reasoning": max(
            (session["tokens"]["peak_turn_reasoning"] for session in sessions),
            key=lambda item: item["tokens"],
            default={"turn": 0, "tokens": 0},
        ),
        "peak_turn_output": max(
            (session["tokens"]["peak_turn_output"] for session in sessions),
            key=lambda item: item["tokens"],
            default={"turn": 0, "tokens": 0},
        ),
    }
    tokens["total_input"] = (
        tokens["input_uncached"] + tokens["cache_read"] + tokens["cache_write"]
    )
    tokens["cache_hit_ratio"] = (
        round(tokens["cache_read"] / tokens["total_input"], 6)
        if tokens["total_input"]
        else 0.0
    )

    generation_seconds = sum(session["throughput"]["generation_seconds"] for session in sessions)
    generated_tokens = sum(session["throughput"]["generated_tokens"] for session in sessions)
    per_turn_tps = [
        turn["generation_tps"] for turn in all_turns if turn.get("generation_tps") is not None
    ]
    exec_values: dict[str, list[float]] = collections.defaultdict(list)
    mcp_values: dict[str, list[float]] = collections.defaultdict(list)
    for session in sessions:
        for name, values in session["tool_exec_ms_values"].items():
            exec_values[name].extend(values)
        for name, values in session["tool_mcp_elapsed_ms_values"].items():
            mcp_values[name].extend(values)

    return {
        "trial_dir": str(trial_dir),
        "trial_id": trial_dir.name,
        "campaign": parts.get("campaign"),
        "eval": parts.get("eval"),
        "iter": int(parts["iter"]) if parts.get("iter") else None,
        "timestamp": parts.get("ts"),
        "crate_name": meta.get("crate_name"),
        "model": (primary or {}).get("model"),
        "workflow": meta.get("workflow"),
        "read_only": summary.get("read_only", meta.get("read_only")),
        "image": meta.get("image"),
        "image_id": meta.get("image_id"),
        "repo_head": meta.get("repo_head"),
        "started_utc": meta.get("started_utc"),
        "finished_utc": summary.get("finished_utc"),
        "wall_seconds": round(wall_seconds, 3) if wall_seconds is not None else None,
        "agent_exit_code": summary.get("agent_exit_code"),
        "gates_ok": summary.get("gates_ok"),
        "gates": gates,
        "entrypoint_debug": entrypoint_debug,
        "modified_files": modified_files,
        "diff_stats": diff_stats,
        "sessions": [
            {
                "session_id": session["session_id"],
                "agent": session["agent"],
                "model": session["model"],
                "outcome": session["outcome"],
                "title": session["title"],
                "time": session["time"],
                "tokens": session["tokens"],
                "finish_reasons": session["finish_reasons"],
                "finish_length_turns": session["finish_length_turns"],
                "throughput": session["throughput"],
            }
            for session in sessions
        ],
        "finish_reasons": dict(finish_reasons),
        "finish_length_turns": length_turns,
        "tool_calls": {
            "total": sum(tool_counts.values()),
            "errors": sum(tool_errors.values()),
            "by_tool": dict(sorted(tool_counts.items())),
            "errors_by_tool": dict(sorted(tool_errors.items())),
            "exec_ms": {
                name: distribution(values) for name, values in sorted(exec_values.items())
            },
            "mcp_elapsed_ms": {
                name: distribution(values) for name, values in sorted(mcp_values.items())
            },
        },
        "tokens": tokens,
        "throughput": {
            "generation_seconds": round(generation_seconds, 3),
            "generated_tokens": generated_tokens,
            "weighted_tps": round(generated_tokens / generation_seconds, 3)
            if generation_seconds > 0
            else 0.0,
            "per_turn_tps": distribution(per_turn_tps),
        },
        "turns": all_turns,
        "opencode_db": inspect_db(trial_dir / "opencode.db"),
    }


def format_tokens(value: int) -> str:
    if value >= 1_000_000:
        return f"{value / 1_000_000:.2f}M"
    if value >= 1_000:
        return f"{value / 1_000:.1f}k"
    return str(value)


def render_markdown(records: list[dict[str, Any]]) -> str:
    lines = [
        "| Trial | Eval | Iter | Gates | Wall s | Turns | Tools | Tool err | Length turns | Output | Reasoning | Gen t/s |",
        "|---|---|---:|:---:|---:|---:|---:|---:|:---:|---:|---:|---:|",
    ]
    for record in records:
        gates = record.get("gates_ok")
        gates_text = "n/a" if gates is None else ("PASS" if gates else "FAIL")
        length_turns = record.get("finish_length_turns") or []
        length_text = ",".join(str(item["turn"]) for item in length_turns) or "-"
        lines.append(
            "| {trial} | {eval} | {iter} | {gates} | {wall} | {turns} | {tools} | {errors} | {length} | {out} | {reason} | {tps} |".format(
                trial=record["trial_id"],
                eval=record.get("eval") or "?",
                iter=record.get("iter") if record.get("iter") is not None else "?",
                gates=gates_text,
                wall=record.get("wall_seconds") if record.get("wall_seconds") is not None else "?",
                turns=len(record.get("turns") or []),
                tools=(record.get("tool_calls") or {}).get("total", 0),
                errors=(record.get("tool_calls") or {}).get("errors", 0),
                length=length_text,
                out=format_tokens(record["tokens"]["output_exact"]),
                reason=format_tokens(record["tokens"]["reasoning_exact"]),
                tps=(record.get("throughput") or {}).get("weighted_tps", 0.0),
            )
        )
    lines.append("")
    for record in records:
        lines.append(f"### {record['trial_id']}")
        lines.append("")
        model = record.get("model") or {}
        model_text = (
            f"{model.get('providerID')}/{model.get('id')}" if isinstance(model, dict) else str(model)
        )
        lines.append(f"- model: `{model_text}`, workflow: `{record.get('workflow')}`")
        lines.append(
            f"- outcome: `{record.get('agent_exit_code')}`, gates_ok: `{record.get('gates_ok')}`, wall: `{record.get('wall_seconds')}` s"
        )
        lines.append(
            f"- modified files: {', '.join(f'`{p}`' for p in record.get('modified_files') or []) or '-'}"
        )
        lines.append(
            f"- finish reasons: `{json.dumps(record.get('finish_reasons') or {}, sort_keys=True)}`; length turns: `{record.get('finish_length_turns') or []}`"
        )
        tokens = record["tokens"]
        lines.append(
            "- tokens: input={input_uncached} uncached + {cache_read} cache-read + {cache_write} cache-write = {total_input} total; cache hit={hit:.2%}; output={out} (exact), reasoning={reason} (exact), visible text≈{text}, tool calls≈{tool} (estimated split: {estimated})".format(
                input_uncached=format_tokens(tokens["input_uncached"]),
                cache_read=format_tokens(tokens["cache_read"]),
                cache_write=format_tokens(tokens["cache_write"]),
                total_input=format_tokens(tokens["total_input"]),
                hit=tokens["cache_hit_ratio"],
                out=format_tokens(tokens["output_exact"]),
                reason=format_tokens(tokens["reasoning_exact"]),
                text=format_tokens(tokens["visible_text_tokens"]),
                tool=format_tokens(tokens["tool_call_tokens"]),
                estimated=tokens["token_split_estimated"],
            )
        )
        throughput = record["throughput"]
        lines.append(
            f"- generation: {throughput['generated_tokens']} tokens in {throughput['generation_seconds']} s = {throughput['weighted_tps']} t/s weighted; per-turn t/s `{json.dumps(throughput['per_turn_tps'], sort_keys=True)}`"
        )
        lines.append(
            f"- peak per-turn reasoning: `{json.dumps(tokens['peak_turn_reasoning'], sort_keys=True)}`; peak output: `{json.dumps(tokens['peak_turn_output'], sort_keys=True)}`"
        )
        tool_calls = record["tool_calls"]
        lines.append(
            f"- tool calls: {tool_calls['total']} total, {tool_calls['errors']} errors; by tool `{json.dumps(tool_calls['by_tool'], sort_keys=True)}`"
        )
        if tool_calls["mcp_elapsed_ms"]:
            lines.append(
                f"- MCP elapsed_ms stats: `{json.dumps(tool_calls['mcp_elapsed_ms'], sort_keys=True)}`"
            )
        if tool_calls["exec_ms"]:
            lines.append(
                f"- tool execution ms stats: `{json.dumps(tool_calls['exec_ms'], sort_keys=True)}`"
            )
        db_info = record.get("opencode_db")
        if db_info:
            lines.append(f"- opencode.db: `{json.dumps(db_info, sort_keys=True)}`")
        lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", help="Trial log directory or root directory to scan")
    parser.add_argument("--json", dest="json_path", help="Write full records to this JSON file")
    parser.add_argument(
        "--jsonl", dest="jsonl_path", help="Write one full record per line to this JSONL file"
    )
    parser.add_argument(
        "--no-turns",
        action="store_true",
        help="Omit the per-turn tool trace from JSON output (keeps aggregates)",
    )
    args = parser.parse_args(argv)

    trial_dirs = discover_trials(args.paths)
    if not trial_dirs:
        print("no trial directories found", file=sys.stderr)
        return 1
    records = [process_trial(path) for path in trial_dirs]
    print(render_markdown(records))

    output_records = records
    if args.no_turns:
        output_records = []
        for record in records:
            clone = dict(record)
            clone.pop("turns", None)
            output_records.append(clone)

    if args.json_path:
        target = Path(args.json_path)
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("w", encoding="utf-8") as handle:
            json.dump(output_records, handle, indent=2, sort_keys=False)
            handle.write("\n")
    if args.jsonl_path:
        target = Path(args.jsonl_path)
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("w", encoding="utf-8") as handle:
            for record in output_records:
                handle.write(json.dumps(record, sort_keys=False))
                handle.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())