# System Architecture & Testing

This chapter documents the workspace crate dependency graph, traces one user source file from `du_t3::program!` expansion through `rustc` and `cargo-du-t3`, details the `rustc_private` version-pinning boundary (`compat.rs`), and lays out the four-layer testing pyramid.

---

## 1. Guiding Architectural Principles

1. **One kernel, zero parallel type checker**: `rustc`'s trait solver verifies every DTT term. `du-t3-core` stays minimal and zero-dependency (7 judgement traits, sealed `Dtt::Evaluator`, 27 `Dtt::*` markers, 30 `Dtt::ExprKind`s); `du-t3-macros` stays untrusted; `du-t3-driver` adds proactive checks, totality (recursor-first + SCT), typed holes, and DX without ever bypassing `rustc`.
2. **One user dependency (`du-t3`)**: Downstream crates depend solely on `du-t3` and open files with `du_t3::setup!();`.
3. **One companion binary (`cargo-du-t3`)**: A single self-dispatching executable serves as `RUSTC_WORKSPACE_WRAPPER`, Cargo subcommand wrapper, `--json` query engine, LSP server, and 13-tool MCP server — all in-process over `WorkspaceService`.
4. **Strict code hygiene**: Zero `syn` in proc-macros, docstrings (`///`, `//!`) only across all `.rs` files, every `.rs` file (`src/` and `tests/`) under 1000 LoC, and zero crate-level `#![allow(...)]` required in user code.

---

## 2. Workspace Crate Dependency Graph

The workspace (`resolver = "3"`, `edition = "2024"`, `MIT OR Apache-2.0`) keeps all library crates 100% stable pure Rust while isolating `rustc_private` strictly behind `--features driver` across a clean 4-crate driver DAG (`du-t3-driver` → `du-t3-lsp` / `du-t3-mcp` → `cargo-du-t3`):

```mermaid
flowchart TD
    core["<code>du-t3-core</code><br/>(zero deps, hand-written kernel)"]
    macros["<code>du-t3-macros</code><br/>(<code>proc-macro2</code> + <code>quote</code>, no <code>syn</code>)"]
    builtins["<code>du-t3-builtins</code><br/>(<code>proc-macro2</code> + <code>quote</code>, no <code>syn</code>)"]
    facade["<code>du-t3</code><br/>(single user-facing facade + <code>pub mod std</code>)"]
    corpus["<code>du-t3-corpus</code><br/>(pass + 76 UI fail fixtures, <code>publish=false</code>)"]
    examples["<code>examples/*</code><br/>(<code>tensor</code>, <code>registry</code>, <code>protocol</code>, <code>bytecode</code>)"]
    driver["<code>du-t3-driver</code><br/>(pure lib: verifier, holes, <code>WorkspaceService</code>)"]
    lsp["<code>du-t3-lsp</code><br/>(lib: LSP server over <code>WorkspaceService</code>)"]
    mcp["<code>du-t3-mcp</code><br/>(lib: 13-tool MCP server over <code>WorkspaceService</code>)"]
    cli["<code>cargo-du-t3</code><br/>(bin: <code>cargo-du-t3</code>, <code>--features driver</code>)"]

    core --> facade
    macros --> facade
    builtins --> facade

    facade --> corpus
    facade --> examples
    driver --> lsp
    driver --> mcp
    driver --> cli
    lsp --> cli
    mcp --> cli
```

