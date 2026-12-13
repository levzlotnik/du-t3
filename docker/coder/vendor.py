#!/usr/bin/env python3
"""Build a minimal offline Cargo directory source containing ONLY the 5 public
userspace `du-t3` crates and their 3 proc-macro dependencies (`proc-macro2`,
`quote`, `unicode-ident`). `du-t3-driver` and `du-t3-corpus` are excluded."""

import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
from pathlib import Path

SRC_ROOT = Path("/src")
OUT_VENDOR = Path("/out/vendor")
PUBLIC_CRATES = [
    "du-t3-core",
    "du-t3-builtins",
    "du-t3-macros",
    "du-t3-std",
    "du-t3",
]


def load_workspace_meta() -> tuple[dict, dict]:
    with (SRC_ROOT / "Cargo.toml").open("rb") as f:
        ws = tomllib.load(f)["workspace"]
    return ws["package"], ws.get("dependencies", {})


def format_toml_value(val) -> str:
    if isinstance(val, str):
        return json.dumps(val)
    if isinstance(val, list):
        return "[" + ", ".join(format_toml_value(v) for v in val) + "]"
    if isinstance(val, dict):
        parts = [f"{k} = {format_toml_value(v)}" for k, v in val.items()]
        return "{ " + ", ".join(parts) + " }"
    if isinstance(val, bool):
        return "true" if val else "false"
    return str(val)


def sanitize_manifest(crate_dir: Path, ws_pkg: dict, ws_deps: dict) -> str:
    text = crate_dir.joinpath("Cargo.toml").read_text(encoding="utf-8")
    out_lines: list[str] = []
    in_dev_deps = False

    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_dev_deps = stripped == "[dev-dependencies]"
            if in_dev_deps:
                continue
            out_lines.append(line)
            continue
        if in_dev_deps:
            continue

        m_pkg = re.match(r"^([A-Za-z0-9_-]+)\.workspace\s*=\s*true\s*$", stripped)
        if m_pkg:
            key = m_pkg.group(1)
            out_lines.append(f"{key} = {format_toml_value(ws_pkg[key])}")
            continue

        m_ws_dep = re.match(
            r"^([A-Za-z0-9_-]+)\s*=\s*\{\s*workspace\s*=\s*true\s*\}\s*$",
            stripped,
        )
        if m_ws_dep:
            dep = m_ws_dep.group(1)
            out_lines.append(f"{dep} = {format_toml_value(ws_deps[dep])}")
            continue

        line = re.sub(r',\s*path\s*=\s*"[^"]*"', "", line)
        line = re.sub(r'path\s*=\s*"[^"]*"\s*,\s*', "", line)
        out_lines.append(line)

    return "\n".join(out_lines) + "\n"


def vendor_external_deps() -> None:
    OUT_VENDOR.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="du-t3-seed-") as tmp:
        seed = Path(tmp)
        (seed / "src").mkdir()
        (seed / "src" / "lib.rs").write_text("", encoding="utf-8")
        (seed / "Cargo.toml").write_text(
            '[package]\n'
            'name = "du-t3-vendor-seed"\n'
            'version = "0.1.0"\n'
            'edition = "2024"\n\n'
            '[dependencies]\n'
            f'du-t3 = {{ path = "{SRC_ROOT}/crates/du-t3" }}\n',
            encoding="utf-8",
        )
        shutil.copy2(SRC_ROOT / "Cargo.lock", seed / "Cargo.lock")
        subprocess.run(
            [
                "cargo",
                "vendor",
                "--manifest-path",
                str(seed / "Cargo.toml"),
                str(OUT_VENDOR),
            ],
            check=True,
        )


def vendor_public_crates() -> None:
    ws_pkg, ws_deps = load_workspace_meta()
    for name in PUBLIC_CRATES:
        src_crate = SRC_ROOT / "crates" / name
        dst_crate = OUT_VENDOR / name
        if dst_crate.exists():
            shutil.rmtree(dst_crate)
        dst_crate.mkdir(parents=True)
        shutil.copytree(src_crate / "src", dst_crate / "src")
        (dst_crate / "Cargo.toml").write_text(
            sanitize_manifest(src_crate, ws_pkg, ws_deps),
            encoding="utf-8",
        )
        (dst_crate / ".cargo-checksum.json").write_text(
            '{"files":{}}\n',
            encoding="utf-8",
        )


def main() -> None:
    vendor_external_deps()
    vendor_public_crates()


if __name__ == "__main__":
    main()
