# `cargo-du-t3` CLI & Build Wrapper

While `du-t3`'s library crates compile on 100% stable Rust, **`cargo-du-t3`** (Linux and macOS) is the optional companion binary that adds readable `[dtt]` diagnostics, termination checking, interactive queries, and editor integration on top of `rustc`.

One executable covers four jobs:
1. **Cargo wrapper (`RUSTC_WORKSPACE_WRAPPER`)**: runs extra checks alongside `rustc` for `check`, `test`, `build`, `clippy`, `doc`, and `run`.
2. **Direct query CLI**: evaluates type-level expressions and compute blocks, checks definitional equality, generates exhaustive match arms, inspects cursor goals, prints original definitions, and refines named `?name` typed holes.
3. **Project setup & diagnostics**: `init` and `doctor`.
4. **Editor & tool servers**: `lsp` for editors (Neovim, Helix, etc.), plus an optional `mcp` server.

`cargo-du-t3 --help` prints the full subcommand list:

```text
cargo-du-t3 0.1.1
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
  analysis         Export `macro.json`, `expanded.rs`, `abi.json`, `dtt.json`
  cargo-verify     Run `cargo check|test|doc` under a deadline (`--mode`)

Project & servers:
  init           Configure an existing crate or bootstrap a new one (`--with-mcp`, `--with-skill`)
  doctor         Check rustc toolchain pin, `rustc-dev`, and `rust-src`
  mcp            Run the stdio MCP server: mcp [--project-dir <dir>]
  lsp            Run the stdio LSP server: lsp [--project-dir <dir>]
```

---

## 1. Everyday Cargo Wrapper Commands

Run your usual Cargo commands through `cargo du-t3`:

```bash
cargo du-t3 check              # rustc + exhaustiveness, termination, holes, IsDefEq, [dtt] errors
cargo du-t3 check --json       # machine-readable JSON diagnostics + captured rustc errors
cargo du-t3 test               # unit tests, integration tests, and doctests under the driver
cargo du-t3 build              # full build under the driver
cargo du-t3 clippy             # clippy under the driver
cargo du-t3 doc                # rustdoc under the driver
cargo du-t3 run                # build and run binaries under the driver
```

Note the difference between `cargo du-t3 check` and `cargo du-t3 check --json`: plain `check` runs through the Cargo wrapper (printing `[dtt]` diagnostics on stderr), while `check --json` runs the in-process service and emits structured JSON.

### How Zero-Overhead Dispatch Works

When you run `cargo du-t3 check`, `cargo-du-t3` launches `cargo` with `RUSTC_WORKSPACE_WRAPPER` pointing to itself (see [Driver & Interactive Tooling](../05-internals/driver.md) for the internals):
- **Compiler probes** (`-vV`, `--print`), **build scripts**, **proc-macros**, and **crates that do not depend on `du_t3`** immediately `exec` plain `rustc` with no extra overhead.
- **Crates that link `du_t3` or `du_t3_core`** run the `du-t3` verification pass in-process with `--cfg du_t3_driver`.
- For **`test`** and **`doc`**, `cargo-du-t3` also adds `--cfg du_t3_driver` to `RUSTDOCFLAGS`, so doctests work cleanly even when `features = ["require-driver"]` is enabled.

### Example: Plain `cargo check` vs. `cargo du-t3 check`

Suppose you write a non-exhaustive match on `TVec` (forgetting the `VNil` arm). Under **plain `cargo check`**, `rustc` reports `E0046` on the `match` boilerplate. Under **`cargo du-t3 check`**, the driver anchors the `[dtt]` diagnostic directly on the `zfn` name and suggests the missing arm:

<div class="dtt-flow" data-preset="why" data-titles="Broken / Fixed|cargo du-t3 / cargo check" data-legend="1:Function name|2:Match missing VNil|3:Suggested fix">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Length of a vector, forgetting `VNil`.
    zfn /*[1*/BadLen/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
        use TVec::intro::*;
        /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {
            VCons<T, Head: OfType<T>,
                  Tail: TVec::Value<T>> => TNat::Zero,
        }/*]*/
    }
}
```

```rust,pane-surface,alt
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Length of a vector, covering both arms.
    zfn /*[1*/Len/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
        use TVec::intro::*;
        /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {
            /*[3*/VNil<T> => TNat::Zero,/*]*/
            VCons<T, Head: OfType<T>,
                  Tail: TVec::Value<T>> => TNat::Zero,
        }/*]*/
    }
}
```

```text,pane-dtt
error: [dtt] non-exhaustive match on `du_t3::std::TVec` in `/*[1*/BadLen/*]*/`: missing `VNil`
 --> src/lib.rs:6:9
  |
6 |     zfn /*[1*/BadLen/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
  |         ^^^^^^
  |
  = help: add the missing arm(s):
              /*[3*/du_t3::std::TVec::VNil<T> => .../*]*/

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error[E0046]: not all trait items implemented, missing: `VNil`
 --> src/lib.rs:8:9
  |