| Crate | Path | Published? | Stability | Role |
|---|---|---|---|---|
| `du-t3-core` | `crates/du-t3-core` | Yes | 100% stable (`no_std`-compatible) | 7 judgement traits (`Expr`, `HasEval`/`Eval`, `IsDefEq`, `Type`, `InferType`, `Normalizes`, `OfType`), sealed `Dtt::Evaluator`/`CanCompute`/`ComputeBlockLayer`/`PiApplyWhere`, 26 global `Dtt::*` markers, 30-ctor `Dtt::ExprKind` + 4 sealed predicates, `Below*` primitives, `Unit`, `Void`, `prelude`, `#[cfg(test)]` `teeth.rs` |
| `du-t3-macros` | `crates/du-t3-macros` | Yes | 100% stable (zero `syn`) | Modular `program!` compiler: `tokens` → `parse` (10) → `syntax` (7, kind-tagged `use`) → `analyze` (11, incl. `recursion` + `bounds`) → `lower` (9, incl. `holes`, `pi_motive`, `carrier`) → `ir` (6) → `emit` (domain + cascade) |
| `du-t3-builtins` | `crates/du-t3-builtins` | Yes | 100% stable (zero `syn`) | 10 literal proc-macros: 2 Peano (`builtin_nat_lit!`, `builtin_fin_lit!`) + 8 arbitrary-precision radix (`builtin_{nn_,}{bin,oct,dec,hex}_lit!`) |
| `du-t3` | `crates/du-t3` | Yes | 100% stable (`#![no_std]`) | User-facing facade re-exporting core, macros, builtins; defines `pub mod std` (`TBool`, `TNat`, `TOrdering`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn` + `Map` combinators `TList::Map`/`TVec::Map`/`TOption::Map`/`TResult::Map`/`TResult::MapErr` + `lit!` + `Reify`, default `std` feature), `setup!()`, and opt-in `require-driver` |
| `du-t3-driver` | `crates/du-t3-driver` | Yes | Library stable (`diag`); analysis requires `--features driver` (`rustc_private`, Unix) | Pure library (`serde` + `serde_json` only): 3-layer `Program<'tcx>`, `holes/`, Phase 2A/2B, `DttEmitter`, `WorkspaceService` |
| `du-t3-lsp` | `crates/du-t3-lsp` | Yes | Empty lib on stable; `--features driver` enables LSP | `lsp-server` + `lsp-types` Language Server over `WorkspaceService` |
| `du-t3-mcp` | `crates/du-t3-mcp` | Yes | Empty lib on stable; `--features driver` enables MCP | 13-tool `rmcp` MCP server over `WorkspaceService` (`check`, `list_holes`, `inspect_hole`, `fill_holes`, `list_program`, `list_domain`, `find_by_type`, `show_definition`, `suggest_arms`, `inspect_goal`, `eval`, `check_eq`, `cargo_verify`) |
| `cargo-du-t3` | `crates/cargo-du-t3` | Yes | Empty lib on stable; bin requires `--features driver` (`rustc_private`, Unix) | Single `cargo-du-t3` binary: `RUSTC_WORKSPACE_WRAPPER`, CLI queries, `init` (`assets/SKILL.md`), `doctor`, dispatching `lsp` / `mcp` |
| `du-t3-corpus` | `crates/du-t3-corpus` | `false` | 100% stable | End-to-end passing corpus (14 test modules in `tests/pass/`) + 76-fixture failing UI test harness (`tests/fail.rs` + `tests/ui/*.rs`) |
| `du-t3-example-*` | `examples/{tensor,registry,protocol,bytecode}` | `false` | 100% stable | Flagship showcase crates depending solely on `du-t3` |

---

## 3. Full Compilation Lifecycle

```mermaid
flowchart TD
    user(["User / Editor / AI Agent"])
    cargo["<code>cargo du-t3 check|test|build|doc</code><br/>(<code>RUSTC_WORKSPACE_WRAPPER = self</code>)"]
    svc["<code>WorkspaceService</code> (in-process)<br/>CLI queries · LSP · 13-tool MCP"]
    probe{"Links <code>du_t3</code> /<br/><code>du_t3_core</code>?"}
    plain["<code>exec</code> real <code>rustc</code><br/>(zero overhead)"]
    macro["<code>du-t3-macros</code> + <code>du-t3-builtins</code><br/><code>program!{}</code> → <code>{formation,intro,elim,conv}</code> +<br/><code>{Term,Expr,Value}</code> + <code>__du_t3_compute_&lt;Fn&gt;</code> +<br/><code>_match_k</code>/<code>_block_k</code>/<code>_struct_k</code>/<code>_pi_motive</code>/<code>below</code> + <code>holes</code>"]
    driver["<code>du_t3_driver::run</code> (<code>after_expansion</code>)<br/>Phase 1 <code>Program&lt;'tcx&gt;</code> + <code>holes/</code> → Phase 2A → Phase 2B"]
    rustc["<code>rustc</code> Trait Solver + Borrow Checker + Codegen<br/>+ Phase 3 <code>DttEmitter</code> (pretty <code>[dtt]</code> diagnostics)"]
    out(["Verified binary (0B DTT runtime) or JSON / LSP / MCP result"])

    user --> cargo
    user --> svc
    cargo --> probe
    probe -- "No (probe / proc-macro / dep)" --> plain
    probe -- "Yes (<code>--cfg du_t3_driver</code>)" --> macro
    svc -- "<code>COMPILER_LOCK</code> + 16 MB thread + <code>FileLoader</code> overlay" --> macro
    macro --> driver
    driver --> rustc
    rustc --> out
```

1. **Cargo wrapper dispatch**: `cargo-du-t3` invokes `cargo` with `RUSTC_WORKSPACE_WRAPPER = self` (and injects `--cfg du_t3_driver` into `RUSTDOCFLAGS` for `test`/`doc`). Non-`du-t3` crates, probes, build scripts, and proc-macros immediately `exec` plain `rustc`; `du-t3` crates run `du_t3_driver::run` in-process with `--cfg du_t3_driver`.
2. **Macro expansion**: `du_t3::setup!();` expands to `use ::du_t3::prelude::*;` (plus the `require-driver` guard if enabled); `du_t3::program! { ... }` runs `parse → analyze/lower → ir → emit`, stamping `Dtt::Expr` tags (30 `ExprKind`s), the 27 `Dtt::*` marker supertraits, and `#[diagnostic::on_unimplemented]` messages onto every emitted item.
3. **Driver verification (`after_expansion`)**: Phase 1 builds `Program<'tcx>` + `KernelDefs`/`StdDefs` + `holes/`; Phase 2A runs structural, closed-world, and SCT checks; if clean, Phase 2B runs targeted `InfCx` (`solver`/`solver_crawl`) + `IsDefEq` checks; then `holes` and `value_param_eq` emit their diagnostics. Any Phase 2 error aborts cleanly before raw `rustc` cascades.
4. **`rustc` kernel & Phase 3 (`after_analysis`)**: `rustc` runs its full trait solver (default solver or `-Znext-solver`), borrow checker, coherence checker, and LLVM codegen (erasing all DTT witnesses to 0 runtime overhead). Under `WorkspaceService`, `QueryCallbacks` continues into `after_analysis` whenever Phase 2A/2B is clean and captures full Fluent-rendered `rustc` errors via `make_capturing_snippet_emitter`.

---

## 4. Toolchain Decoupling & `compat.rs` Isolation Boundary

This repository pins one exact Rust release for developing and building `cargo-du-t3` in [`rust-toolchain.toml`](https://github.com/levzlotnik/du-t3/blob/main/rust-toolchain.toml):

```toml
[toolchain]
channel = "1.99.1"
components = ["rustc-dev", "rust-src", "rust-analyzer"]
```

- **Library crates** compile on 100% stable Rust (`>= 1.99.1`, `#![no_std]`-compatible) across all platforms; the whole kernel + macro ABI is verified under **both** the default `rustc 1.99.1` solver and `RUSTFLAGS="-Znext-solver"` at default `recursion_limit = 128`.
- **Decoupled `cargo-du-t3` (`BUILT_SYSROOT`)**: `du-t3-driver` and `cargo-du-t3` link `rustc_private` (`RUSTC_BOOTSTRAP=1`) on Linux and macOS (Unix) and record their build sysroot (`DU_T3_BUILT_SYSROOT`). `cargo du-t3 <cmd>` and `WorkspaceService` automatically pin `RUSTC`/`RUSTDOC` to `BUILT_SYSROOT` (isolating `target/du-t3` whenever the user's ambient toolchain differs), so downstream user projects never need a `rust-toolchain.toml`.
- **`crates/du-t3-driver/src/compat.rs`** quarantines every version-sensitive `rustc_*` API behind a uniform internal facade:
  - *Type & predicate queries*: `type_of`, `impl_trait_ref`, `predicates_of`, `explicit_predicates_of`, `explicit_supertrait_def_ids` (HIR-direct supertraits so mutual `__CanCall` cycles never trigger `E0391` before SCT), `instantiate_clause`, `item_bounds`, `param_env`, `explicit_param_env`, `elaborate_clauses`, `elaborated_param_env`, `new_projection`, `as_projection`.
  - *Solver & normalization*: `check_predicate`, `predicate_must_hold`, `normalize_ty`, `eval_normalize`, `unique_impl_obligations`, `unify_inherent_impl_args`.
  - *Crate, trait, module & HIR helpers*: `find_crate`, `all_traits_in_crate_graph`, `module_children`, `find_child`, `find_child_mod`, `local_impls_in_mod`, `impl_is_of_trait`, `assoc_items`, `assoc_item_has_default`, `impl_assoc_type`, `impl_assoc_type_by_def`, `lower_hir_ty`, `append_hir_args`.
  - *Diagnostics*: `make_snippet_emitter`, `make_silent_snippet_emitter`, `make_capturing_snippet_emitter`, `diag_plain_text`.

All other driver modules program strictly against `compat.rs`, so upgrading `rustc` is localized to one file.

---

## 5. Four-Layer Testing Pyramid

| Layer | Crates / Suites | What It Verifies |
|---|---|---|
| **Layer 1** (stable) | `du-t3-core/src/teeth.rs`, `du-t3-macros` & `du-t3-builtins` doctests, `du-t3` doctests (with & without `std`) | Non-vacuity teeth (7 judgements, `Unit`/`Void` contracts, 30-ctor `ExprKind` + 4 predicates), empty `program! {}`, parser/literal `compile_error!`s, 10 builtin macros, facade re-exports |
| **Layer 2** (stable) | `du-t3-corpus` (14 test modules in `tests/pass/` + **76** `tests/ui/*.rs` fixtures), `du-t3/tests/std_*.rs` integration tests, `examples/{tensor,registry,protocol,bytecode}` | Cross-crate GADTs/ATBs/Pi attachments, kind-tagged `use`, `below`/`BRecOn` course-of-values recursion, `index_shenanigans` + `mul_add_bits` + `pi_types` + `attachments` + `recursion` lowering, exact `EXPECT_ERROR`/`EXPECT_SUBSTRING`/`EXPECT_ABSENT` rustc codes, stdlib + `Reify` + `Map` combinators, flagship runtime & `compile_fail` tests |
| **Layer 3** (`--features driver`) | `du-t3-driver/tests/driver/*.rs` (`in_process`, `holes`, `holes_stress` 13-hole suite, `mltt_nbe`, `checks_regression`), `cargo-du-t3/tests/driver/*.rs` (`phase2`, `cli`, `features`, `showcases`, `snapshots`) + 5 blessed `cargo-du-t3/tests/snapshots/*.stderr` | In-process `run_collecting` & `run_with_program`, `after_analysis` error capture, typed-hole exact + stress suites, MLTT + NbE ABI driver checks, `ValueParamDefEq` & upstream lookup hint regressions, single-binary wrapper/CLI/`init`/`doctor`/queries, Phase 2A/2B checks, showcase driver checks, exact CLI snapshots |
| **Layer 4** (`--features driver`) | `du-t3-lsp/tests/lsp.rs`, `du-t3-mcp/tests/mcp.rs`, `cargo-du-t3/tests/{lsp,mcp}_stdio.rs` | All 13 MCP tools (`tokio::io::duplex` + `TokioChildProcess`) and full LSP lifecycle (`Connection::memory()` + black-box `Content-Length:` stdio) |

### Standard Five-Check Verification Sequence

Run these five checks in order (so `du-t3-driver`'s artifact lookup sees the default-features `libdu_t3.rlib`):

```bash
# 1. Facade without std feature
cargo test -p du-t3 --no-default-features

# 2. Clean default-features workspace test (default solver)
cargo clean -p du-t3 && cargo test --workspace

# 3. Full workspace test under Rust's next-generation trait solver
RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Znext-solver" cargo test --workspace

# 4. Zero-warning rustdoc across the workspace
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace

# 5. Full rustc_private driver, CLI, typed-hole, LSP, and MCP suite
RUSTC_BOOTSTRAP=1 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc \
  cargo test -p du-t3-driver -p du-t3-lsp -p du-t3-mcp -p cargo-du-t3 --features driver
```