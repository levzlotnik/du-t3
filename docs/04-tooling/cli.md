# `cargo-du-t3` CLI & Build Wrapper

While `du-t3`'s library crates (`du-t3-core`, `du-t3-macros`, `du-t3-builtins`, `du-t3`) compile on 100% stable Rust, **`cargo-du-t3`** (Linux and macOS) is the unified companion binary that turns `du-t3` into a fast, interactive dependent-type environment.

One single executable handles everything:
1. **Cargo wrapper (`RUSTC_WORKSPACE_WRAPPER`)** — runs proactive DTT verification alongside `rustc` for `check`, `test`, `build`, `clippy`, `doc`, and `run`.
2. **Direct in-process query CLI** — evaluates type-level expressions and surface blocks, checks definitional equality, synthesizes exhaustive match arms, inspects cursor goals, prints original source snippets, and refines named `?name` typed holes.
3. **Project scaffolding & health checks** — `init` and `doctor`.
4. **Protocol servers** — `lsp` (editor integration) and `mcp` (13-tool AI-agent server).

`cargo-du-t3 --help` prints the full subcommand map:

```text
cargo-du-t3 0.1.0
Usage: cargo-du-t3 <subcommand> [arguments...]

Cargo commands (run under the du-t3 verification pass):
  check          Run `cargo check` (or `check --json` for structured diagnostics)
  test           Run `cargo test`
  build          Run `cargo build`
  clippy         Run `cargo clippy`
  doc            Run `cargo doc`
  run            Run `cargo run`

Query commands (add `--json` for machine-readable output):
  check --json     Run DTT checks in-process; `--include-holes` shows holes
  list-holes       Paginate named typed holes (`--file`, `--owner`, `--limit`, `--offset`)
  inspect-hole     Deep-dive one hole with goals, suggestions, matchable bindings
  fill-holes       Batch-test hole fills: fill-holes [--fill <hole>=<expr>]... [--apply]
  list-program     Scoped program index (`--file`, `--module`, `--kind`)
  list-domain      Describe a local or stdlib DTT domain in full
  find-by-type     Search functions by `--returns` and/or `--takes` bounds
  show-definition  Print surface definition plus enclosing `use` imports
  suggest-arms     Print paste-ready match arms: suggest-arms <domain>
  inspect-goal     Inspect proof goal at cursor: inspect-goal <file:line:col>
  eval             Evaluate a DTT expression or surface block: eval <expr>
  check-eq         Decide definitional equality: check-eq <lhs> <rhs>
  cargo-verify     Run `cargo check|test|doc` under a deadline (`--mode`)

Project & servers:
  init           Configure an existing crate or bootstrap a new one (`--with-mcp`, `--with-skill`)
  doctor         Check rustc toolchain pin, `rustc-dev`, and `rust-src`
  mcp            Run the stdio MCP server: mcp [--project-dir <dir>]
  lsp            Run the stdio LSP server: lsp [--project-dir <dir>]
```

---

## 1. Everyday Cargo Wrapper Commands

Run your normal Cargo workflows through `cargo du-t3`:

```bash
cargo du-t3 check              # rustc + exhaustiveness, SCT, closed-world, holes, IsDefEq, [dtt] errors
cargo du-t3 check --json       # machine-readable JSON diagnostics + captured rustc errors
cargo du-t3 test               # unit tests, integration tests, and doctests under the driver
cargo du-t3 build              # full build under the driver
cargo du-t3 clippy             # clippy under the driver
cargo du-t3 doc                # rustdoc under the driver
cargo du-t3 run                # build and run binaries under the driver
```

Note the dispatch split: plain `cargo du-t3 check` forwards to the Cargo wrapper (rustc stderr carries the `[dtt]` diagnostics), while `cargo du-t3 check --json` runs the **in-process** `WorkspaceService` check and prints structured JSON.

### How Zero-Overhead Dispatch Works

When you run `cargo du-t3 check`, `cargo-du-t3` invokes `cargo` with `RUSTC_WORKSPACE_WRAPPER` pointing to itself:
- **Compiler probes** (`-vV`, `--print`), **build scripts**, **proc-macros**, and **crates that do not link `du_t3` or `du_t3_core`** immediately `exec` plain `rustc` with zero driver overhead.
- **Crates that link `du_t3` or `du_t3_core`** run `du_t3_driver::run` directly in-process with `--cfg du_t3_driver`.
- For **`test`** and **`doc`**, `cargo-du-t3` also injects `--cfg du_t3_driver` into `RUSTDOCFLAGS`, so doctests pass seamlessly even when `features = ["require-driver"]` is enabled.

