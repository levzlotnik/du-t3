# `du-t3-driver` — Proactive Compiler Pass, Service, MCP & LSP

`crates/du-t3-driver` is a single-pass `rustc_driver` compiler wrapper linked
against `rustc_private` (version-locked to the repo pin, **rustc 1.99.1**,
gated behind `--features driver`). It plugs into regular Cargo builds via
`RUSTC_WORKSPACE_WRAPPER`, collects the crate's DTT world into a unified
`Program<'tcx>` inside `Callbacks::after_expansion`, enforces closed-world DTT
invariants and proactive surface diagnostics *before* rustc's `analysis` pass
runs, and wraps rustc's diagnostic emitter (`DttEmitter`) for remaining
userspace errors.

The crate is also a **library-first** analysis engine: `du_t3_driver::service`
runs the compiler pass in-process on worker threads and returns typed Rust
structs straight from RAM. The official `rmcp` MCP server (`mcp.rs`) and the
official `lsp-server` + `lsp-types` language server (`lsp.rs`) both wrap that
service with direct Rust function calls — no subprocess JSON IPC and no
temporary JSON files.

---

## 1. Compilation Lifecycle & Integration

```text
  cargo check / build / test  (with RUSTC_WORKSPACE_WRAPPER=du-t3-driver)
        │
        ▼
  du-t3-driver shim (src/bin/du_t3_driver.rs — zero rustc_private)
  ├── Strips Cargo's wrapped `rustc` argument
  ├── Passes `-vV`, `--print`, proc-macros, and build scripts straight through
  └── Dispatches DTT compilations to `du-t3-driver-impl`
        │
        ▼
  du-t3-driver-impl (src/bin/du_t3_driver_impl.rs — rustc_private)
  ├── Auto-detects `--sysroot` if omitted and injects `--cfg du_t3_driver`
  └── Runs `rustc_driver::run_compiler` with `DttCallbacks`
        │
        ├── Macro expansion (`du_t3::program!`) + name resolution
        │
        ▼
  Callbacks::after_expansion(tcx)
        │
        ├── Phase 1 — Eager Collection (`program/`)
        │     Single `tcx.all_impls(du_t3_core::Dtt::IsDtt)` query discovers every
        │     local + upstream `zenum`, `zstruct`, `decl zfn`, and `zfn`
        │     (including associated `zfn`s nested inside `impl Dom { ... }`)
        │
        ├── Phase 2A — Structural Cross-Checks over `Program<'tcx>`
        │     1. Match exhaustiveness & duplicate arms
        │     2. Constructor validity & strict arm field bounds
        │     3. `zstruct` literal completeness
        │     4. Closed `InferType` & sealed `Gate`
        │     5. Structural termination (Size-Change Termination)
        │
        ├── Phase 2B — Targeted `InfCx` Solver Checks (when Phase 2A is clean)
        │     6. `ComputeBlock` `let` bindings (preempts `E0275` overflow)
        │     7. Expression scrutinees (`match Expr as Dom::AsTrait<...>`)
        │     8. `zstruct` literal field RHSs
        │     9. `zfn` arm / body return RHSs
        │
        ├── Any Phase 2 errors? ── YES ──▶ Emit surface `[dtt]` diagnostics,
        │                                  return `Compilation::Stop`
        │                                  (rustc `analysis` never runs!)
        └── NO ──▶ Return `Compilation::Continue`
                      │
                      ▼
               Phase 3 — Regular `rustc` `analysis` + codegen + `DttEmitter`
               (appends `[dtt]` context notes on userspace `AssertEq`,
                external call mismatches, and `E0603` private `seal` errors)
