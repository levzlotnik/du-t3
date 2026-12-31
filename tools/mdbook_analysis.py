#!/usr/bin/env python3
"""mdBook preprocessor that populates `<div class="dtt-flow" ... data-analyze>`
blocks by running `cargo du-t3 analysis --code-file ...` with content-hashed
caching under `target/book-analysis/`.

Usage in Markdown:

    <div class="dtt-flow" data-preset="pipeline" data-analyze
         data-stages="macro,expanded,abi,dtt">

    ```rust,pane-surface
    zenum Switch { On, Off }
    ```

    </div>

Optional attributes on `<div class="dtt-flow">`:
  - `data-stages="macro,expanded,abi,dtt"` (default: all four stages)
  - `data-item="Switch"` (passed as `--item` to `analysis`)
  - `data-project-dir="examples/bytecode"` (default: `examples/bytecode`)
  - `data-max-lines="120"` (optional per-pane line cap; `0` means unlimited)
"""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

REPO_ROOT = Path(__file__).resolve().parent.parent
CACHE_DIR = REPO_ROOT / "target" / "book-analysis"
DEFAULT_PROJECT_DIR = "examples/bytecode"
DEFAULT_STAGES = ("macro", "expanded", "abi", "dtt")

MARKER_RE = re.compile(r"/\*\[\d+\*/|/\*\]\*/")
FLOW_RE = re.compile(
    r'(<div\b[^>]*\bclass="[^"]*\bdtt-flow\b[^"]*"[^>]*\bdata-analyze\b[^>]*>)'
    r"(.*?)"
    r"(</div>)",
    re.DOTALL,
)
ATTR_RE = re.compile(r'([\w-]+)(?:\s*=\s*"([^"]*)")?')
SURFACE_FENCE_RE = re.compile(
    r"(```rust,pane-surface[^\n]*\n)(.*?)(\n```)",
    re.DOTALL,
)

STAGE_META = {
    "macro": ("macro.json", "json", "pane-macro"),
    "expanded": ("expanded.rs", "rust", "pane-lowered"),
    "abi": ("abi.json", "json", "pane-abi"),
    "dtt": ("dtt.json", "json", "pane-ir"),
}


def find_cargo_du_t3() -> str:
    """Locate `cargo-du-t3`, preferring the local debug build."""
    local_debug = REPO_ROOT / "target" / "debug" / "cargo-du-t3"
    if local_debug.is_file() and os.access(local_debug, os.X_OK):
        return str(local_debug)
    local_release = REPO_ROOT / "target" / "release" / "cargo-du-t3"
    if local_release.is_file() and os.access(local_release, os.X_OK):
        return str(local_release)
    found = shutil.which("cargo-du-t3")
    if found:
        return found
    raise RuntimeError(
        "could not find `cargo-du-t3` in target/{debug,release}/ or PATH"
    )


def parse_attrs(open_tag: str) -> dict[str, str]:
    """Parse HTML attributes from an opening `<div>` tag."""
    return {k: v for k, v in ATTR_RE.findall(open_tag)}


def truncate_lines(text: str, max_lines: int) -> str:
    """Optionally cap long generated panes with a trailing summary line."""
    text = text.rstrip("\n")
    if max_lines <= 0:
        return text
    lines = text.splitlines()
    if len(lines) <= max_lines:
        return text
    omitted = len(lines) - max_lines
    return "\n".join(lines[:max_lines]) + f"\n... ({omitted} more lines omitted)"


