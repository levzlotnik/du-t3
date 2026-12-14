# `cargo-du-t3` CLI & Build Wrapper

While `du-t3`'s library crates (`du-t3-core`, `du-t3-macros`, `du-t3-builtins`, `du-t3-std`, `du-t3`) compile on 100% stable Rust, **`cargo-du-t3`** (Linux and macOS) is the unified companion binary that turns `du-t3` into a fast, interactive dependent-type environment.

One single executable handles everything:
1. **Cargo wrapper (`RUSTC_WORKSPACE_WRAPPER`)** — runs proactive DTT verification alongside `rustc` for `check`, `test`, `build`, `clippy`, `doc`, and `run`.
2. **Direct in-process query CLI** — evaluates type-level expressions and surface blocks, checks definitional equality, synthesizes exhaustive match arms, inspects cursor goals, prints original source snippets, and refines named `?name` typed holes.
3. **Project scaffolding & health checks** — `init` and `doctor`.
4. **Protocol servers** — `lsp` (editor integration) and `mcp` (9-tool AI-agent server).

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

### How Zero-Overhead Dispatch Works

When you run `cargo du-t3 check`, `cargo-du-t3` invokes `cargo` with `RUSTC_WORKSPACE_WRAPPER` pointing to itself:
- **Compiler probes** (`-vV`, `--print`), **build scripts**, **proc-macros**, and **crates that do not link `du_t3` or `du_t3_core`** immediately `exec` plain `rustc` with zero driver overhead.
- **Crates that link `du_t3` or `du_t3_core`** run `du_t3_driver::run` directly in-process with `--cfg du_t3_driver`.
- For **`test`** and **`doc`**, `cargo-du-t3` also injects `--cfg du_t3_driver` into `RUSTDOCFLAGS`, so doctests pass seamlessly even when `features = ["require-driver"]` is enabled.

### Example: Plain `cargo check` vs. `cargo du-t3 check`

Suppose you write a non-exhaustive match on `TVec`:

```rust,does_not_compile
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zfn BadLen<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
        use TVec::intro::*;
        match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
            VCons<T, K: TNat::AsTrait, Head: TypeCheck<T>, Tail: TVec::AsTrait<T, N = K>> =>
                TNat::Succ<K>,
        }
    }
}
```

- Under **plain `cargo check`**: `rustc` rejects it soundly with `E0046: not all trait items implemented, missing: VNil` referencing the internal `_match_0::Matcher` impl.
- Under **`cargo du-t3 check`**: Phase 2A preempts the raw trait-solver output before `analysis` even starts and prints a paste-ready arm directly on `BadLen`:

```text
error: [dtt] non-exhaustive match on `TVec` in `BadLen`: missing `VNil`
  --> src/lib.rs:5:9
   |
 5 |     zfn BadLen<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
   |         ^^^^^^
   |
   = help: add the missing arm(s):
               VNil<T> => ...

error: aborting due to 1 previous error
```

---

## 2. Project Setup & Diagnostics (`init` and `doctor`)

### Checking Toolchain Health (`cargo du-t3 doctor`)

Before starting work on a machine or after updating `rustup`, run:

```bash
$ cargo du-t3 doctor
[ok] cargo-du-t3 built against rustc 1.99.1
[ok] active rustc matches 1.99.1
[ok] rustc-dev component present
[ok] rust-src component present
```

If the active toolchain drifts from the compiler `cargo-du-t3` was linked against, or if `rustc-dev`/`rust-src` is missing, `doctor` prints the exact `rustup` command needed to fix it.

### Configuring or Bootstrapping a Crate (`cargo du-t3 init`)

```bash
cargo du-t3 init                         # writes rust-toolchain.toml + adds du-t3 dep
cargo du-t3 init --with-mcp              # also writes .mcp.json pointing at `cargo-du-t3 mcp`
cargo du-t3 init --with-skill            # also installs .agents/skills/du-t3/SKILL.md
cargo du-t3 init --with-mcp --with-skill # full agent-ready setup
```

