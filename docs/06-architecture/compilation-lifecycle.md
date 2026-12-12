# Full Compilation Lifecycle

Tracing a single user crate containing `du_t3::setup!();` and `du_t3::program! { ... }` from source file to verified binary or interactive IDE/agent response:

```mermaid
flowchart TD
    user(["User / Editor / AI Agent"])
    cargo["<code>cargo du-t3 check|test|build|doc</code><br/>(<code>RUSTC_WORKSPACE_WRAPPER = self</code>)"]
    svc["<code>WorkspaceService</code> (in-process)<br/>CLI queries · LSP · 9-tool MCP"]
    probe{"Links <code>du_t3</code> /<br/><code>du_t3_core</code>?"}
    plain["<code>exec</code> real <code>rustc</code><br/>(zero overhead)"]
    macro["<code>du-t3-macros</code> + <code>du-t3-builtins</code><br/><code>program!{}</code> → <code>{formation,intro,elim,conv}</code> + <code>holes</code> + <code>adapters</code>"]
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

---

## Stage 1 — Cargo Invocation & Wrapper Dispatch

1. User (or editor / agent) runs `cargo du-t3 check` (or `test` / `build` / `doc`).
2. `cargo-du-t3` invokes `cargo` with `RUSTC_WORKSPACE_WRAPPER = <path-to-cargo-du-t3>` (and `RUSTDOCFLAGS += " --cfg du_t3_driver"` for `test`/`doc`).
3. For every crate in the build graph, Cargo calls `cargo-du-t3 <rustc> <args...>`:
   - If the invocation is a probe (`-vV`, `--print`), build script, proc-macro, or does not pass `--extern du_t3=` / `du_t3_core=`, `cargo-du-t3` immediately `exec`s `<rustc>` directly.
   - Otherwise, `cargo-du-t3` injects `--cfg du_t3_driver` and calls `du_t3_driver::run` in-process.

---

## Stage 2 — Macro Expansion (`du-t3-macros` + `du-t3-builtins`)

Inside `rustc` macro expansion:
1. `du_t3::setup!();` expands to `use ::du_t3::prelude::*;` (plus the `#[cfg(not(du_t3_driver))] compile_error!(...)` guard if `require-driver` is enabled).
2. `du_t3::program! { ... }` runs `parse → analyze → lower → ir → emit`:
   - Domains emit `{formation, intro, elim, conv}` modules tagged with `Dtt::Expr` and inheriting the global `Dtt::{AsTrait, Motive, Matcher, HasElim, Interface}` marker supertraits.
   - Functions emit `AsTerm`, `App`, `CanCall: Dtt::CanCall`, `Call`, `_ReturnCheck: Dtt::ReturnCheck`, plus `_match_k` (`Input: Dtt::MatchInput`, `ArmCheck: Dtt::ArmCheck`), `_block_k` (`ComputeBlock: Dtt::ComputeBlock`), `_struct_k`, and `holes::<name>`.
   - Attachments emit `adapters::pi_<hash>::Adapter`.
   - Literal macros expand via `du-t3-builtins` (`builtin_nat_lit!`, `builtin_fin_lit!`).

---

## Stage 3 — Driver Verification (`Callbacks::after_expansion`)

Before `rustc` runs its main `analysis` pass:
1. **Phase 1 (`program/`)**: `Program::collect(tcx)` locates `du_t3_core` strictly, discovers all subtraits of the 10 global `Dtt::*` marker traits (`GlobalTraitCollect` → `GlobalTraits`), decodes `tcx.all_impls(du_t3_core::Expr)` (`ExprDecode` / `ExprView`), runs all 9 pure `DriverCollect` entity tables + `StdDefs` (`du_t3_std` `DefId`s), and runs the 7-file `holes/` engine to populate `Program<'tcx>.holes`.
2. **Phase 2A (`checks/`)**: Emits any Phase 1 `abi_errors` (`MalformedDomain`), then runs `exhaustiveness`, `arm_bounds`, `struct_lits`, `closed_world`, `termination` (SCT), and `holes` — all strictly by `Program` `DefId`s and `ExprKind`.
3. **Phase 2B (`checks/`)**: If Phase 2A is error-free, runs targeted `InfCx` checks (`solver.rs`) and real `tcx`-level `IsDefEq` checks (`def_eq.rs`, pretty-printing normalized terms via `pretty_ty(tcx, prog, ...)`).
4. If Phase 2A/2B reported errors, the driver aborts before noisy downstream raw `rustc` trait-solver cascades run.

---

## Stage 4 — `rustc` Trait-Solver Kernel & Phase 3 (`DttEmitter`)

When Phase 2A/2B pass (or during plain stable `cargo build`), `rustc` runs its full trait solver, borrow checker (`'a`), coherence checker, and LLVM codegen:
- Every DTT type, equality, and sealed domain witness is erased to zero-sized types (or transparent `Data<..., I>` wrappers), leaving **zero runtime overhead**.
- Under `cargo-du-t3`, any residual diagnostic reaching `analysis` is classified by `DttEmitter`, which appends a concise `[dtt]` note and records it in `DiagSink`.

---

## Interactive Path (CLI Queries, LSP, MCP)

When `cargo du-t3 holes`, `fill-hole`, `eval`, `check-eq`, `show-definition`, `lsp`, or `mcp` runs:
1. `WorkspaceService` resolves/caches dependency `.rlib`s (`CrateContext` + `dep_stamps`).
2. Acquires `COMPILER_LOCK`, spawns a 16 MB worker thread with in-memory `FileLoader` overlays (unsaved editor buffers, speculative `fill-hole` splices, or synthetic `__du_t3_query_probe` modules).
3. Executes Stages 2–4 in-process with `make_silent_snippet_emitter`, returning typed `DiagSink` diagnostics and `ProgramSummary` / `HoleInfoView` JSON straight to the caller.