### Example: Plain `cargo check` vs. `cargo du-t3 check`

Suppose you write a non-exhaustive match on `TVec` (the `VNil` arm is missing):

```rust,does_not_compile
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zfn BadLen<T: Type, V: TVec::Value<T>>: TNat::Value {
        use TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = V::N> {
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
        }
    }
}
```

- Under **plain `cargo check`**: `rustc` rejects it soundly with `E0046: not all trait items implemented, missing: VNil`, but the span lands on the internal `_match_0::Matcher` impl — noise, not signal.
- Under **`cargo du-t3 check`**: Phase 2A preempts the raw trait-solver output (the driver stops compilation before analysis) and anchors the diagnostic **directly on the `zfn` name**, with a paste-ready arm in the help text:

```text
error: [dtt] non-exhaustive match on `du_t3::std::TVec` in `BadLen`: missing `VNil`
 --> src/lib.rs:7:9
  |
7 |     zfn BadLen<T: Type, V: TVec::Value<T>>: TNat::Value {
  |         ^^^^^^
  |
  = help: add the missing arm(s):
              VNil<T> => ...

error: aborting due to 1 previous error
```

---

## 2. Project Setup & Diagnostics (`init` and `doctor`)

### Checking Toolchain Health (`cargo du-t3 doctor`)

Before starting work on a machine or after updating `rustup`, run `cargo du-t3 doctor` (add `--json` for a structured `DoctorReport`):

```bash
$ cargo du-t3 doctor
cargo-du-t3 0.1.0
  built rustc:   rustc 1.99.1 (58cf8f9c3 2026-10-13)
  active rustc:  rustc 1.99.1 (58cf8f9c3 2026-10-13) (ok)
  sysroot:       /home/you/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu
  rustc-dev:     ok
  rust-src:      ok
```

`doctor` verifies that the active `rustc` matches the exact compiler build `cargo-du-t3` was linked against (`(ok)` vs `(MISMATCH)`) and that `rustc-dev` (`librustc_driver`) and `rust-src` are present in the sysroot. When something is wrong it prints an `Issues:` list with the exact remediation (e.g. `run \`rustup component add rustc-dev\``), and the Cargo wrapper's fast preflight refuses to forward commands on a provable mismatch with a `toolchain mismatch:` hint pointing at `rust-toolchain.toml`.

### Configuring or Bootstrapping a Crate (`cargo du-t3 init`)

```bash
cargo du-t3 init                         # writes rust-toolchain.toml + adds du-t3 dep
cargo du-t3 init --with-mcp              # also writes .mcp.json pointing at `cargo du-t3 mcp`
cargo du-t3 init --with-skill            # also installs .agents/skills/du-t3/SKILL.md
cargo du-t3 init --with-mcp --with-skill # full agent-ready setup
cargo du-t3 init my-app --name my-app --du-t3-path /path/to/du-t3 --force
```

What `init` touches (and what it intentionally leaves alone):
- Writes **`rust-toolchain.toml`** pinning channel `1.99.1` with `components = ["rustc-dev", "rust-src", "rust-analyzer"]` (it does **not** write or overwrite `.cargo/config.toml`).
- When **bootstrapping** (no `Cargo.toml` yet): renders a starter `Cargo.toml` (edition 2024) with the dependency line `du-t3 = { version = "0.1.0", features = ["require-driver"] }` (or `path = "..."` with `--du-t3-path`), plus a starter `src/lib.rs` exercising `zfn Double<N>` + `IsDefEq` that compiles and tests cleanly.
- When **configuring an existing crate**: inserts the `du-t3` dependency into `[dependencies]` only if not already listed (`(added du-t3)` / `(du-t3 already present)`) and never touches existing source files.
- Existing files are skipped unless you pass `--force`.
- Only creates `.mcp.json` / `.agents/skills/du-t3/SKILL.md` when you pass `--with-mcp` / `--with-skill`. The generated `.mcp.json` is:

```json
{
  "mcpServers": {
    "du_t3_mcp": {
      "command": "cargo",
      "args": ["du-t3", "mcp", "--project-dir", "."]
    }
  }
}
```

It finishes by printing the next steps (`cd <dir>` when a target directory was given, then `cargo du-t3 test`).

---

## 3. Direct In-Process Query Commands