What `init` touches (and what it intentionally leaves alone):
- Writes **`rust-toolchain.toml`** pinning the matching Rust channel with `components = ["rustc-dev", "rust-src"]` (it does **not** write or overwrite `.cargo/config.toml`).
- Adds `du-t3` to `Cargo.toml` if it is not already listed.
- Creates a starter `src/lib.rs` **only if no `src/lib.rs` exists yet** — existing source files are never modified.
- Only creates `.mcp.json` / `.agents/skills/du-t3/SKILL.md` when you pass `--with-mcp` / `--with-skill`.

---

## 3. Direct In-Process Query Commands

Every query subcommand runs **in-process** through `WorkspaceService` (with isolated dependency caching under `<target>/du-t3-service`), and accepts:
- `--json` — machine-readable structured output
- `-p <package>` / `--package <package>` — select a member in a Cargo workspace
- `--project-dir <dir>` — inspect a project outside the current working directory

### Complete Query Reference

| Command | What It Does |
|---|---|
| `cargo du-t3 check --json` | Runs Phase 2A/2B + full `rustc` `after_analysis` and returns `{ ok, crate_name, diagnostics, rustc_errors }` |
| `cargo du-t3 list [--json]` | Enumerates every `zenum`, `zstruct`, `decl zfn`, `zfn`, and named `?hole` in the crate |
| `cargo du-t3 show-definition <Name> [--json]` | Prints the exact original surface snippet (including leading `///` doc comments and balanced body) |
| `cargo du-t3 eval "<expr or block>" [--import "..."] [--json]` | Evaluates a type-level expression **or** full `du_t3::program!` surface block and reports `{norm} : {ty}` |
| `cargo du-t3 check-eq "<lhs>" "<rhs>" [--import "..."] [--json]` | Decides `IsDefEq<Lhs, Rhs>` and prints both normalized sides |
| `cargo du-t3 suggest-arms <Domain> [--json]` | Prints paste-ready exhaustive `match` arms, ATB index hints, and a full `match` snippet |
| `cargo du-t3 inspect-goal <file:line:col> [--json]` | Reports enclosing `zfn`, return bound, ambient bindings, scrutinee domain, missing arms, and holes at a cursor |
| `cargo du-t3 holes [--hole <name>] [--json]` | Lists every named `?name` hole with its `site`, `context`, `goal.{direct,indirect}`, and `suggestions` |
| `cargo du-t3 fill-hole <hole> "<expr>" [--apply] [--json]` | Speculatively tests a replacement expression (and writes to disk only when `--apply` is passed and it typechecks cleanly) |

---

## 4. Leading Worked CLI Examples

### Example 1 — Listing & Reading Definitions in `examples/registry`

```bash
$ cargo du-t3 list -p du-t3-example-registry
zenum ColKind { Int, Float, Text, Flag }
zenum Row : <S> -> Type { Empty, Cons }
zenum Columns : <S> -> Type { Empty, Cons }
zstruct NullableType { type Ty; const IS_NULLABLE; fn format_value; }
zstruct ColRepr { type Kind; type Nullable; type CellTy; const KIND_TAG; const IS_NULLABLE; fn format_value; }
zstruct ColSpec { type Repr; const NAME; }
zstruct ColLens<S> { type Spec; type Columns; fn get; }
zfn WrapType<T, Nullable>
zfn ColKind::ByteWidth<Self>
zfn ColKind::Repr<Self, Nullable>
zfn RowWidth<S>
zfn NullableCount<S>
zfn Focus<S, Ix>
```

Inspect any item's exact original surface definition without searching files:

```bash
$ cargo du-t3 show-definition ColKind::ByteWidth -p du-t3-example-registry
/// The fixed byte width of a column kind.
zfn ByteWidth<Self>: TNat::AsTrait {
    match Self {
        ColKind::Int => TNat::lit!(8),
        ColKind::Float => TNat::lit!(4),
        ColKind::Text => TNat::lit!(16),
        ColKind::Flag => TNat::lit!(1),
    }
}
```

