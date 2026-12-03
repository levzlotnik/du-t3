# AGENTS.md

## What this repo is

A dependent-type-theory layer where **rustc itself is the kernel**: the
`du_t3::program!` proc-macro lowers surface syntax (`zenum`, `zstruct`,
`decl zfn`, `zfn`, `zfn as Sig`) into traits and impls arranged so that rustc's
trait solver performs all type checking, normalization, exhaustiveness,
closure/sealing, and determinism checks. No separate type checker exists or will
be written — rustc error codes carry DTT meaning (`E0046` = exhaustiveness /
missing record item, `E0277` = type mismatch / closure seal, `E0271` = arm
field bound / projection mismatch, `E0119` = determinism, `E0603` = seal
privacy, `E0275` = recursive bound overflow preemption).

Design canon (read before nontrivial work):
- `docs/kernel.md` — minimal kernel (`crates/du-t3`), uniform `{formation, intro, elim, conv}` ABI, and pure-Rust module shapes.
- `docs/zenum.md`, `docs/zstruct.md`, `docs/zfn.md` — surface syntax, emissions, and worked examples for each construct.
- `docs/userspace.md` — application patterns (typestates, trait-level environments, runtime `const`/`fn`, cross-crate `zfn as`).
- `docs/macro_edsl.md` — `crates/du-t3-macros` compiler stages and type pipeline.
- `docs/driver.md` — `crates/du-t3-driver` proactive `rustc_driver` pass (`Program<'tcx>`, Phase 2A/2B checks, `DttEmitter`, `RUSTC_WORKSPACE_WRAPPER`).
- `DESIGN.md` — concise architectural overview.
- `DIAGNOSTICS.md` — the DTT failure-mode ↔ rustc-code map backed by live
  failing fixtures.
- `ROADMAP.md` — the phased plan (Step 0 is the `du-t3` rebrand and facade).

## Design discipline: consult Lean 4 / Agda