```

The `du-t3` facade's opt-in **`require-driver`** feature is independent of the
driver's own `driver` Cargo feature: `setup!()` refuses to compile unless
`--cfg du_t3_driver` is set (the shim injects it), so a crate that opts in can
never silently build without the verification pass.

---

## 2. Self-Hosted Discovery & Surface Metadata

### 2.1 Kernel Meta-Domain (`du_t3_core::Dtt`)

`crates/du-t3-core` (the hand-written kernel, re-exported verbatim by the
`du-t3` facade as `du_t3::Dtt`) hosts a hand-written meta-domain so
discovery never relies on module-name string heuristics:

- **`Dtt::MetaKind`**: hand-written `zenum` with constructors `Zenum`,
  `Zstruct`, `DeclZfn`, `Zfn`.
- **`Dtt::Meta`**: hand-written `zstruct` with `type Kind: MetaKind::AsTrait;`.
- **`Dtt::IsDtt<Kind: MetaKind::AsTrait>: Meta::Interface<Kind = Kind>`**:
  - `zenum Dom` / `zstruct Dom` / `decl zfn Sig` implement `IsDtt<Kind>` on
    `formation::AsType<...>`.
  - Both standalone `zfn F` and `zfn as Sig F` implement `IsDtt<Zfn>` on
    `F::InputArgs<...>`.
  - `du_t3::Unit` and `du_t3::Void` implement `IsDtt<Zenum>` on `AsType` (so both
    kernel domains are discovered uniformly). `MetaKind` and `Meta` themselves
    omit `IsDtt` to avoid circularity.
- **`Dtt::IsDttTerm<Kind: MetaKind::AsTrait>`**: carried as a supertrait on
  every `{Dom}::AsTrait<...>` and implemented on every canonical introduction
  (`Ctor`, `Data`, `Lambda`).

The kernel crate is located at runtime by its crate name: `discover_kernel`
looks for `du_t3_core` first and falls back to the `du_t3` facade, whose
glob re-export resolves every fixed kernel item (`Type`, `InferType`,
`TypeCheck`, `AssertEq`, `Dtt::IsDtt`, ...) to the same `DefId`s. A
compilation that links only the facade (for example the UI fixtures, which
pass `--extern du_t3=...`) therefore behaves identically; the kernel rlib and
the `du_t3_builtins` proc-macro library it pulls in are found through the
`-L dependency=<target>/debug/deps` search path.

### 2.2 Associated `zfn`s Inside `impl Dom { ... }`

A `zfn` attached to a domain through `impl Dom { ... }` lowers to a `pub mod
Name` nested inside `pub mod Dom`; its `InputArgs<...>` bundle still implements
`Dtt::IsDtt<Dtt::MetaKind::Zfn>`, so Phase 1 discovers it from the parent of
`InputArgs` exactly like a top-level function (`collect_zfn_tree` reads the
`__DTT_META` const, the `ImplCompute`/`Domain`/`Matcher`/`Arm*` items, and the
`_match_k` / `_block_k` / `_struct_k` children of that module wherever it is
nested). The receiver sugar `Self` is an ordinary telescope parameter
(`__Self: Dom::AsTrait<...>`) by the time the driver runs, so the ATB rules
apply unchanged: an inferred `match Self` on an indexed receiver that carries no
`N = ...` binding is rejected in Phase 2A. Diagnostics name a nested function by
its path (`Bool::Spin`) and a top-level one by its name (`Loop`).

### 2.3 Surface Spans & `__DTT_META` (`crates/du-t3-macros`)

- `du-t3-macros` threads real user source spans via `quote_spanned!` onto domain
  items, `impl ImplCompute` arms, `type _Ret`, `ComputeBlock` `let` bindings,
  `_struct_k` literals, and `_match_k` modules, so `du-t3-driver` highlights exact
  lines inside `du_t3::program! { ... }`.
- Lowered function and helper modules (`zfn`, `_match_k`, `_block_k`,
  `_struct_k`) emit `#[doc(hidden)] pub const __DTT_META: &str = "...";`
  recording structural origin (`scrut_slot`, `nested` vs. `expr_scrut`, `lets`,
  target `zstruct`) readable directly from local HIR without const-eval.

---

## 3. Module Layout & Toolchain-Version Isolation

