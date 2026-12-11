# 06 — Full End-to-End System Architecture

This section documents how all workspace crates fit together, traces a single user source file from `du_t3::program!` expansion through `rustc` and `cargo-du-t3`, explains the `rustc_private` version-pinning boundary, and details the four-layer testing pyramid.

---

## Guiding Architectural Principles

1. **One kernel, zero parallel type checker**: `rustc`'s trait solver verifies every DTT term. `du-t3-core` stays minimal and zero-dependency; `du-t3-macros` stays untrusted; `du-t3-driver` adds proactive checks, totality (SCT), typed holes, and DX without ever bypassing `rustc`.
2. **One user dependency (`du-t3`)**: Downstream crates add only `du-t3 = "0.1"` and open files with `du_t3::setup!();` — never depending directly on `du-t3-core`, `du-t3-macros`, `du-t3-builtins`, or `du-t3-std`.
3. **One companion binary (`cargo-du-t3`)**: A single self-dispatching executable serves as `RUSTC_WORKSPACE_WRAPPER`, Cargo subcommand wrapper, `--json` CLI query engine, LSP server, and 9-tool MCP server — all in-process over `WorkspaceService`.
4. **Strict code hygiene**: Zero `syn` in proc-macros, docstrings (`///`, `//!`) only across the entire repository, every `.rs` file (`src/` and `tests/`) under 1000 LoC, and zero crate-level `#![allow(...)]` required in user code.

---

## Pages in This Section

1. **[`crate-graph.md`](crate-graph.md)** — the workspace dependency DAG across `crates/*` and `examples/*`.
2. **[`compilation-lifecycle.md`](compilation-lifecycle.md)** — end-to-end trace of one user file from `program! {}` through `rustc`, driver Phases 1/2/3, and CLI/LSP/MCP.
3. **[`toolchain-and-compat.md`](toolchain-and-compat.md)** — `rust-toolchain.toml` (`1.99.1`), `compat.rs` isolation boundary, stable vs `driver` feature split, and `-Znext-solver` posture.
4. **[`testing-strategy.md`](testing-strategy.md)** — the 4-layer verification pyramid and exact 5-command CI pipeline.
