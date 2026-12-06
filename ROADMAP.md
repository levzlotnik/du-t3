# `du-t3` Roadmap

`du-t3` is a dependent-type-theory layer embedded in Rust where **`rustc` itself is the kernel**: `du_t3::program!` lowers surface syntax (`zenum`, `zstruct`, `decl zfn`, `zfn`, `zfn as Sig`) into a uniform `{formation, intro, elim, conv}` trait ABI checked directly by `rustc`'s trait solver.

**Scope focus**: Deeply correct, ergonomic **type-level computation** and **runtime Rust interop** (indexed data structures, stateful records, dyn-compatible dispatch, lifetimes, Lean-4-faithful Pi/Sigma, and first-class compiler/IDE/agent tooling). Formal theorem proving (`Eq` proof combinators, `Not`, `Decidable`, etc.) is intentionally postponed indefinitely until the rest of the language and tooling mature.

**Design discipline**: Whenever designing a dependent-type-theory construct (Pi, Sigma, indexed families, eliminators), consult **Lean 4** and/or **Agda** (e.g., `#check {Domain}.rec`) and validate the emitted Rust ABI in an isolated `semantics_probes/` workspace before implementing in `crates/`.

---

## Step 0 — Rebrand & Single-Entrypoint Facade (`du-t3`) — Done

Make `du-t3` a single, idiomatic Cargo dependency (`du-t3 = "0.1"`) with minimal per-file boilerplate.

- [x] **Idiomatic crate layout** (matching `serde` + `serde_derive` / `tokio` + `tokio-macros`):
  - `crates/du-t3` (lib `du_t3`): single user-facing facade re-exporting `du_t3_core::*`, `du_t3_macros::program`, builtins, `du_t3::setup!()`, and `du_t3::std`.
  - `crates/du-t3-macros`: proc-macro crate exporting `#[proc_macro] pub fn program(...)`. No dependency on `du-t3`.
  - `crates/du-t3-driver`: `rustc_driver` pass updated to discover `du_t3_core::Dtt::IsDtt`.
  - `crates/du-t3-corpus`: workspace passing + UI-failing test suite (`publish = false`).
- [x] **Ergonomic boilerplate**:
  - `du_t3::setup!();` at the top of a file expands to `use ::du_t3::prelude::*;`. `du_t3::...` paths already resolve through the extern prelude, so `setup!` deliberately does not bind the name `du_t3` — emitting `use ::du_t3;` would collide with an explicit `use du_t3;` (or a repeated `setup!`) with `E0252`.
  - `du_t3::program!` stamps `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` onto every emitted top-level module so users never need crate-wide `#![allow(...)]` for `du_t3::program!` definitions.
- [x] **Docs & agent guidelines**:
  - Updated `AGENTS.md` (with Lean 4 / Agda consultation guideline), `DESIGN.md`, `DIAGNOSTICS.md`, and `docs/`.

---

## Phase 1 — Surface Ergonomics, Practical Standard Library & Macro Modularization — Done

Remove day-to-day friction in `du_t3::program!` and ship batteries-included computational building blocks.

### 1.1 Surface Language Improvements (`du-t3-macros`)
- [x] **Inferred `match` types (`TODOs.md`)**: Make `as Dom::AsTrait<...>` optional when matching an in-scope variable whose type is already in `ambient` (including inferring ATB index bindings `Idx = Scrut::Idx`). Keep explicit `as ...` for compound expression scrutinees or overrides.
  *(Done except index inference for an indexed variable with no index binding in scope, which stays with `du-t3-driver` Phase 2A — see `TODOs.md`.)*
- [x] **Full body composition**:
  - Lift the `parse_braced_body` tail restriction (`Body::Lets(Vec<Let>, Box<Body>)`) so `{ let ...; match ... }` and `{ let ...; Dom::AsTrait { ... } }` compose cleanly.
  - Support inline `StructLit` in expression positions (constructor args, call args, `let` RHSs).
- [x] **Ordinary Rust types & traits in parameter lists**:
  - Make `: Bound` optional in `parse_params` (`<T>` unbounded or `<T: MyRustTrait>`), generalizing `ToSchema`-style Rust trait interop to `zenum`, `zstruct`, `decl zfn`, and `zfn` parameters without any artificial `Type` wrapper.
- [x] **Explicit `where` clauses**:
  - Support trailing `where ...` bounds on `zfn`, `decl zfn`, and `zstruct` (for `AssertEq<...>`, Rust trait bounds, and complex preconditions).
