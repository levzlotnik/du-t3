# Task Index — delegated work specs

Each `T*.md` here is a **self-contained dispatch document**: a subagent given the file
needs nothing else from the conversation. Canon (all on disk, read-only for subagents):
`full_project.md` (the project design), `FINDINGS.md` (the probe record), `dtt_design.md`,
`dtt_design_rework.md`, `some_thoughts.md`, and `tmp/probe-*/` (the artifact archive).

## Protocol (standing)

- One task at a time. The agent identifies the task in chat; the user says go; ONE `general`
  subagent is dispatched with the task doc as its prompt.
- Subagents write ONLY what their doc's **Writes** section lists. `tmp/` is read-only for
  product tasks (T8's probe excepted — probes write under `tmp/probe-17/`).
- Toolchain: rustc pinned to the corpus-validated behavior — **1.99.1, edition 2024**
  (repo-root `rust-toolchain.toml`, channel + `components = ["rustc-dev", "rust-src"]`;
  migrated from 1.91.1 on 2026-10-26, trybuild blessings re-blessed under 1.99.1, the
  `tmp/probe-*/` artifacts remain 1.91.1-validated). `cargo build` / `cargo test` at
  the workspace root — plain cargo resolves to the pin inside the repo.
- The delegating agent verifies each result before reporting back: re-runs the build/tests,
  checks the touched-file set, spot-checks the golden comparison.

## Dependency graph

```
T1 workspace+dtt ──▶ T2 macro skeleton ──▶ T3 zstruct ──▶ T4 zenum ──▶ T5 decl zfn ──▶ T6 zfn ──▶ T7 theorem/proof syntax ──▶ T9 theorem/proof emitters
                                                                                              T8 Prop probe (user-called) ──▶ T9
```

Phase 4 (T10+): nested matches, tactics, the `dtt-driver` chain — spec'd when the slices
teach us what they need.

| task | doc | depends on |
|---|---|---|
| T1 | `T1-foundation-crate.md` | — |
| T2 | `T2-macro-skeleton.md` | T1 |
| T3 | `T3-zstruct-slice.md` | T2 |
| T4 | `T4-zenum-slice.md` | T3 |
| T5 | `T5-decl-zfn.md` | T4 |
| T6 | `T6-zfn-emitter.md` | T5 |
| T7 | `T7-theorem-proof-syntax.md` | T6 (parallelizable with T8) |
| T8 | `T8-prop-subscription-probe.md` | user-called, whenever |
| T9 | `T9-theorem-proof-emitters.md` | T7 + T8 |
