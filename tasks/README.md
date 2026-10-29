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

Driver era (post-T10): Driver-A productize → Driver-B the diagnostics engine → Driver-C
cargo integration — spec'd by `full_project.md` §`dtt-driver` + `DIAGNOSTICS.md`; task docs
written when dispatched. Driver-A/B are buildable against the computational corpus (List/
Nat/ListBinOp/Concat) now; theorem-level diagnostics want T9.

## Status (updated 2026-10-27)

| task | doc | depends on | status |
|---|---|---|---|
| T1 | `T1-foundation-crate.md` | — | **done** — `7b95289` (audit: DeviationsButOk) |
| T2 | `T2-macro-skeleton.md` | T1 | **done** — `e4d8f69` (DeviationsButOk) |
| T3 | `T3-zstruct-slice.md` | T2 | **done** — `54b6187` (DeviationsButOk) |
| T3b | — (chat dispatch 2026-10-26) | T3 | **done** — `84f7908` (audit: Success) — coord aliases mint uniformly (author ruling) |
| T4 | `T4-zenum-slice.md` | T3 | **done** — `eb35f67` (DeviationsButOk; **F-T4-1** canon amendment — domain blanket E0210 post-split, per-ctor implants + explicit judgement bounds — ratified 2026-10-26) |
| T5 | `T5-decl-zfn.md` | T4 | **done** — `ddd3583` (DeviationsButOk; latent defect: multi-universe telescopes E0412 at the `Lambda` blankets — refused/re-spell decision open, see Housekeeping) |
| T6 | `T6-zfn-emitter.md` | T5 | **done** — `88da51c` (DeviationsButOk) |
| T7 | `T7-theorem-proof-syntax.md` | T6 | **done** — `6594d9c` (audit: Success) — parse + desugar; emission deferred |
| T8 | `T8-prop-subscription-probe.md` | user-called | **done** — 2026-10-27 (audit: DeviationsButOk) — Forall + Exists + `ConcatNil` end-to-end under 1.99.1; artifacts = T9's golden (`tmp/probe-17/`, §7f); central finding: the statement is carried by the ctor-keyed arms + teeth, not the ATB bounds |
| T9 | `T9-theorem-proof-emitters.md` | T7 + T8b | **unblocked, awaiting golden** — spec carries the §7f + trait-split rulings; golden = T8b's artifacts (`tmp/probe-17b/`) |
| T8b | `T8b-prop-sort-bound-probe.md` | T8 (done) | **pending — user-called** — the `+ InferProp` sort-bound amendment probe (the trait-split ruling 2026-10-27; supersedes `tmp/probe-17/` as T9's golden) |
| T10 | — (probe: `tmp/driver-explore/`) | — | **done** — driver-stage exploration + skeleton prototype; C1–C4 proven, re-proven on 1.99.1 (`EXPLORE.md`, `PROTO.md`, `runs/`) |
| T11 | — (migration 2026-10-26) | T10 | **done** — `241df1b` (audit: Success) — toolchain 1.99.1, `rust-toolchain.toml` pin, re-bless, driver re-verification |
| T-RP | `T-RP-jargon-purge.md` | — (housekeeping) | **done** — 2026-10-27 (audit pending) — the banned-shorthand vocabulary purge: tracked files + `tmp/probe-17/` reworded per the task's glossary; law numbers/anchors stable; probe-17 line counts + all 11 verdicts unchanged |
| Driver-A | to be spec'd | — | pending — productize the prototype (`crates/dtt-driver`, feature-gated) + ConventionMap |
| Driver-B | to be spec'd | Driver-A | pending — the diagnostics engine; `DIAGNOSTICS.md` is the acceptance spec |
| Driver-C | to be spec'd | Driver-B | pending — cargo integration; Continue-clean/Stop-failures (2026-10-27 ruling) |

Also open (see `full_project.md` Roadmap → Housekeeping): the `Lambda`-blanket bounds defect (T5),
`type_alias_bounds` on the minted alias (D3), the fixtures-in-crate migration + kernel crate
name + LICENSE (crates.io notes, 2026-10-26 chat), the ToSchema (TODO 9) task doc, nested
matches, and the v3 FINDINGS fold. LSP-like applet: **postponed by ruling (2026-10-27)**.
