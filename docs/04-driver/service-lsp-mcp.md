# In-Process `WorkspaceService`, CLI, LSP & MCP

All interactive features of `du-t3` live inside **one single binary — `cargo-du-t3`** (`crates/du-t3-driver/src/bin/cargo_du_t3.rs`, gated by `required-features = ["driver"]`) — backed by a shared in-process analysis library (`du_t3_driver::service`).

---

## 1. Self-Dispatching Single-Binary Architecture (`cli/`)

`cargo-du-t3` serves two roles from the exact same executable:

1. **User-facing CLI (`cli/mod.rs`)**:
   - **Cargo wrapper (`cli/wrapper.rs`)**: `check`, `test`, `build`, `clippy`, `doc`, `run` invoke `cargo` with `RUSTC_WORKSPACE_WRAPPER = std::env::current_exe()`. For `test` and `doc`, it also injects `--cfg du_t3_driver` into `RUSTDOCFLAGS` so doctests work seamlessly under `require-driver`.
   - **Query commands (`cli/query.rs`)**: `check --json`, `holes`, `fill-hole`, `show-definition`, `list`, `eval`, `check-eq`, `suggest-arms`, `inspect-goal`.
   - **Project & diagnostics (`cli/{init,doctor,skill}.rs`)**: `init` (with opt-in `--with-mcp` and `--with-skill` embedding `assets/SKILL.md` via `include_str!`), `doctor`.
   - **Protocol servers**: `mcp [--project-dir <dir>]` and `lsp [--project-dir <dir>]`.
2. **`RUSTC_WORKSPACE_WRAPPER` mode (`cli/wrapper.rs`)**:
   When Cargo invokes `cargo-du-t3 <path-to-rustc> <args...>`:
   - Probes (`-vV`, `--print`), build scripts, proc-macros, and crates without `--extern du_t3=` / `du_t3_core=` immediately `exec` real `rustc` with zero overhead.
   - Crates linking `du_t3` / `du_t3_core` run `du_t3_driver::run` directly in-process with `--cfg du_t3_driver`.

---

## 2. In-Process `WorkspaceService` (`service/`)

`crates/du-t3-driver/src/service/` powers CLI queries, LSP, and MCP identically without ever spawning `cargo-du-t3` subprocesses or writing temp files:

- **`context.rs`**: Runs `cargo metadata` and builds/caches dependency `.rlib` paths + rustc flags (`CrateContext`), tracking `dep_stamps` (file modification times of dependencies) so edits to upstream workspace crates automatically invalidate stale caches.
- **`COMPILER_LOCK` + 16 MB worker threads**: Because `rustc_driver` uses thread-local globals and deep trait-solver recursion, every in-process analysis runs under a process-wide mutex (`COMPILER_LOCK`) on a dedicated 16 MB stack worker thread, with an in-memory `FileLoader` overlaying unsaved editor buffers or synthetic query probes.
- **`analysis_lock` caching (`mod.rs`)**: Caches the latest `CrateAnalysis` keyed by `(package, file_stamps, overlays)` so consecutive `hover`, `inlayHint`, `codeAction`, or `show_definition` calls return instantaneously.
- **`query.rs`**:
  - **`eval`**: auto-detects `du_t3::program!` surface blocks (`{ let ...; ... }`, `match ...`, leading `use ...;`, inline `zstruct` literals) and lowers them inside a synthetic `zfn __Eval<__U: Unit::AsTrait>: Eval`; plain type expressions take the direct `type __Probe = <expr>;` path.
  - **`check_eq`**: checks `Lhs: IsDefEq<Rhs>` and normalizes both sides via `compat::eval_normalize`.
- **`source.rs`**:
  - **`show_definition`**: extracts exact surface snippets (leading `///` doc comments & `#[...]` attributes through the balanced closing `}` or `;`) from live overlays or disk.
  - **`fill_hole`**: converts 1-based `SpanInfo` coordinates to exact byte offsets, splices the candidate replacement into a cloned in-memory overlay, runs `analyze_crate`, returns `{ typechecks, crate_ok, applied, errors, remaining_holes }` (supporting progressive sub-hole refinement like `TNat::Succ<?rest>`), and writes to disk **only** when `apply == true && typechecks == true`.

---

## 3. LSP Server (`lsp.rs`)

Built on official `lsp-server` + `lsp-types` over stdio (`Content-Length:` framing):
- Accurate **UTF-16 ↔ char column conversion** (handles non-BMP Unicode characters without cursor drift).
- Supports `textDocument/didOpen`, `didChange` (in-memory overlay), `didSave`, `didClose`, `publishDiagnostics`, `hover` (items + rich `?name` hole markdown), `inlayHint`, and `codeAction` (missing match-arm fixes + `?name` hole fill quick-fixes prioritizing `in_scope` candidates).

---

## 4. 9-Tool MCP Server (`mcp.rs`)

Built on official `rmcp` v3 over stdio (`tokio::task::spawn_blocking` bridging into `WorkspaceService`):
`list_program`, `check_crate`, `eval`, `check_eq`, `suggest_arms`, `inspect_goal`, `du_t3_holes`, `show_definition`, and `fill_hole`.