Whenever unsure about how to implement a dependent-type-theory feature —
eliminators/recursors, Pi or Sigma types, indexed families, type classes,
implicit arguments — **consult Lean 4 and/or Agda first** and model the design
on their established semantics (for example `#check Nat.rec` for the recursor
shape, `#check List.map` / `#check Fin` for indexed families, or Lean's
`class`/`instance` and Agda's record modules for type classes). Then validate
the emitted Rust ABI in an isolated `semantics_probes/` workspace before
implementing it in `crates/`.

## Commands

- `cargo build` / `cargo test` at the workspace root (100% stable Rust).
- `RUSTC_BOOTSTRAP=1 cargo test -p du-t3-driver --features driver` to build and
  test the `rustc_private` driver (pass
  `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc` if your default
  `cc` uses a different glibc than rustup's `librustc_driver.so`).

**Toolchain pin: rustc 1.99.1, edition 2024** — pinned by the repo-root
`rust-toolchain.toml` (`channel = "1.99.1"`, `components = ["rustc-dev", "rust-src"]`).
Plain `cargo`/`rustc` inside the repo resolve to 1.99.1 with no overrides.
`rustc-dev` and `rust-src` are included for the `crates/du-t3-driver`
(`rustc_private`) crate.

## Crate layout (dependency order)

- `crates/du-t3` (lib `du_t3`) — the single user-facing facade. It holds the
  minimal hand-written kernel (`Type`, `InferType`, `TypeCheck<T>`,
  `AssertEq<Rhs>`, uniform `pub mod Unit` and `pub mod Void`
  (`Void::Absurd`), self-hosted `pub mod Dtt` (`MetaKind`, `Meta`, `IsDtt`,
  `IsDttTerm`), `pub mod prelude`, and regression teeth in `src/teeth.rs`);
  the kernel is never macro-emitted. It re-exports
  `pub use du_t3_macros::program;` and exports the `du_t3::setup!()` macro.
- `crates/du-t3-macros` (lib `du_t3_macros`) — the `program!` proc-macro behind
  `du_t3::program!`. Modular pipeline: `parse/` (tokens → `syntax/`) →
  `analyze/` + `emit/` (AST → tokens); `convention.rs` pins the ABI vocabulary,
  `diagnostics.rs` emits spanned `compile_error!`s. Uses `proc-macro2` and
  `quote` only — **never `syn`**. No hard dependency on `du-t3` (it mints
  tokens relying on `du_t3::prelude::*` in user scope; `du-t3` is only a
  dev-dependency used by its doctests).
- `crates/du-t3-corpus` (lib `du_t3_corpus`, `publish = false`) — validated
  end-to-end corpus of **passing** compilations (`src/lib.rs` split
  `du_t3::program!` blocks + cross-crate `tests/pass.rs`) and **failing**
  compilations (`tests/fail.rs` compiling every fixture in `tests/ui/*.rs`
  against the freshly built workspace crates and asserting exact rustc error
  codes and diagnostic substrings). Depends on `du-t3` alone.
- `crates/du-t3-driver` (lib `du_t3_driver`, bin `du-t3-driver`) — proactive
  `rustc_driver` compiler pass (gated behind `--features driver`, version-locked
  to 1.99.1 via `src/compat.rs`). Hooks `Callbacks::after_expansion` to collect
  `Program<'tcx>` via `Dtt::IsDtt` (the kernel crate is discovered at runtime
  by its crate name `du_t3`), enforce closed-world invariants + preempt solver
  noise before `analysis`, and wraps rustc's emitter (`DttEmitter`) for Phase 3
  userspace errors. Integrates with Cargo via `RUSTC_WORKSPACE_WRAPPER` and
  injects `--cfg du_t3_driver`.

## Scratch probes (`semantics_probes/`)

- `semantics_probes/` is gitignored and holds isolated multi-crate design
  probes validated with the `.opencode/agents/semantics_probe.md` subagent.
- Keep experimental ABI explorations in `semantics_probes/` before porting
  validated changes into `crates/`.

## Testing structure

- `crates/du-t3`: compile-time assertions and unit tests in `src/teeth.rs`, plus
  facade doctests exercising `du_t3::setup!()` and `du_t3::program!`.
- `crates/du-t3-macros`: thin `lib.rs` doctests (empty invocation, smoke test,
  and parse `compile_fail` cases) — no internal unit/golden test modules.
- `crates/du-t3-corpus`: full end-to-end passing suite (`tests/pass.rs`) and
  21-fixture failing suite (`tests/fail.rs` + `tests/ui/*.rs`).
- `crates/du-t3-driver`: E2E suite (`tests/driver.rs`, `--features driver`)
  driving the binary directly and through the `RUSTC_WORKSPACE_WRAPPER`
  protocol.

## Conventions that are easy to get wrong

- **The AsTrait supertrait axiom**: `{Domain}::AsTrait<...>` ALWAYS carries
  `TypeCheck<{Domain}::AsType<...>>` as a supertrait. Never write, emit, or
  document `AsTrait` without it.
- **Docstrings only**: comments in Rust files must be docstrings (`///`, `//!`)
  only — no plain `//` or `/* */` comments anywhere in the codebase.
- **No `syn`**: `crates/du-t3-macros` uses a hand-rolled parser over
  `proc-macro2` + `quote` only.
- **Single entry point**: users depend on `du-t3` only, open files with
  `du_t3::setup!();`, and write `du_t3::program! { ... }`. `setup!` expands to
  `use ::du_t3::prelude::*;` and deliberately never binds the name `du_t3`
  (which already resolves through the extern prelude), so it never conflicts
  with an explicit `use du_t3;` and is safe to repeat.
- **Self-contained lint allowances**: `program!` stamps
  `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` onto every
  emitted module (`emit::module_allow`), so `program!` blocks compile
  warning-free with **no crate-level `#![allow(...)]`**. Never reintroduce one
  in `crates/du-t3-corpus` or in documentation examples.
- **Empty `program! {}`** expands to nothing; malformed syntax expands to a
  spanned `compile_error!`.
- **`Dtt` is the kernel meta-domain name**: `du_t3::Dtt` (`MetaKind`, `Meta`,
  `IsDtt`, `IsDttTerm`), the `__DTT_META` ABI constant, the `[dtt]` diagnostic
  prefix, and `DttEmitter` / `DttCallbacks` keep their names — only crate,
  package, and macro names carry the `du-t3` / `du_t3` brand.
- **Match scrutinees are expressions**, not restricted to bare identifiers:
  top-level parameter matches dispatch directly on `Eval<...> for Body`, while
  expression scrutinees and nested matches (in both `zfn` and `zfn as Sig`)
  lower through `_match_k` child modules.

## Banned vocabulary and commands

The following words (and their derivatives) are banned from usage in both the codebase and in chat:
- Honesty
- Settled

The following shell commands are banned from usage (enforced via `opencode.json` permissions):
- echo
- sed
- printf
- awk

`git add -A` is banned: `git add` takes explicit paths only.

File reading, searching, writing, and editing must use the opencode `Read`/`Grep`/`Write`/`Edit` tools only — never shell commands.