```text
crates/du-t3-driver/
├── build.rs                    Records `rustc -vV` (`DU_T3_RUSTC_VERSION`) & sysroot rpath
└── src/
    ├── lib.rs                  `rustc_private` externs, `run`, `run_passthrough`,
    │                           `run_collecting`, `COMPILER_LOCK`
    ├── bin/
    │   ├── du_t3_driver.rs     Thin std-only `RUSTC_WORKSPACE_WRAPPER` shim
    │   ├── du_t3_driver_impl.rs `rustc_private` direct driver CLI (feature-gated)
    │   └── cargo_du_t3.rs      `cargo du-t3 check/test/build/mcp/lsp`
    ├── compat.rs               Single version-isolated boundary wrapping `rustc_*` APIs
    ├── callbacks.rs            `DttCallbacks` (`config` + `after_expansion`)
    ├── program/
    │   ├── mod.rs              `Program<'tcx>` container
    │   ├── collect.rs          Phase 1 eager collector
    │   └── types.rs            `Domain`, `ZfnDef`, `ComputeBlockDef`, ...
    ├── checks/
    │   ├── mod.rs              Phase 2A → Phase 2B orchestrator
    │   ├── exhaustiveness.rs   Check 1: missing arms (with skeletons) & duplicates
    │   ├── arm_bounds.rs       Check 2: constructor membership & strict arm bounds
    │   ├── struct_lits.rs      Check 3: incomplete `zstruct` literals
    │   ├── closed_world.rs     Check 4: closed `InferType` & sealed `Gate`
    │   ├── termination.rs      Check 5: Size-Change Termination (SCT)
    │   └── solver.rs           Phase 2B (Checks 6–9): targeted `InfCx` checks
    ├── emitter.rs              Phase 3: `DttEmitter` wrapper
    ├── pretty.rs               Shared DTT term printer (string + `Ty<'tcx>`)
    ├── diag.rs                 Structured `DttDiagnostic` + in-memory `DiagSink`
    ├── service/
    │   ├── mod.rs              `WorkspaceService` (cache, overlays, hover, inlay hints)
    │   ├── context.rs          Cargo metadata → exact `rustc` argument vector
    │   ├── query.rs            In-process `analyze` / `normalize` / `check_eq` passes
    │   └── types.rs            Typed, serializable result model
    ├── mcp.rs                  Official `rmcp` server wrapping `WorkspaceService`
    └── lsp.rs                  Official `lsp-server`/`lsp-types` server wrapping it