Every query subcommand runs **in-process** through `WorkspaceService` (with isolated dependency caching under `<target>/du-t3-service`), and accepts:
- `--json` — machine-readable structured output
- `-p <package>` / `--package <package>` — select a member in a Cargo workspace
- `--project-dir <dir>` — inspect a project outside the current working directory

### Complete Query Reference

| Command | What It Does |
|---|---|
| `cargo du-t3 check --json [--include-holes]` | Runs Phase 2A/2B + full `rustc` `after_analysis` and returns `{ ok, crate_name, diagnostics, holes_summary, rustc_errors }`; typed-hole diagnostics are hidden unless `--include-holes` |
| `cargo du-t3 list-holes [--file <f>] [--owner <fn>] [--limit N] [--offset N] [--json]` | Paginates a compact index of named `?name` holes (key, file/line, expected goal, in-scope count) |
| `cargo du-t3 inspect-hole <hole> [--max-functions N] [--json]` | Deep-dives one hole with its `site`, `context`, `goal.{direct,indirect}`, `suggestions`, and paste-ready `matchable_bindings` |
| `cargo du-t3 fill-holes --fill <hole>=<expr> ... [--apply] [--json]` | Batch-tests hole fills in one compiler pass (positional `<hole> <expr>` pairs or `hole=expr` specs also work) and writes atomically only when every fill typechecks and `--apply` is passed |
| `cargo du-t3 list-program [--file <f>] [--module <m>] [--kind <k>] [--json]` | Returns a scoped, grouped program index (counts, modules, items) across `zenum`, `zstruct`, `decl zfn`, `zfn`, and holes |
| `cargo du-t3 list-domain <Domain> [--json]` | Describes any local or stdlib DTT domain in full: constructors, arm skeletons, items/defaults, Pi signature, attached `zfn`s, macros, and attachments |
| `cargo du-t3 find-by-type [--returns <text>] [--takes <text>] [--file <f>] [--limit N] [--json]` | Searches DTT functions and constructors by return and/or argument bounds |
| `cargo du-t3 show-definition <Name> [--json]` | Prints the exact original surface snippet (including leading `///` doc comments and balanced body) plus enclosing `use` imports |
| `cargo du-t3 eval "<expr or block>" [--import "..."]... [--json]` | Evaluates a type-level expression **or** full `du_t3::program!` surface block (unfolding `zstruct` carriers) and reports `{norm} : {ty}` |
| `cargo du-t3 check-eq "<lhs>" "<rhs>" [--import "..."]... [--json]` | Decides `IsDefEq<Lhs, Rhs>` and prints both normalized sides |
| `cargo du-t3 suggest-arms <Domain> [--json]` | Prints a paste-ready exhaustive `match` snippet with index names and a scrutinee ascription hint |
| `cargo du-t3 inspect-goal <file:line:col> [--json]` | Reports enclosing `zfn`, return bound, ambient bindings, scrutinee domain, missing arms, and holes at a cursor |
| `cargo du-t3 cargo-verify --mode check\|test\|doc [--filter <f>] [--timeout-secs N]` | Runs the full Cargo pipeline under a deadline (`cargo check`, `cargo test`, or `cargo doc --no-deps`) and reports captured tails |

---

## 4. Leading Worked CLI Examples

### Example 1 — Listing & Reading Definitions in `examples/registry`

```bash
$ cargo du-t3 list-program -p du-t3-example-registry
crate: du_t3_example_registry
counts: 13 zenum, 8 zstruct, 1 decl zfn, 11 zfn, 0 hole(s)
modules (4):
  du_t3::std [10 zenum, 0 zstruct, 1 decl zfn, 0 zfn, 0 hole(s)]
  kind [1 zenum, 0 zstruct, 0 decl zfn, 2 zfn, 0 hole(s)]
  ...
items (33):
  [zenum] du_t3::std::TVec
  [zstruct] schema::ColSpec
  [zfn] kind::ColKind::ByteWidth -> du_t3::std::TNat::Value
  ...
  [zfn] schema::RowWidth -> du_t3::std::TNat::Value
```

Use `list-domain <Dom>` for full domain details, `find-by-type --returns ... --takes ...` to search reusable functions, and `--file` / `--module` / `--kind` to scope `list-program` on large crates.

Inspect any item's exact original surface definition without searching files:

