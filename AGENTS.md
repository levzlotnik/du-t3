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
- `docs/kernel.md` — minimal kernel (`crates/du-t3-core`, re-exported by `crates/du-t3`), uniform `{formation, intro, elim, conv}` ABI, and pure-Rust module shapes.
- `docs/zenum.md`, `docs/zstruct.md`, `docs/zfn.md` — surface syntax, emissions, and worked examples for each construct.
- `docs/userspace.md` — application patterns (typestates, trait-level environments, runtime `const`/`fn`, `AsDynTrait`, cross-crate `zfn as`).
- `docs/macro_edsl.md` — `crates/du-t3-macros` 61-module compiler stages (`parse/` → `analyze/` → `ir/` + `lower/` → `emit/`) and type pipeline.
- `docs/driver.md` — `crates/du-t3-driver` proactive `rustc_driver` pass (`Program<'tcx>`, Phase 2A/2B checks, `pretty.rs`, `diag.rs`, `DttEmitter`, `du-t3-driver` shim, `cargo-du-t3`, in-process `service/`, `rmcp` MCP, `lsp-server` LSP).
- `DESIGN.md` — concise architectural overview.
- `DIAGNOSTICS.md` — the DTT failure-mode ↔ rustc-code map backed by live
  failing fixtures.
- `ROADMAP.md` — the phased plan (Steps 0–4 done; §2.2 parked; Phases 5–6 ahead).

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

- `crates/du-t3-core` (lib `du_t3_core`) — the minimal hand-written kernel
  (`Type`, `InferType`, `TypeCheck<T>`, `AssertEq<Rhs>`, uniform `pub mod Unit`
  and `pub mod Void` (`Void::Absurd`), self-hosted `pub mod Dtt` (`MetaKind`,
  `Meta`, `IsDtt`, `IsDttTerm`), `pub mod prelude`, and regression teeth in
  `src/teeth.rs`); zero dependencies, never macro-emitted.
- `crates/du-t3-macros` (lib `du_t3_macros`) — the `program!` proc-macro behind
  `du_t3::program!`. 61 focused modules across `tokens.rs`, `syntax/`, `parse/`,
  `analyze/`, `ir/`, `lower/`, `emit/{domain,cascade}/`; `convention.rs` pins
  the ABI vocabulary, `diagnostics.rs` emits spanned `compile_error!`s. Uses
  `proc-macro2` and `quote` only — **never `syn`**. No hard dependency on `du-t3`
  (it mints tokens relying on `du_t3::prelude::*` in user scope; `du-t3` is only
  a dev-dependency used by its doctests).
- `crates/du-t3-builtins` (lib `du_t3_builtins`) — proc-macro builtins
  (`builtin_nat_lit!`, `builtin_fin_lit!`; `proc-macro2` + `quote` only, no
  `syn`).
- `crates/du-t3-std` (lib `du_t3_std`) — practical, computation-focused
  standard library written in `du_t3::program!` (`TBool`, `TNat`, `TOrdering`,
  `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`, `$crate`-relative
  `lit!` macros, const `Reify` helpers). Uniform `T*` prefix guarantees
  `use du_t3::std::*;` never shadows Rust's prelude `Vec`/`Option`/`Result`.
- `crates/du-t3` (lib `du_t3`) — the single user-facing facade. Re-exports
  `du_t3_core::*`, `du_t3_macros::program`, `du_t3_builtins::*`, and
  `du_t3_std` as `du_t3::std` (behind default `std` feature); defines
  `du_t3::setup!()` and opt-in `require-driver` feature.
- `crates/du-t3-corpus` (lib `du_t3_corpus`, `publish = false`) — validated
  end-to-end corpus of **passing** compilations (`src/lib.rs` split
  `du_t3::program!` blocks + cross-crate `tests/pass.rs`) and **failing**
  compilations (`tests/fail.rs` compiling every fixture in `tests/ui/*.rs`
  against freshly built workspace crates and asserting exact rustc error codes
  and diagnostic substrings). Depends on `du-t3` alone.
