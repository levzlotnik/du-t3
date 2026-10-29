# AGENTS.md

## What this repo is

A dependent-type-theory layer where **rustc itself is the kernel**: the `dtt!`
proc macro lowers surface syntax (`zstruct`, `zenum`, `decl zfn`, `zfn`,
`theorem`, `proof`) into traits/impls arranged so that rustc's trait solver
performs all type checking. No separate checker exists or will be written —
rustc error codes carry DTT meaning (E0277 = closure/cap, E0046 =
exhaustiveness, E0119 = determinism, E0271 = level mismatch, E0603 = seal).

Design canon (read before nontrivial work): `full_project.md` (the design),
`FINDINGS.md` (the experimental record), `dtt_design.md`,
`dtt_design_rework.md`, `some_thoughts.md`.

## Commands

- `cargo build` / `cargo test` at the workspace root.
- Single test: `cargo test -p dtt-macros zenum_emission_matches_probe7_list_golden`.

**Toolchain pin: rustc 1.99.1, edition 2024** — pinned by the repo-root
`rust-toolchain.toml` (`channel = "1.99.1"`), so plain `cargo`/`rustc` inside
the repo resolve to 1.99.1 with no overrides; the author's global default
stays whatever it is outside the repo. The file also lists
`components = ["rustc-dev", "rust-src"]` (deliberate choice): the driver
prototype (`tmp/driver-explore/proto/`) and the future `crates/dtt-driver`
build against `rustc_private` and need `rustc-dev` (compiler rmeta +
`librustc_driver.so`) and `rust-src` (the compiler source tree, the API
record of reference) — with them listed, `rustup` installs everything on
`cd` into the repo; the main workspace alone would not need them. The
`.stderr` blessings are 1.99.x-rendered (re-blessed 2026-10-26); a
trybuild suite was removed together with `crates/dtt-corpus`. The `tmp/probe-*/` artifacts
remain 1.91.1-validated history — never re-bless or "fix" them to match a
newer rustc.

## Critical gotcha: `tmp/` is gitignored but build-required

`tmp/` is in `.gitignore` yet `crates/dtt-macros/src/golden.rs` pulls the
golden baselines from it via `include_str!` (`tmp/probe-07/pos.rs`,
`tmp/probe-10/pos.rs`, `tmp/probe-16/pos.rs`). Consequences:

- A fresh clone **cannot run `cargo test`** (golden tests fail to compile).
- **Never delete or reorganize `tmp/probe-*/`** — it is the artifact archive
  the whole test suite is anchored to.

## Crate layout (dependency order)

- `crates/dtt` — the hand-written kernel (univ algebra, Eq, teeth). Never
  macro-emitted; stays minimal; no dependencies.
- `crates/dtt-macros` — the `dtt!` proc-macro. Pipeline: `parse/` (tokens →
  syntax) → `analyze/`+`plan/` (syntax → plan) → `emit/` (plan → tokens);
  `convention.rs` is the emitted-name ABI, `diagnostics.rs` the spanned
  errors. Uses `proc-macro2`/`quote` but **not `syn`** — the grammar is
  hand-rolled. Emitted code references `dtt::` paths but has no hard dep on
  `dtt` (it mints tokens, not values).
- `crates/dtt-driver` — the `rustc_driver` diagnostics engine (builds
  against `rustc_private`, version-locked to the pin). Architecture: `full_project.md`
  §`dtt-driver`; mode↔rustc-code tracker: `DIAGNOSTICS.md`. Prototype:
  `tmp/driver-explore/proto/` (read-only canon — productization is a future
  task; see `tasks/README.md` for current status).
- `crates/dtt-corpus` — **temporarily removed** (2026-10-28): the crate and
  its trybuild suite were deleted; it is to be re-created from validated
  material only (the plan stays in `full_project.md` §`dtt-corpus`). Until
  it returns, the use-case `dtt!` surfaces live inline in
  `dtt-macros/src/{tests,golden}.rs` and the kernel teeth in
  `dtt/src/teeth.rs`.

## Testing structure

- `dtt-macros/src/tests.rs` — unit tests over the internal pipeline; run
  under the proc-macro2 fallback tokenizer, where all spans compare equal.
- `dtt-macros/src/golden.rs` — golden **structural** tests: item-inventory
  equality (modules/traits/structs/impl heads, in nesting) against the probe
  baselines, not byte equality. Known deviations are *pinned* via masks
  (`mask_zenum_t4_additions`, `drop_impl_by_head`, verbatim token pins). When
  emission output changes deliberately, update these pins deliberately — a
  golden failure may be a mask needing a pinned addition, not a bug.
- `dtt-macros/src/lib.rs` doctests include `compile_fail` cases that pin
  diagnostics and current limitations.
- The use-case `dtt!` surfaces live inline in `tests.rs`/`golden.rs`
  (`dtt-corpus` is temporarily removed — see Crate layout). When that crate
  is re-created, its `lib.rs` `dtt!` blocks must stay in lockstep with those
  inline fixtures.

## Working protocol (tasks/)

Work proceeds as one task at a time; `tasks/T*.md` are self-contained
dispatch docs. **Current task status lives in `tasks/README.md`** (the index
with the dependency graph and the status table) — never here. Protocol from
`tasks/README.md`:

- Subagents write **only** what the task doc's "Writes" section lists.
- `tmp/` is read-only for product tasks.
- The delegating agent verifies results: re-runs build/tests, checks the
  touched-file set, spot-checks the golden comparison.

## Conventions that are easy to get wrong

- Fn-traits are spelled `LSucc`/`LMax`. Probe artifacts p01–p14 use the
  unauthorized spellings `SuccFn`/`MaxFn` — do not copy those names from old
  probes.
- Not-yet-emitted node kinds (currently `theorem`/`proof` bodies) expand to
  exactly one spanned `compile_error!` per node; an empty `dtt! {}` expands
  to nothing. Keep those properties when touching `emit/`.
- The (currently removed) `dtt-corpus` carried crate-level
  `#![allow(type_alias_bounds)]` and `#![allow(non_camel_case_types)]` on
  purpose: golden/probe spellings win over the lints — reinstate both
  allows when the crate is re-created.

## Banned vocabulary and commands

The following words (and their derivatives) are banned from usage in both the codebase and in chat:
- Honesty
- Settled

The following shell commands are banned from usage (enforced via `opencode.json` permissions):
- echo
- sed
- printf
- awk

File reading, searching, writing, and editing must use the opencode `Read`/`Grep`/`Write`/`Edit` tools only — never shell commands.