- [x] **Module-attached `impl Dom { ... }` blocks & custom macros**:
  - `impl Dom { ... }` / `impl<Params...> Dom<Params...> { ... }` inside the same `du_t3::program!` block as `zenum Dom` / `zstruct Dom` (rejecting any target not declared in that block).
  - Supports `[pub] macro_rules! name { ... }` (cross-crate `pub` via hidden disambiguated `#[macro_export]` + `pub use`), associated `zfn` / `zfn as Sig` with `Self` receiver sugar (`Self` → `__Self: Dom::AsTrait<...>`), and pass-through Rust items (`pub fn`, `pub const`, `pub type`, trait `impl`s; `const` / `static` / `type` items end at their `;`, so shift operators and brace initializers pass through intact).
- [x] **Builtins & literal macros (`du-t3-builtins`)**:
  - Dedicated proc-macro crate `crates/du-t3-builtins` (`builtin_nat_lit!`, `builtin_fin_lit!`; no `syn`).
  - Ergonomic stdlib literal macros built via `impl Dom { pub macro_rules! lit ... }`: `Nat::lit!(4)`, `Fin::lit!(2 below 5)`, `List::lit![T; A, B, C]`, `Vec::lit![T; A, B, C]`, all `$crate`-relative so they expand from any crate without imports.

### 1.2 Practical Standard Library (`du-t3-core` + `du-t3-std`, re-exported as `du_t3::std`) — Done
Clean crate graph keeping `du-t3` as the single user dependency:
- [x] `crates/du-t3-core`: minimal kernel (`Type`, `InferType`, `TypeCheck`, `AssertEq`, `Unit`, `Void`, `Dtt`, `prelude`), re-exported wholesale by the facade.
- [x] `crates/du-t3-builtins`: builtin proc-macros (`builtin_nat_lit!`, `builtin_fin_lit!`).
- [x] `crates/du-t3-std`: standard library written entirely in `du_t3::program!` using `impl Dom` associated operations (re-exported by `du-t3` as `du_t3::std` behind the default `std` feature; `du-t3` builds without it via `--no-default-features`). It is computation-focused only — no `Eq`, `Not`-as-logic, or `Decidable`.
- [x] **Core primitives**: `Bool` (`And`, `Or`, `Not`, `If`, `IfType`), `Nat` (`Add`, `Mul`, `Sub`, `Pred`, `EqNat`, `Lt`, `Le`, `Min`, `Max`, `Cmp`, `lit!(n)`), `Ordering` (`IsLess`, `IsEqual`, `IsGreater`, `Reverse`), `Option` (`IsSome`, `Map`, `UnwrapOr`), `Result` (`IsOk`, `Map`, `MapErr`), `Pair` (`Swap`).
- [x] **Indexed collections**: `List<T>` (`Append`, `Length`, `Map`, `Snoc`, `Reverse`, `lit![T; ...]`), `Vec<T>: <N: Nat::AsTrait> -> Type` (`Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`, `Index`, `lit![T; ...]`), `Fin: <N: Nat::AsTrait> -> Type` (`lit!(idx below bound)`). `Vec::Index` matches on its `Fin` index, so it is structurally terminating with no equality reasoning; `Vec::Reverse` is defined through `Snoc` and preserves the length definitionally.
- [x] **`Fn1`**: the one `decl zfn` signature (`Fn1<A, B, X: TypeCheck<A>>: TypeCheck<B>`) shared by every `Map` operation, so the functions are first-class, interchangeable terms.
- Verification: `du-t3-std` compiles cleanly under `du-t3-driver` (exhaustiveness, strict arm bounds, explicit ATB bindings, closed world, Size-Change Termination, and the Phase 2B solver checks), covered by `crates/du-t3-driver/tests/driver.rs`.
- [x] **Macro crate modularization**: decomposed `crates/du-t3-macros/src/` into 51 focused modules (`tokens.rs`, `syntax/`, `parse/`, `analyze/`, `emit/{domain,zfn}/`) with strict layer boundaries and zero `analyze → parse/emit` leaks.

---

## Phase 2 — Runtime Rust Interop, Lifetimes & Lean-4-Faithful Pi / Sigma

Bridge compile-time type-level computation seamlessly to stateful runtime Rust, keeping the core language strictly minimal (4 constructs: `zenum`, `zstruct`, `decl zfn`, `zfn` + `impl Dom`).

### 2.1 `zstruct` 2.0 & Runtime Interop — Done
- [x] **Stateful `Data<..., I>(pub I)` newtype**:
  - [x] Wrap a real owned value `I` (still zero-sized when `I` is a ZST, so zero overhead for pure type-level records).
  - [x] Emit `Data::new(inner: I) -> Self`, `Data::into_inner(self) -> I`, `as_inner` / `as_inner_mut`, and `Deref` / `DerefMut`.