- `crates/du-t3-driver` (lib `du_t3_driver`, bins `du-t3-driver`,
  `du-t3-driver-impl`, `cargo-du-t3`; Linux/macOS Unix target) — proactive
  `rustc_driver` verification pass and interactive DX stack (`--features driver`
  for `rustc_private` + `rmcp` + `lsp-server`, version-locked to 1.99.1 via
  `src/compat.rs`).
  - `du-t3-driver`: thin, zero-`rustc_private` `RUSTC_WORKSPACE_WRAPPER` shim
    (`exec`s real `rustc` on probes / proc-macros / non-`du-t3` crates; `exec`s
    `du-t3-driver-impl` with `--cfg du_t3_driver` on `du-t3` crates).
  - `du-t3-driver-impl`: runs `Program<'tcx>` (`program/{mod,types,collect}.rs`),
    Phase 2A/2B checks, `pretty.rs`, in-memory `diag.rs`, and `DttEmitter`.
  - `cargo-du-t3`: CLI (`check`, `test`, `build`, `clippy`, `doc`, `run`,
    `mcp --project-dir <dir>`, `lsp [--project-dir <dir>]`). `mcp` (`rmcp` v3)
    and `lsp` (`lsp-server` + `lsp-types`) call `du_t3_driver::service::WorkspaceService`
    directly in-process on 16 MB worker threads under `COMPILER_LOCK` (zero
    subprocess JSON IPC, zero temp files).
- `examples/{tensor,protocol,bytecode,registry}` (`publish = false`) — four
  end-to-end flagship showcase crates depending solely on `du-t3`, verified
  under both plain stable `cargo test` and `du-t3-driver`.

## Scratch probes (`semantics_probes/`)

- `semantics_probes/` is gitignored and holds isolated multi-crate design
  probes validated with the `.opencode/agents/semantics_probe.md` subagent.
- Keep experimental ABI explorations in `semantics_probes/` before porting
  validated changes into `crates/`.

## Testing structure

Run the four verification checks in this order (so `du-t3-driver`'s artifact
lookup sees the default-features `libdu_t3.rlib`):
1. `cargo test -p du-t3 --no-default-features`
2. `cargo test --workspace`
3. `cargo doc --no-deps --workspace`
4. `RUSTC_BOOTSTRAP=1 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc cargo test -p du-t3-driver --features driver`

- **Layer 1 (`crates/du-t3-core`, `crates/du-t3-macros`, `crates/du-t3`)**:
  compile-time assertions and negative teeth in `crates/du-t3-core/src/teeth.rs`,
  `du-t3-macros` doctests, and `du-t3` facade doctests (with and without `std`).
- **Layer 2 (`crates/du-t3-corpus`, `crates/du-t3-std`, `examples/*`)**:
  passing corpus (`tests/pass.rs`), 46-fixture failing UI suite (`tests/fail.rs`
  + `tests/ui/*.rs`), stdlib integration tests (`std_{pass,collections_pass,interop_pass,reify_pass}.rs`),
  and the 4 flagship showcase crates (runtime tests + `compile_fail` doctests).
- **Layer 3 (`crates/du-t3-driver/tests/driver.rs`, `tests/snapshots/*.stderr`)**:
  driver E2E tests, shim passthrough & `cargo-du-t3` CLI checks, in-process
  `run_collecting` tests, showcase driver checks, and 5 blessed `.stderr` snapshots.
- **Layer 4 (`crates/du-t3-driver/tests/{mcp,lsp}.rs`, `--features driver`)**:
  in-process (`tokio::io::duplex`, `lsp_server::Connection::memory()`) and
  black-box stdio child-process (`TokioChildProcess`, `Content-Length:`) tests
  against `cargo-du-t3 mcp` and `cargo-du-t3 lsp`.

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
  every `match` (top-level parameter matches, expression scrutinees, and nested
  matches, in both `zfn` and `zfn as Sig`) lowers uniformly through `_match_k`
  child modules using `HasElim::Elim<_match_k::Matcher<...>>` and `Arm*`
  carriers (`Ctor<...> => !` omits `ImplCompute`/`Domain`).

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