### Example 2 — Evaluating Plain Expressions AND Full Surface Blocks (`eval`)

`eval` prints `{normalized} : {inferred_type}`:

```bash
# Plain type-level expression (imports accept either `crate::...` or `<crate_name>::...`):
$ cargo du-t3 eval "ColKind::ByteWidth::Call<ColKind::Int>" \
    --import "use du_t3_example_registry::ColKind;" \
    -p du-t3-example-registry
du_t3::std::TNat::lit!(8) : du_t3::std::TNat::AsType
```

You can also pass a full **`du_t3::program!` compute block** (`{ let ...; ... }`, `match ...`, inline `zstruct` literals) directly to `eval`:

```bash
$ cargo du-t3 eval "{ let A: TNat::AsTrait = TNat::lit!(2); TNat::Add::Call<A, TNat::lit!(3)> }"
du_t3::std::TNat::lit!(5) : du_t3::std::TNat::AsType
```

And evaluate a schema measure across the entire `FourColumnSchema`:

```bash
$ cargo du-t3 eval "RowWidth::Call<FourColumnSchema>" \
    --import "use du_t3_example_registry::{RowWidth, FourColumnSchema};" \
    -p du-t3-example-registry
du_t3::std::TNat::lit!(29) : du_t3::std::TNat::AsType
```

### Example 3 — Checking Definitional Equality (`check-eq`)

Verify whether two expressions normalize to the same type before committing them into a `where` clause:

```bash
$ cargo du-t3 check-eq \
    "RowWidth::Call<FourColumnSchema>" \
    "du_t3::std::TNat::lit!(29)" \
    --import "use du_t3_example_registry::{RowWidth, FourColumnSchema};" \
    -p du-t3-example-registry
equal: true
  lhs: du_t3::std::TNat::lit!(29)
  rhs: du_t3::std::TNat::lit!(29)
```

When two expressions disagree, `check-eq` shows both normalized forms side by side:

```bash
$ cargo du-t3 check-eq \
    "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>" \
    "TNat::lit!(6)"
equal: false
  lhs: du_t3::std::TNat::lit!(5)
  rhs: du_t3::std::TNat::lit!(6)
```

### Example 4 — Synthesizing Exhaustive GADT Match Arms (`suggest-arms`)

Never type indexed GADT match boilerplate by hand — ask `suggest-arms`:

```bash
$ cargo du-t3 suggest-arms TVec --json
```

```json
{
  "domain": "du_t3::std::TVec",
  "atb_hints": ["N: du_t3::std::TNat::AsTrait = Scrut::N"],
  "arms": [
    "VNil<T> => ?vnil,",
    "VCons<T, K: du_t3::std::TNat::AsTrait, Head: TypeCheck<T>, Tail: du_t3::std::TVec::AsTrait<T, N = K>> => ?vcons,"
  ],
  "snippet": "match Scrut as du_t3::std::TVec::AsTrait<T, N: du_t3::std::TNat::AsTrait = Scrut::N> {\n    VNil<T> => ?vnil,\n    VCons<T, K: du_t3::std::TNat::AsTrait, Head: TypeCheck<T>, Tail: du_t3::std::TVec::AsTrait<T, N = K>> => ?vcons,\n}"
}
```

Notice how `suggest-arms` even drops ready-to-refine named typed holes (`?vnil`, `?vcons`) into the skeleton so you can immediately continue with `cargo du-t3 holes` and `cargo du-t3 fill-hole`!

### Example 5 — Machine-Readable CI Verification (`check --json`)

In scripts or CI pipelines, `cargo du-t3 check --json` runs both DTT Phase 2A/2B checks **and** `rustc`'s full `after_analysis` pass (capturing even plain Rust `E0308`/`E0311` errors inside `rustc_errors` when `ok` is `false`):

```bash
$ cargo du-t3 check --json -p du-t3-example-tensor
{
  "ok": true,
  "crate_name": "du_t3_example_tensor",
  "diagnostics": []
}
```