def run_analysis(
    binary: str,
    snippet: str,
    stages: list[str],
    project_dir: str,
    item: str | None,
) -> dict[str, str]:
    """Run `cargo-du-t3 analysis` with a SHA-256 cache under `CACHE_DIR`."""
    key_payload = json.dumps(
        {
            "snippet": snippet,
            "stages": stages,
            "project_dir": project_dir,
            "item": item,
        },
        sort_keys=True,
    )
    digest = hashlib.sha256(key_payload.encode("utf-8")).hexdigest()[:16]
    out_dir = CACHE_DIR / digest

    needed = {s: STAGE_META[s][0] for s in stages}
    if not all((out_dir / fname).is_file() for fname in needed.values()):
        out_dir.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(
            mode="w", suffix=".rs", delete=False, encoding="utf-8"
        ) as tmp:
            tmp.write(snippet)
            tmp_path = Path(tmp.name)
        try:
            cmd = [binary, "analysis", "--pretty", "--out-dir", str(out_dir)]
            for stage in stages:
                cmd.extend(["--stage", stage])
            cmd.extend(["--code-file", str(tmp_path)])
            cmd.extend(["--project-dir", str(REPO_ROOT / project_dir)])
            if item:
                cmd.extend(["--item", item])
            proc = subprocess.run(
                cmd,
                cwd=str(REPO_ROOT),
                capture_output=True,
                text=True,
                check=False,
            )
            if proc.returncode != 0:
                raise RuntimeError(
                    f"`cargo-du-t3 analysis` failed ({proc.returncode}):\n{proc.stderr}"
                )
        finally:
            tmp_path.unlink(missing_ok=True)

    return {
        stage: (out_dir / fname).read_text(encoding="utf-8")
        for stage, fname in needed.items()
    }


def render_panes(outputs: dict[str, str], stages: list[str], max_lines: int) -> str:
    """Format generated stage outputs as fenced mdBook pane blocks.

    When multiple IR stages (`macro`, `abi`, `dtt`) are requested, the second
    and subsequent IR panes carry `,alt` so they become toggle tabs in the
    third column of the `pipeline` preset.
    """
    blocks: list[str] = []
    ir_count = 0
    for stage in stages:
        _, lang, pane_cls = STAGE_META[stage]
        flags = pane_cls
        if stage in ("macro", "abi", "dtt"):
            if ir_count > 0:
                flags = f"{pane_cls},alt"
            ir_count += 1
        body = truncate_lines(outputs[stage], max_lines)
        blocks.append(f"```{lang},{flags}\n{body}\n```")
    return "\n\n".join(blocks)


def transform_markdown(content: str, binary: str) -> str:
    """Expand every `data-analyze` `dtt-flow` block in a markdown chapter."""

    def replace_flow(match: re.Match[str]) -> str:
        open_tag, inner, close_tag = match.group(1), match.group(2), match.group(3)
        fence = SURFACE_FENCE_RE.search(inner)
        if not fence:
            return match.group(0)
        attrs = parse_attrs(open_tag)
        raw_stages = attrs.get("data-stages", ",".join(DEFAULT_STAGES))
        stages = [
            s.strip()
            for s in raw_stages.split(",")
            if s.strip() in STAGE_META
        ]
        if not stages:
            stages = list(DEFAULT_STAGES)
        project_dir = attrs.get("data-project-dir", DEFAULT_PROJECT_DIR)
        item = attrs.get("data-item") or None
        max_lines_raw = attrs.get("data-max-lines", "0")
        try:
            max_lines = int(max_lines_raw)
        except ValueError:
            max_lines = 0

        snippet = MARKER_RE.sub("", fence.group(2))
        outputs = run_analysis(binary, snippet, stages, project_dir, item)
        generated = render_panes(outputs, stages, max_lines)
        surface_block = fence.group(0)
        return f"{open_tag}\n\n{surface_block}\n\n{generated}\n\n{close_tag}"

    return FLOW_RE.sub(replace_flow, content)


def walk_items(items: list[dict], binary: str) -> None:
    """Recursively transform all chapters in an mdBook JSON tree."""
    for item in items:
        chapter = item.get("Chapter")
        if not chapter:
            continue
        chapter["content"] = transform_markdown(chapter["content"], binary)
        sub_items = chapter.get("sub_items")
        if sub_items:
            walk_items(sub_items, binary)


def main() -> int:
    if len(sys.argv) >= 2 and sys.argv[1] == "supports":
        renderer = sys.argv[2] if len(sys.argv) >= 3 else ""
        return 0 if renderer in ("html", "") else 1

    payload = json.load(sys.stdin)
    if not isinstance(payload, list) or len(payload) != 2:
        print("expected [context, book] JSON array on stdin", file=sys.stderr)
        return 2
    _context, book = payload
    binary = find_cargo_du_t3()
    walk_items(book.get("sections", []), binary)
    json.dump(book, sys.stdout)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