- [x] **Instance methods & auto-emitted `AsDynTrait`**:
  - [x] Support `&self`, `&mut self`, `self`, `mut self`, `&'a self`, and `&'a mut self` methods inside `zstruct`, alongside receiverless associated `fn`s.
  - [x] Automatically emit `{Dom}::AsDynTrait<...>` collecting all dyn-compatible methods + blanket `impl<..., T: AsTrait<...>> AsDynTrait<...> for T` for heterogeneous runtime storage (`Vec<Box<dyn Handler::AsDynTrait>>`, `&'static dyn Schema::AsDynTrait`).
- [x] **Module-attached items & runtime reification**:
  - [x] Default method bodies in `zstruct` (inherited or overridden by an `Interface` impl) and user `impl` blocks attached to generated modules.
  - [x] Runtime reification helpers lifting compile-time terms into runtime values/consts (`Nat::to_usize`, `Bool::to_bool`, `Ordering::to_ordering`, `Fin::to_usize` / `Fin::bound`, and `Vec` length reification). *(Generated runtime `enum`s for finite `zenum`s remain a future extension.)*
- [x] **Lifetimes (`'a`) as first-class parameters**:
  - [x] Permit lifetime parameters (`'a`, `'a: 'b`) on `zenum`, `zstruct`, `decl zfn`, `zfn`, and `impl<'a, ...> Dom<'a, ...>`, ordered before type parameters everywhere (`AsType<'a, ...>`, `AsTrait<'a, ...>`, `AsDynTrait<'a, ...>`, `Interface`, `Data`, `Eval`, `Call`, `Apply`, `Lambda`, `Motive`, `Matcher`, `HasElim`, and captures).
  - [x] PhantomData spells a lifetime as `&'a ()`; captures thread ambient lifetimes through `_match_k` / `_block_k` / `_struct_k`, and `du-t3-driver` skips lifetime generic arguments without panicking.
  - [x] Enables zero-copy borrowed records (`Borrowed<'a>` returning `&'a str`) and lifetime-scoped typestate handles.

### 2.2 Pi & Sigma Verification (Lean 4 Aligned)
Following Lean 4's kernel discipline:
- **No `zclass` / `zimpl` domain kind**: type classes are ordinary `zstruct` dictionaries passed explicitly as arguments (optionally paired with a plain Rust trait impl on `T` for Rust-coherent canonical lookup).
- **No ATB-indexed `zstruct` syntax**: `zstruct` (= Lean `structure`) takes uniform `<Params...>` and dependent fields only; only `zenum` (= Lean `inductive`) takes varying `: <Indices...> -> Type`.
- [ ] **Pi & Sigma completeness tests & polish**:
  - Corpus + driver tests for dependent `decl zfn` (return bounds referencing term params, index projections, and `Call<...>`) and dependent-field Sigma `zstruct`s (`type Len: Nat::AsTrait; type Items: Vec::AsTrait<T, N = Self::Len>;`), plus `collect_calls` on `zstruct` field bounds when a field bound invokes a `zfn`.

---

## Phase 3 — Driver Distribution, Pretty Diagnostics, MCP & LSP

Turn `du-t3-driver`'s `Program<'tcx>` + `InfCx` machinery into a first-class interactive developer experience for both humans and AI agents.

### 3.1 Seamless Build Integration (`du-t3-driver` + `cargo-du-t3`) — Done
- [x] **Thin passthrough shim (`du-t3-driver`)**:
  - Zero-`rustc_private` front binary that inspects `argv`; if `--extern du_t3=` / `du_t3_core=` is absent (or it's a Cargo probe / build script / proc-macro), immediately `exec`s `argv[1]` (real `rustc`) with zero overhead and zero toolchain coupling.
  - When `--extern du_t3=` / `du_t3_core=` is present (or `DU_T3_DRIVER_FORCE=1`), dispatches to `du-t3-driver-impl` for the full Phase 1/2A/2B/3 pass.
- [x] **Two idiomatic integration modes**:
  - **Automatic `cargo build` / `rust-analyzer`** via per-repo `.cargo/config.toml` (`[build] rustc-workspace-wrapper = "du-t3-driver"`).
  - **Zero-config CLI** via `cargo-du-t3` (`cargo du-t3 check`, `cargo du-t3 test`, `cargo du-t3 build`, plus `mcp` / `lsp` in 3.3–3.4).
- [x] **Opt-in `require-driver` feature** on `du-t3` (enforced via `du_t3::setup!()` so it works cleanly across external path/registry deps under `RUSTC_WORKSPACE_WRAPPER`), while keeping plain stable `cargo build` 100% functional by default.

### 3.2 Pretty DTT Term Printer & In-Memory `DttDiagnostic`
- Shared renderer translating lowered `rustc` types back into clean surface syntax (`Nat::lit!(n)`, `Fin::lit!(i below n)`, `List::lit![...]`, `Vec::lit![...]`, `Callee::Call<...>`, `Sig::Apply<'a..., targs..., F, others...>`, `V::Idx`) across Phase 2A/2B/3 diagnostics, MCP, and LSP.
- Library-first in-memory `DttDiagnostic` + `DiagSink` and `run_collecting` worker-thread execution (zero subprocess JSON files).