8 |         /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {/*]*/
  |         ^^^^^ missing `VNil` in implementation
  |
  = help: implement the missing item: `type VNil = /* Type */;`

For more information about this error, try `rustc --explain E0046`.
error: could not compile `why` (lib) due to 1 previous error
```

</div>

---

## 2. Project Setup & Diagnostics (`init` and `doctor`)

### Checking Toolchain Health (`cargo du-t3 doctor`)

Run `cargo du-t3 doctor` (or `cargo du-t3 doctor --json`) to verify that `cargo-du-t3` can find its pinned `1.99.1` sysroot along with `rustc-dev` and `rust-src`:

```bash
$ cargo du-t3 doctor
cargo-du-t3 0.1.1
  built rustc:   rustc 1.99.1 (58cf8f9c3 2026-10-13)
  active rustc:  rustc 1.99.1 (58cf8f9c3 2026-10-13) (matches)
  sysroot:       /home/you/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu
  rustc-dev:     ok
  rust-src:      ok
```

If your active project uses a newer `rustc`, `doctor` prints `(decoupled — uses built sysroot)` and still succeeds. Because `cargo du-t3` pins `RUSTC`/`RUSTDOC` to its own built sysroot automatically (and isolates build artifacts under `target/du-t3` when the toolchains differ), your project never needs a `rust-toolchain.toml`.

### Configuring or Bootstrapping a Crate (`cargo du-t3 init`)

```bash
cargo du-t3 init                         # adds du-t3 dep (or bootstraps a new crate)
cargo du-t3 init --with-mcp              # also writes .mcp.json pointing at `cargo du-t3 mcp`
cargo du-t3 init --with-skill            # also installs .agents/skills/du-t3/SKILL.md
cargo du-t3 init --with-mcp --with-skill # optional: add MCP config and syntax reference
cargo du-t3 init my-app --name my-app --du-t3-path /path/to/du-t3 --force
```

What `init` changes (and leaves untouched):
- Never creates `rust-toolchain.toml` or modifies `.cargo/config.toml`; your crate stays on any stable Rust `>= 1.99.1`.
- In an empty directory, creates a starter `Cargo.toml` (edition 2024, `du-t3 = "0.1"` or `--du-t3-path`) and a starter `src/lib.rs` with `zfn Double<N>` + `assert_defeq` that passes both `cargo test` and `cargo du-t3 test`.
- In an existing crate, adds `du-t3` to `[dependencies]` if missing and leaves existing source files alone.
- Skips existing files unless `--force` is passed.
- Writes `.mcp.json` and `.agents/skills/du-t3/SKILL.md` only when `--with-mcp` / `--with-skill` is requested:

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

---

## 3. Direct In-Process Query Commands

All query subcommands run in-process against your crate (caching dependencies under `<target>/du-t3-service`) and support:
- `--json` — structured JSON output
- `-p <package>` / `--package <package>` — target a specific workspace member
- `--project-dir <dir>` — query a project outside the current directory

### Complete Query Reference

| Command | What It Does |
|---|---|
| `cargo du-t3 check --json [--include-holes]` | Runs `du-t3` checks and full `rustc` analysis, returning `{ ok, crate_name, diagnostics, holes_summary, rustc_errors }`; typed-hole diagnostics are hidden unless `--include-holes` is passed |
| `cargo du-t3 list-holes [--file <f>] [--owner <fn>] [--limit N] [--offset N] [--json]` | Paginates a compact index of named `?name` holes (key, file/line, expected goal, in-scope count) |
| `cargo du-t3 inspect-hole <hole> [--max-functions N] [--json]` | Inspects one hole in detail: `site`, `context`, `goal.{direct,indirect}`, `suggestions`, and paste-ready `matchable_bindings` |
| `cargo du-t3 fill-holes --fill <hole>=<expr> ... [--apply] [--json]` | Tests one or more hole fills in a single pass (positional `<hole> <expr>` pairs or `hole=expr` specs also work) and writes atomically only when every fill typechecks and `--apply` is passed |
| `cargo du-t3 list-program [--file <f>] [--module <m>] [--kind <k>] [--json]` | Lists `zenum`, `zstruct`, `decl zfn`, `zfn`, and holes grouped by module |
| `cargo du-t3 list-domain <Domain> [--json]` | Describes a local or stdlib domain: constructors, arm skeletons, fields/defaults, Pi signature, attached `zfn`s, and macros |
| `cargo du-t3 find-by-type [--returns <text>] [--takes <text>] [--file <f>] [--limit N] [--json]` | Searches functions and constructors by return and/or argument bounds |
| `cargo du-t3 show-definition <Name> [--json]` | Prints the original source definition (including `///` doc comments) plus enclosing `use` imports |
| `cargo du-t3 eval "<expr or block>" [--import "..."]... [--json]` | Evaluates a type-level expression **or** full `du_t3::program!` block (unfolding `zstruct` values) and prints `{norm} : {ty}` |
| `cargo du-t3 check-eq "<lhs>" "<rhs>" [--import "..."]... [--json]` | Decides `IsDefEq<Lhs, Rhs>` and prints both normalized sides |
| `cargo du-t3 suggest-arms <Domain> [--json]` | Prints a paste-ready exhaustive `match` snippet with index names and scrutinee ascription |
| `cargo du-t3 inspect-goal <file:line:col> [--json]` | Reports the enclosing `zfn`, return bound, bindings in scope, scrutinee domain, missing arms, and holes at a cursor |
| `cargo du-t3 cargo-verify --mode check\|test\|doc [--filter <f>] [--timeout-secs N]` | Runs `cargo check`, `cargo test`, or `cargo doc --no-deps` with a timeout and returns captured output tails |

---

## 4. Worked CLI Examples

### Example 1: Listing & Reading Definitions in `examples/registry`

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

Use `list-domain <Dom>` for full domain details, `find-by-type --returns ... --takes ...` to search reusable functions, and `--file` / `--module` / `--kind` to filter `list-program` on larger crates.

Inspect any item's original source definition without hunting through files:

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

### Example 2: Evaluating Plain Expressions and Full Surface Blocks (`eval`)

`eval` prints `{normalized} : {inferred_type}`:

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

### Example 3: Checking Definitional Equality (`check-eq`)

Verify whether two expressions normalize to the same type before committing them into a `where` clause:

```bash
$ cargo du-t3 check-eq \
    "RowWidth<FourColumnSchema>" \
    "du_t3::std::TNat::lit!(29)" \
    --import "use du_t3_example_registry::{RowWidth, FourColumnSchema};" \
    -p du-t3-example-registry
equal (du_t3::std::TNat::lit!(29))
```

When two expressions disagree, `check-eq` prints both normalized sides and exits non-zero:

```bash
$ cargo du-t3 check-eq \
    "TNat::Add<TNat::lit!(2), TNat::lit!(3)>" \
    "TNat::lit!(6)" \
    --import "use du_t3::std::TNat;"
not equal:
  lhs: du_t3::std::TNat::lit!(5)
  rhs: du_t3::std::TNat::lit!(6)
```

### Example 4: Synthesizing Exhaustive GADT Match Arms (`suggest-arms`)

Instead of typing indexed GADT match boilerplate by hand, ask `suggest-arms`. Without `--json` it prints the complete `match` snippet; with `--json` it also returns the domain, index parameter names, and scrutinee ascription hint:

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

Paste the `snippet` into your `zfn`, fill the `...` bodies (or drop `?name` typed holes in them and continue with `list-holes` / `inspect-hole` / `fill-holes`; see [Typed-Hole Driven Development](typed-holes.md)).

### Example 5: Machine-Readable CI Verification (`check --json`)

In scripts or CI pipelines, `cargo du-t3 check --json` runs both `du-t3`'s checks and full `rustc` analysis. Clean crates print an empty `diagnostics` array; any plain Rust errors (such as `E0308` or `E0311`) appear under `rustc_errors` when `ok` is `false`:

```bash
$ cargo du-t3 check --json -p du-t3-example-tensor
{
  "ok": true,
  "crate_name": "du_t3_example_tensor",
  "diagnostics": []
}
```

---

## 4. Pipeline Analysis (`cargo du-t3 analysis`)

Export structured artifacts for every layer of the `du-t3` compiler pipeline:

- `macro` → `macro.json` (lossless `MacroIR` reflected from `Dtt::MacroIrMeta`)
- `expanded` → `expanded.rs` (cleaned `rustc -Zunpretty=expanded` output)
- `abi` → `abi.json` (raw trait-level `ABI` database: `ExprKind` trees, `Gate`s, `InferType` impls, `abi_errors`)
- `dtt` → `dtt.json` (reconstructed semantic `DttIR`)

```bash
# Export all four stages for a crate
cargo du-t3 analysis --stage macro --stage expanded --stage abi --stage dtt \
  --out-dir target/analysis/ --project-dir examples/bytecode

# Inspect an inline du_t3::program! snippet (reuses the workspace's du-t3 externs)
cargo du-t3 analysis --stage macro --stage expanded --stage abi --stage dtt \
  --code 'zenum Switch { On, Off }' --out-dir target/analysis-inline/

# Read the snippet from a file or stdin
cargo du-t3 analysis --stage dtt --code-file snippet.rs --out-dir target/analysis-inline/
cargo du-t3 analysis --stage dtt --stdin -o dtt.json < snippet.rs
```

The mdBook preprocessor in `tools/mdbook_analysis.py` calls this command automatically for `<div class="dtt-flow" data-analyze>` blocks (see [Doc Panes Gallery](../appendix/doc-panes.md)).