```

All version-sensitive `rustc_private` calls (`impl_trait_ref`, `type_of`,
`clauses_of`, `item_bounds`, `Unnormalized`, `LocalModId`, `ObligationCtxt`,
`AnnotateSnippetEmitter`) are isolated in `src/compat.rs`, keeping `program/`
and all `checks/*` decoupled from compiler internals when upgrading the pinned
toolchain.

### 3.1 Feature gating

- **Default build**: only `serde`/`serde_json`; the thin `du-t3-driver` shim and
  `cargo-du-t3` build on 100% stable Rust with no `rustc_private` linkage.
- **`driver` feature**: enables `rustc_private`, the collector/checks/emitter,
  `service`, `mcp`, `lsp`, and the optional `rmcp`, `tokio`, `schemars`,
  `lsp-server`, and `lsp-types` dependencies. Those five dependencies are
  **never** added to `du-t3`, `du-t3-core`, `du-t3-macros`, `du-t3-builtins`, or
  `du-t3-std`.

### 3.2 Library-first in-process execution

`WorkspaceService` resolves a Cargo package with `cargo metadata`, builds the
exact `rustc` argument vector, ensures dependency artifacts with one
`cargo check`, and then runs the same `run_compiler` pass on a fresh 16 MB
worker thread with:

- a silent `DttEmitter`,
- an in-memory `FileLoader` overlay (unsaved buffers substitute the crate root
  in RAM), and
- the process-wide `COMPILER_LOCK` so concurrent service/MCP/LSP calls
  serialize instead of racing rustc's global state.

Results are cached by a source fingerprint (manifest, `Cargo.lock`, source
files, and active overlays), so an editor keystroke re-analyzes automatically
while an unchanged buffer reuses the cached analysis. `run` and
`run_passthrough` remain single-shot CLI entry points; `run_collecting` and the
service queries take the compiler lock.

---

## 4. Phase 2 Checks in Detail

### Phase 2A — Structural Cross-Checks

1. **Exhaustiveness, explicit ATB index bindings & duplicate arms (`checks/exhaustiveness.rs`)** —
   preempts `E0046` directly on `_match_k::Matcher` and `E0119` on duplicate
   `Input` impls for `Arm*`. Emits missing constructors with paste-ready arm
   skeletons (derived from each constructor's canonical `InferType` impl),
   points at both arm spans for duplicates, and rejects any `match` on an
   ATB-indexed `zenum` inside `du_t3::program!` that omits an explicit
   `Idx = ...` binding.
2. **Constructor validity & strict arm bounds (`checks/arm_bounds.rs`)** —
   preempts `E0271`/`E0284` and closes the partial-arm gap (`_match_k::Matcher`
   strips extra bounds like `+ SneakyExtra` on `TypeCheck<T>`). Permits only
   exact declared constructor bounds, principled narrowing
   `TypeCheck<Dom::AsType<...>>` → `Dom::AsTrait<...>`, and sound weakening;
   skips impossible `=> !` arms (which carry no `ImplCompute` impl).
3. **`zstruct` literal completeness (`checks/struct_lits.rs`)** — preempts
   `E0046` on `_struct_k::Carrier` by listing exact missing `type`, `const`,
   and `fn` items from `ZstructDef::items`.
4. **Closed `InferType` & sealed `Gate` (`checks/closed_world.rs`)** — rejects
   any `impl InferType` (local or upstream) targeting a DTT domain's `AsType`
   whose `Self` is not in `{Dom}::intro`, and rejects local external `Gate` /
   `Sealed` impls before rustc emits `E0277`. Macro-emitted `impl InferType`
   for `_match_k::Arm*` targeting local `DomainAsType` are permitted because
   `DomainAsType` is not a DTT domain type former.
5. **Size-Change Termination (`checks/termination.rs`)** — builds the unified
   size-change call graph over local `zfn`, `zfn as Sig`, `_match_k`,
   `_block_k`, and `_struct_k` nodes from `CanCall`, `ComputeBlock`,
   `Interface`, and `HasElim`/`InDomain` delegation edges (`<` for strict
   non-`Type` constructor subterms, `=` for pass-through params), computes
   transitive closure, and rejects any idempotent self-cycle lacking `<` on its
   diagonal.

### Phase 2B — Targeted `InfCx` Checks

Evaluates expressions inner-before-outer inside each item's `ParamEnv`,
comparing normalized `<Rhs as InferType>::Type` against the expected domain
`AsType` first (so recursive callees like `Double::Call<N>` fail in one step
without ever hitting `E0275`), then falling back to `evaluate_obligation`:

6. **`ComputeBlock` `let` bindings** — catches `let S: Mode::AsTrait = Double::Call<N>;`
   at the `let` span (preempting plain rustc's `E0275` overflow!), including
   blocks whose tail is a `match` or struct literal.
7. **Expression scrutinees** — checks `match Expr as Dom::AsTrait<...>` at the
   `match` span by resolving the `<Scrut as Dom::HasElim>::Elim<Matcher>`
   projection on the parent's `ImplCompute`, `_block_k`, or `_struct_k` impls,
   so a `match` that is the tail of a compute block (or sits inside a literal
   value) is checked too. Only the scrutinee domain's point judgement
   (`Dom::AsTrait<...>` / `TypeCheck<...>`) is treated as a DTT expectation.
8. **`zstruct` literal field RHSs** — checks each `type Field = Rhs;` directly
   at the field span.
9. **`zfn` arm / body return RHSs** — checks each `ImplCompute`'s
   `type _Ret = Rhs;` against `ImplCompute::_Ret`'s declared bounds directly at
   the arm RHS span.

---

## 5. In-Process Service

`service::WorkspaceService` is the single Rust API shared by direct callers,
MCP, and LSP:

- `list_program`, `check_crate`, `normalize`, `check_eq`, `suggest_arms`,
  `inspect_goal` return typed, serializable structs from `service/types.rs`.
- `hover(file, line, col, package)` returns a `HoverInfo` with a title, DTT
  type, normalized term, detail, and span. It prefers a recorded hover entry
  (definitions, `ComputeBlock` `let` bindings, clause returns), then
  normalizes the live DTT expression under the cursor, and finally falls back
  to the enclosing `zfn` goal context.
- `inlay_hints(file, start_line, end_line, package)` returns `InlayHintInfo`
  entries for reduced `let` bindings and clause returns (`kind = "type"`) and
  for matching functions' inferred scrutinee domain / ATB bindings
  (`kind = "parameter"`).
- `with_overlay(path, text)` / `clear_overlay(path)` install unsaved buffers,
  so diagnostics, hover, and inlay hints always reflect the editor's in-memory
  text without touching disk.

The shared pretty printer (`pretty.rs`), diagnostic model (`diag.rs`), and
source-fingerprint cache are reused by every query; `service/query.rs` also
sets the `FileLoader`'s current directory to the project root so relative
paths resolve identically in-process and from a child process.

---

## 6. MCP Server (`mcp.rs`)

`mcp::DttMcpServer` implements `rmcp::ServerHandler` and exposes six tools:
`list_program`, `check_crate`, `normalize`, `check_eq`, `suggest_arms`, and
`inspect_goal`. Each tool runs the blocking service on Tokio's blocking pool
and returns pretty JSON text. `cargo du-t3 mcp [--project-dir <dir>]` starts the
stdio server in-process with `mcp::run_stdio_blocking`.

---

## 7. LSP Server (`lsp.rs`)

`lsp::serve(conn, default_project_dir)` runs the official `lsp-server` loop and
advertises:

- full-text `textDocumentSync` (`open_close`, `FULL` changes, `include_text`
  saves),
- `hoverProvider`,
- `inlayHintProvider`,
- `codeActionProvider`.

The workspace root is resolved from `workspace_folders` first, then the
deprecated `root_uri`, then `--project-dir`, then the process working
directory. `file://` URIs convert to and from `PathBuf` with `%XX`
percent-decoding/encoding (no extra crates).

Behavior:

- `didOpen` / `didChange` / `didSave` install or clear in-memory overlays,
  re-check the crate, and publish `textDocument/publishDiagnostics` (an empty
  array once every error is fixed). `didClose` clears the overlay and publishes
  an empty array.
- `textDocument/hover` returns Markdown (`title`, DTT type, normalized term,
  detail) with an optional range.
- `textDocument/inlayHint` returns `TYPE` / `PARAMETER` hints in the requested
  line range.
- `textDocument/codeAction` turns every diagnostic carrying a `Suggestion`
  into a preferred `quickfix` `CodeAction` with a `WorkspaceEdit`;
  `MissingMatchArm`, `MissingAtb`, and `IncompleteStructLiteral` produce clean,
  indented, paste-ready insertions.
- `shutdown` + `exit` terminate the loop cleanly.

`cargo du-t3 lsp [--project-dir <dir>]` starts the stdio server in-process with
`lsp::run_stdio`; the `--project-dir` flag is optional so editors can supply
the root through `workspace_folders` / `root_uri`.

---

## 8. Building, Testing, and Using `du-t3-driver`

`crates/du-t3-driver` is gated behind the non-default `driver` Cargo feature so
plain `cargo build` / `cargo test` on the workspace stays 100% stable Rust.

```bash
# Stable-only build of the shim and cargo subcommand (no rustc_private):
cargo build -p du-t3-driver

# Build and run the full E2E driver + MCP + LSP suites
# (requires rustc 1.99.1 + rustc-dev):
RUSTC_BOOTSTRAP=1 cargo test -p du-t3-driver --features driver

# Run Cargo on any workspace crate through du-t3-driver:
RUSTC_WORKSPACE_WRAPPER=target/debug/du-t3-driver cargo check -p du-t3-corpus

# Or use the zero-config subcommand:
cargo run -p du-t3-driver --features driver --bin cargo-du-t3 -- du-t3 check -p du-t3-corpus

# In-process servers:
cargo run -p du-t3-driver --features driver --bin cargo-du-t3 -- du-t3 mcp --project-dir .
cargo run -p du-t3-driver --features driver --bin cargo-du-t3 -- du-t3 lsp --project-dir .
```

Test layers:

- `tests/driver.rs` drives the real binaries directly and through the
  `RUSTC_WORKSPACE_WRAPPER` protocol: the passing corpus, every proactive
  Phase 2A/2B diagnostic against the UI fixtures, closed-world gaps,
  associated `zfn`s inside `impl Dom` blocks, `require-driver`, and Phase 3
  enrichment of userspace errors.
- `tests/mcp.rs` drives the official `rmcp` client against the in-process
  server over `tokio::io::duplex` and against the real `cargo-du-t3 mcp` child
  process over stdio.
- `tests/lsp.rs` drives `lsp_server::Connection::memory()` through a full
  session (initialize, diagnostics, quick fix, unsaved in-memory fix, hover,
  inlay hints, shutdown) and a real `cargo-du-t3 lsp` child process speaking
  Content-Length framed JSON-RPC over piped stdio.

> **Note for Nix / custom-linker environments:** `librustc_driver.so` from
> `rustup` links against system glibc (`/lib64/ld-linux-x86-64.so.2`). If your
> default `cc` in `PATH` targets a different glibc (e.g. a Nix profile `cc`),
> pass `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc` when building
> `du-t3-driver`.