### 3.3 In-Process Analysis Service & MCP Server (`cargo du-t3 mcp --project-dir .`)
- Shared `du_t3_driver::service` library calling `rustc_driver` directly in-process on fresh worker threads (cached dependency context + per-edit crate recompilation + in-memory `FileLoader` probes — zero subprocess JSON IPC).
- `list_program`: return all `zenum`s, `zstruct`s, `decl zfn`s, and `zfn`s in surface syntax.
- `check_crate`: structured diagnostics from Phase 2A/2B/3 (`kind`, surface span, expected vs. found DTT terms, paste-ready missing arm skeletons, SCT cycle path).
- `normalize(expr)` & `check_eq(lhs, rhs)`: evaluate type-level expressions through `rustc`'s `InfCx` and return reduced surface terms.
- `suggest_arms(dom)` & `inspect_goal(file, line, col)`: ambient bindings, expected return bound, and complete arm skeletons.

### 3.4 LSP Server (`cargo du-t3 lsp`)
- Reuses `du_t3_driver::service` directly in-process over `Content-Length:` stdio JSON-RPC (with in-memory `FileLoader` support for unsaved editor buffers):
- Live Phase 2A/2B/3 squiggles on surface `du_t3::program!` spans.
- Hover on `Callee::Call<...>` / `V::N` displaying inferred DTT type and normalized term.
- Inlay hints for inferred match types, ATB index bindings, and reduced `let` bindings.
- Code actions: fill missing match arms, insert explicit ATB index bindings, scaffold missing `zstruct` items.

---

## Phase 4 — Flagship Showcases

End-to-end example crates validating the full stack:
1. **Shape-checked Tensor / Matrix operations** (`Tensor<DType>: <Shape: List<Nat>> -> Type` wrapping runtime buffers via stateful `zstruct`).
2. **Credit-/phase-indexed Protocol Handle** (ATB-indexed state machine + stateful `zstruct` holding a live connection + `&mut self` transitions).
3. **Stack-depth-verified Bytecode Compiler** (`Instr: <In: Nat, Out: Nat> -> Type`).
4. **Schema-driven Storage Registry** (`Vec<ColSpec, N>` + `AsDynTrait` heterogeneous runtime dispatch).

*(Note: Phase 2.2 Pi & Sigma polish is parked until after Phase 4.)*

---

## Phase 5 — Productization, Multi-Version `compat/` Matrix & Distribution

Make `du-t3` turnkey for both Nix and non-Nix Rust developers and effortless to wire into Claude Code, OpenCode, and editors.

### 5.1 Crates.io Publication (100% Stable Library DAG)
- Add dual `MIT OR Apache-2.0` license files, `[workspace.package]` publishing metadata (`license`, `repository`, `keywords`, `categories`), crate-level `description` / `README.md`, and dual `version` + `path` internal deps.
- Verify with `cargo package --list` and `cargo publish --dry-run` (keeping `du-t3-corpus` as `publish = false`).
- Publish bottom-up: `du-t3-core` → `du-t3-macros` & `du-t3-builtins` → `du-t3-std` → `du-t3` (single user dependency) → `du-t3-driver`.

### 5.2 Multi-Version `rustc_private` Compatibility Matrix (`compat/`)
- Refactor `crates/du-t3-driver/src/compat.rs` into range-based version backends (`compat/mod.rs` + `compat/rustc_<start>_<end>.rs`) selected by `build.rs` via `rustc -vV` `(major, minor)` cfgs.
- Keep 100% of `rustc_private` version churn quarantined behind the fixed `compat` facade so adding support for a new 6-week Rust release is a deterministic, agent-automatable PR validated against the Layer 3 & Layer 4 suites.
- Teach the `du-t3-driver` shim to inspect active `rustc -vV` against `BUILT_RUSTC_VERSION` and dispatch to a matching versioned `du-t3-driver-impl` (or print an actionable one-line install hint).

