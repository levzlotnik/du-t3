# Four-Layer Testing Strategy

`du-t3` uses a four-layer verification pyramid where every layer can be run and debugged independently, culminating in a 5-check CI pipeline ([`../../.github/workflows/ci.yml`](../../.github/workflows/ci.yml)).

---

## The Four Layers

### Layer 1 — Kernel & Proc-Macro Tests (100% Stable Rust)
- **`crates/du-t3-core/src/teeth.rs`** (`#[cfg(test)] mod teeth;`): compile-time positive & negative non-vacuity teeth verifying `Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`, `Unit`, `Void::Absurd`, and `Dtt::ExprKind`.
- **`crates/du-t3-macros` & `crates/du-t3-builtins` doctests**: empty `program! {}`, smoke expansions, compute blocks, `impl Dom`, pass-through Rust items, and `compile_fail` parser/literal diagnostics.
- **`crates/du-t3` facade doctests**: tested both **with** default `std` and **without** (`--no-default-features`).

### Layer 2 — Corpus, Standard Library & Flagship Showcases (100% Stable Rust)
- **Passing corpus (`crates/du-t3-corpus/src/` + `tests/pass/*.rs`)**: split `du_t3::program!` blocks, cross-crate `impl ... as Sig;` attachments, indexed GADTs, borrowed `'a` lifetimes, runtime `zstruct` methods, and `AsDynTrait`.
- **Failing UI suite (`crates/du-t3-corpus/tests/fail.rs` + 57 fixtures in `tests/ui/*.rs`)**: compiles every fixture against freshly built workspace crates with `rustc` and asserts exact `EXPECT_ERROR`, `EXPECT_SUBSTRING`, and `EXPECT_ABSENT` directives.
- **Standard library integration suite (`crates/du-t3-std/tests/std_{pass,collections_pass,interop_pass,reify_pass}.rs`)**: exercises every `du_t3::std` domain, `lit!` macro, `TFn` mapping, and `const` `Reify` helper from downstream crates.
- **Showcases (`examples/{tensor,protocol,bytecode,registry}`)**: runtime integration tests plus `compile_fail` doctests proving invalid shapes, protocol transitions, stack underflows, and out-of-bounds schema indices are rejected.

### Layer 3 — Driver E2E, Typed Holes & Blessed Snapshots (`--features driver`)
- **`crates/du-t3-driver/tests/driver/*.rs`**: single-binary `cargo-du-t3` wrapper passthrough, `init`, `doctor`, direct `--json` CLI queries (`holes`, `fill-hole`, `show-definition`, full-block `eval`, `check-eq`, `suggest-arms`, `inspect-goal`), in-process `run_collecting` & `run_with_program` (including mandatory-eliminator `MalformedDomain` rejection), Phase 2A/2B checks (exhaustiveness, SCT, closed-world, `def_eq`), 13-hole stress suite (`holes_stress.rs`), and full driver verification of `du-t3-std` and all 4 `examples/*`.
- **Blessed snapshots (`crates/du-t3-driver/tests/snapshots/*.stderr`)**: 5 locked `.stderr` snapshots catching any regression in pretty `[dtt]` wording or spans.

### Layer 4 — In-Process & Black-Box Stdio LSP / MCP Tests (`--features driver`)
- **`crates/du-t3-driver/tests/mcp.rs`**: drives all 9 MCP tools both in-process over `tokio::io::duplex` and black-box against spawned `cargo-du-t3 mcp` (`TokioChildProcess`).
- **`crates/du-t3-driver/tests/lsp.rs`**: drives `initialize`, `didOpen`/`didChange`/`didSave`/`didClose`, `publishDiagnostics`, `hover`, `inlayHint`, and `codeAction` (missing-arm + `?name` hole quick-fixes) both in-process via `lsp_server::Connection::memory()` and black-box over `Content-Length:` framed stdio against spawned `cargo-du-t3 lsp`.

---

## Standard Five-Check Verification Sequence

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
  cargo test -p du-t3-driver --features driver
```
