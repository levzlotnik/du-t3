"""Regression tests for the isolated userspace workspace template."""

from __future__ import annotations

import unittest
from pathlib import Path


REPO_ROOT = Path(__file__).resolve().parents[3]
PUBLIC_CRATES = ("du-t3-core", "du-t3-builtins", "du-t3-macros", "du-t3")


def section_keys(path: Path, section: str) -> set[str]:
    keys: set[str] = set()
    in_section = False
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            in_section = line == f"[{section}]"
            continue
        if in_section and "=" in line:
            keys.add(line.split("=", 1)[0].strip())
    return keys


class WorkspaceTemplateTest(unittest.TestCase):
    def test_public_crate_workspace_inheritance_is_satisfied(self) -> None:
        template = REPO_ROOT / "docker/coder/assets/du-t3-workspace.toml"
        provided = section_keys(template, "workspace.package")
        required: set[str] = set()
        for crate in PUBLIC_CRATES:
            manifest = REPO_ROOT / "crates" / crate / "Cargo.toml"
            for key in section_keys(manifest, "package"):
                if key.endswith(".workspace"):
                    required.add(key[: -len(".workspace")])
        missing = sorted(required - provided)
        self.assertFalse(missing, f"missing workspace.package keys: {missing}")


if __name__ == "__main__":
    unittest.main()