```bash
$ cargo du-t3 show-definition ColKind::ByteWidth -p du-t3-example-registry
zfn `kind::ColKind::ByteWidth` (/path/to/examples/registry/src/kind.rs:81-89):
        /// The fixed byte width of a column kind.
        zfn ByteWidth<Self>: TNat::Value {
            match Self {
                ColKind::Int => TNat::lit!(8),
                ColKind::Float => TNat::lit!(4),
                ColKind::Text => TNat::lit!(16),
                ColKind::Flag => TNat::lit!(1),
            }
        }
```

### Example 2 — Evaluating Plain Expressions AND Full Surface Blocks (`eval`)

`eval` prints `{normalized} : {inferred_type}`. Calls are **direct** — no `::Call` suffix:

```bash
# Plain type-level expression (imports accept either `crate::...` or `<crate_name>::...`):
$ cargo du-t3 eval "ColKind::ByteWidth<ColKind::Int>" \
    --import "use du_t3_example_registry::ColKind;" \
    -p du-t3-example-registry
du_t3::std::TNat::lit!(8) : du_t3::std::TNat::AsType
```

You can also pass a full **`du_t3::program!` compute block** (`{ let ...; ... }`, `match ...`, inline `zstruct` literals) directly to `eval`:

```bash
$ cargo du-t3 eval "{ let A: TNat::Value = TNat::lit!(2); TNat::Add<A, TNat::lit!(3)> }" \
    --import "use du_t3::std::TNat;"
du_t3::std::TNat::lit!(5) : du_t3::std::TNat::AsType
```

And evaluate a schema measure across the entire `FourColumnSchema`:

```bash
$ cargo du-t3 eval "RowWidth<FourColumnSchema>" \
    --import "use du_t3_example_registry::{RowWidth, FourColumnSchema};" \
    -p du-t3-example-registry
du_t3::std::TNat::lit!(29) : du_t3::std::TNat::AsType
```

### Example 3 — Checking Definitional Equality (`check-eq`)

Verify whether two expressions normalize to the same type before committing them into a `where` clause:

```bash
$ cargo du-t3 check-eq \
    "RowWidth<FourColumnSchema>" \
    "du_t3::std::TNat::lit!(29)" \
    --import "use du_t3_example_registry::{RowWidth, FourColumnSchema};" \
    -p du-t3-example-registry
equal (du_t3::std::TNat::lit!(29))
```

When two expressions disagree, `check-eq` shows both normalized forms side by side (and exits non-zero):

```bash
$ cargo du-t3 check-eq \
    "TNat::Add<TNat::lit!(2), TNat::lit!(3)>" \
    "TNat::lit!(6)" \
    --import "use du_t3::std::TNat;"
not equal:
  lhs: du_t3::std::TNat::lit!(5)
  rhs: du_t3::std::TNat::lit!(6)
```

### Example 4 — Synthesizing Exhaustive GADT Match Arms (`suggest-arms`)

Never type indexed GADT match boilerplate by hand — ask `suggest-arms`. Without `--json` it prints the complete `match` snippet; with `--json` you also get the domain, index parameter names, and the scrutinee ascription hint:

```bash
$ cargo du-t3 suggest-arms TVec --json -p du-t3-example-registry
```

```json
{
  "domain": "du_t3::std::TVec",
  "indices": [
    "N"
  ],
  "scrutinee_hint": "du_t3::std::TVec::Value<..., N = ...>",
  "arms": [
    "VNil<T> => ...",
    "VCons<T, Head: du_t3::OfType<T>, Tail: du_t3::std::TVec::Value<T>> => ..."
  ],
  "snippet": "match <scrutinee> as du_t3::std::TVec::Value<..., N = ...> {\n    VNil<T> => ...,\n    VCons<T, Head: du_t3::OfType<T>, Tail: du_t3::std::TVec::Value<T>> => ...,\n}"
}
```

Paste the `snippet` into your `zfn`, fill the `...` bodies (or drop `?name` typed holes in them and continue with `cargo du-t3 list-holes` / `cargo du-t3 inspect-hole` / `cargo du-t3 fill-holes` — see [Typed-Hole Driven Development](typed-holes.md)).

### Example 5 — Machine-Readable CI Verification (`check --json`)

In scripts or CI pipelines, `cargo du-t3 check --json` runs both DTT Phase 2A/2B checks **and** `rustc`'s full `after_analysis` pass. Clean crates print an empty `diagnostics` array; unclassified plain Rust errors (e.g. `E0308`/`E0311`) additionally appear under `rustc_errors` when `ok` is `false`:

```bash
$ cargo du-t3 check --json -p du-t3-example-tensor
{
  "ok": true,
  "crate_name": "du_t3_example_tensor",
  "diagnostics": []
}
```