### 5.3 Binary Distribution, Nix Flake & Agent Setup UX
- **Non-Nix Rust users**: GitHub Actions release matrix building precompiled tarballs across target triples and recent stable `rustc` versions, wired to `[package.metadata.binstall]` so `cargo binstall du-t3-driver` installs `cargo-du-t3`, `du-t3-driver`, and `du-t3-driver-impl` in one command.
- **Nix users**: Repo-root `flake.nix` pinning exact `rustc` + `rustc-dev` + `rust-src` + glibc rpath (`packages.default` + `devShells.default`) for zero-friction hermetic builds and downstream flake consumption.
- **Turnkey MCP / LSP docs**: Copy-paste Claude Code, OpenCode, VS Code, and Neovim configs (`cargo du-t3 mcp --project-dir .` and `cargo du-t3 lsp`).

---

## Phase 6 — `const` Generics, `TStr` & `_T` Literal Suffix Sugar

Make compile-time strings, chars, and numeric literals feel completely native inside `du_t3::program!`.

- **First-class `const` generic parameters** (`const C: char`, `const N: usize`, etc.) across `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl`, and `du-t3-driver` (validated in `semantics_probes/` first).
- **`du_t3::std::TStr`** (`Nil`, `Cons<const CHAR: char, Tail: TStr::AsTrait>`): compile-time strings with `TStr::lit!("abc")`, `Eq`, `Concat`, `Length`, and `Reify` to runtime `&'static str` / `&'static [char]`.
- **`_T` literal suffix rewriting inside `du_t3::program!`**:
  - `2_T` → `::du_t3::std::TNat::lit!(2)` (integer literals)
  - `"abc"_T` → `::du_t3::std::TStr::lit!("abc")` (string literals)
  - `'a'_T`, `true_T`, `false_T` (char / bool literals)
  - Plus `pretty.rs` folding `TNat` / `TStr` back into `2_T` / `"abc"_T` (or `lit!`) in diagnostics, MCP, and LSP.

---

## Testing Strategy

A layered test architecture where each layer can be run and debugged independently:

1. **Layer 1 — Kernel & Proc-Macro Tests (`crates/du-t3-core`, `crates/du-t3-macros`)** — *100% stable Rust, runs in `cargo test`*:
   - Compile-time kernel invariants and negative teeth in `crates/du-t3-core/src/teeth.rs`.
   - Thin `du-t3-macros` doctests covering empty invocations, smoke expansion, and parser `compile_fail` diagnostics.
2. **Layer 2 — Type-Level Pass/Fail Corpus (`crates/du-t3-corpus`) and Standard Library Suite (`crates/du-t3-std`)** — *100% stable Rust, runs in `cargo test`*:
   - **Passing corpus** (`src/lib.rs` + `tests/pass.rs`): end-to-end `du_t3::program!` domains, functions, indexed GADTs, `zstruct` runtime methods / `AsDynTrait`, and cross-crate `zfn as Sig` tests.
   - **UI failure suite** (`tests/fail.rs` + `tests/ui/*.rs`): compiles every negative fixture against freshly built workspace crates and asserts exact `rustc` error codes and diagnostic substrings.
   - **Standard library suite** (`crates/du-t3-std/tests/std_pass.rs`, `std_collections_pass.rs`, `std_interop_pass.rs`): every domain, operation, and literal macro of `du_t3::std` checked with `AssertEq` from a downstream crate, including downstream `du_t3::program!` code that matches on and calls the upstream library domains.
3. **Layer 3 — Driver E2E & Diagnostic Snapshots (`crates/du-t3-driver/tests/`)** — *runs under `--features driver`*:
   - Invokes `du-t3-driver` directly and via `RUSTC_WORKSPACE_WRAPPER` on fixture crates (Phase 2A/2B/3 diagnostics, SCT termination, ATB enforcement, and passthrough on non-`du-t3` crates).
   - Blessed `.stderr` / snapshot comparisons for pretty DTT diagnostic rendering so span or wording regressions show up as readable diffs.
4. **Layer 4 — MCP & LSP Integration Tests (`crates/du-t3-driver/tests/{mcp,lsp}.rs`)** — *runs under `--features driver`*:
   - **In-process handler tests**: call the underlying analysis service directly against fixture crates to test `list_program`, `normalize`, `check_eq`, hover, inlay hints, and code actions with fast feedback.
   - **Black-box stdio protocol tests**: spawn `cargo du-t3 mcp` (newline-delimited JSON-RPC) and `cargo du-t3 lsp` (`Content-Length:` framed JSON-RPC: `initialize` → `didOpen` → `hover` / `codeAction` / `publishDiagnostics` → `shutdown`) over piped `stdin`/`stdout` and verify exact wire responses.
