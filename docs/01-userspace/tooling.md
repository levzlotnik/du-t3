# Tooling: `cargo-du-t3`, Typed Holes, LSP & MCP

While `du-t3`'s library crates are 100% stable Rust, **`cargo-du-t3`** (Linux / macOS) is the unified companion binary that turns `du-t3` into an interactive dependent-type environment for both humans and AI coding agents.

---

## 1. Cargo Build & Verification Commands

`cargo-du-t3` self-dispatches as `RUSTC_WORKSPACE_WRAPPER`, passing non-`du-t3` crates directly to plain `rustc` and running the full DTT Phase 1 / 2A / 2B / 3 verifier on crates that link `du-t3` (including doctests via `RUSTDOCFLAGS="--cfg du_t3_driver"`):

```bash
cargo du-t3 check          # rustc + exhaustiveness, SCT, closed-world, holes, IsDefEq, [dtt] errors
cargo du-t3 check --json   # structured machine-readable JSON diagnostics
cargo du-t3 test           # unit, integration, and doctests under the driver
cargo du-t3 build          # full build under the driver
cargo du-t3 clippy         # clippy under the driver
cargo du-t3 doc            # rustdoc under the driver
cargo du-t3 run            # run binaries under the driver
```

Check your toolchain pin (`rustc 1.99.1`, `rustc-dev`, `rust-src`) at any time:

```bash
cargo du-t3 doctor
```

Configure an existing crate or bootstrap a new one idempotently:

```bash
cargo du-t3 init                        # ensures du-t3 dep, setup!(), and .cargo/config.toml
cargo du-t3 init --with-mcp             # also writes .mcp.json pointing at `cargo-du-t3 mcp`
cargo du-t3 init --with-skill           # also installs .agents/skills/du-t3/SKILL.md
```

---

## 2. Named Typed Holes (`?name`) & Iterative Refinement

Whenever you are writing a nontrivial `zfn`, `match`, compute block, or `zstruct` literal, drop named typed holes (`?base`, `?lhs`, `?tag`, …) anywhere a type-level expression is expected:

```rust
du_t3::program! {
    zfn Step<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::AsTrait> => TNat::Add::Call<?lhs, B>,
        }
    }
}
```

### Rules for Hole Names
- Anonymous `?` and Rust keywords (`?type`, `?match`, …) are rejected with a spanned `compile_error!`.
- Hole names must be unique within a single `zfn` (`?x` and `?r#x` count as the same name), and may be reused freely across different `zfn`s.
- Holes work in 7 syntactic sites: `zfn_body`, `match_arm`, `match_scrutinee`, `let_rhs`, `block_tail`, `struct_field`, and `struct_type_arg`.

### Inspecting Holes (`cargo du-t3 holes`)

```bash
cargo du-t3 holes --json
cargo du-t3 holes --hole Step::lhs --json
```

Each hole reports:
- **`site`**: structural role and pretty-printed enclosing expression (e.g. `TNat::Add::Call<?lhs, B>`).
- **`context`**: every in-scope type/lifetime binding in declaration order with its maximal bounds (`P: TNat::AsTrait`, `B: TNat::AsTrait`, …).
- **`goal.direct`**: maximal required trait/ATB obligations directly on `?name` (reduced via rustc's own trait solver).
- **`goal.indirect`**: residual super-expression obligations (e.g. `(): TNat::Add::CanCall<?lhs, B>`).
- **`suggestions`**: solver-validated `in_scope` bindings, GADT-filtered `constructors` (including `zstruct` skeletons & attached Pi terms), and compatible `functions`.

### Speculatively Testing & Applying Fills (`cargo du-t3 fill-hole`)

`fill-hole` splices your candidate expression into an in-memory overlay, re-runs the full verifier, and reports `typechecks`, `crate_ok`, non-hole `errors`, and `remaining_holes` — supporting **progressive refinement** with new sub-holes:

```bash
# Dry-run progressive refinement: introduces new sub-hole `?rest` and infers its goal!
cargo du-t3 fill-hole Step::lhs "TNat::Succ<?rest>" --json

# Apply to disk ONLY if the fill introduces zero non-hole errors:
cargo du-t3 fill-hole Step::lhs "P" --apply
```

### Worked Interactive Session (Start to Finish)

Suppose `src/lib.rs` contains an unfinished function with a named typed hole `?inner`:

```rust
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum Mode { Fast, Safe }

    zfn Todo<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Succ<?inner>
    }
}
```

**1. Check the crate (`cargo du-t3 check`):**[^hole-naming]

```text
error: [dtt] typed hole `?inner` in `Todo` expects `du_t3::du_t3_std::TNat::AsTrait`
 --> src/lib.rs:8:20
  |
8 |         TNat::Succ<?inner>
  |                    ^^^^^^
  |
  = note: in scope: `N: du_t3::du_t3_std::TNat::AsTrait`
  = note: matching in scope: N
  = help: replace `?inner` with a DTT term satisfying `du_t3::du_t3_std::TNat::AsTrait`

error: aborting due to 1 previous error
```

**2. Try an ill-typed fill with `--apply` (safely rejected — disk stays untouched!):**

```bash
$ cargo du-t3 fill-hole inner "Mode::Safe" --apply
[dtt] fill `Todo::inner` -> `Mode::Safe` failed typechecking (1 error(s)):
  - [dtt] ... expected `TNat::AsTrait`, found `Mode::AsType`
# exit status 1; `src/lib.rs` still contains `?inner`!
```

**3. Progressively refine with a sub-hole (dry-run):**

```bash
$ cargo du-t3 fill-hole inner "TNat::Succ<?rest>"
dry-run ok: filled `Todo::inner` with `TNat::Succ<?rest>` (1 remaining hole(s))
  - ?rest (Todo::rest): du_t3::du_t3_std::TNat::AsTrait
```

**4. Apply a verified fill to disk:**

```bash
$ cargo du-t3 fill-hole Todo::inner "N" --apply
applied: filled `Todo::inner` with `N` (0 remaining hole(s))

$ cargo du-t3 check
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.35s
```

**5. Evaluate an ad-hoc expression or full surface block without editing source files:**

```bash
$ cargo du-t3 eval "{ let A: TNat::AsTrait = TNat::lit!(2); TNat::Add::Call<A, TNat::lit!(3)> }"
normalized: du_t3::std::TNat::lit!(5)
type:       du_t3::std::TNat::AsType
```

---

## 3. Direct CLI Query Commands

Every query command runs in-process via `WorkspaceService` and supports `--json`, `-p <package>`, and `--project-dir <dir>`:

| Command | Purpose |
|---|---|
| `cargo du-t3 list [--json]` | List all `zenum`, `zstruct`, `decl zfn`, `zfn`, and named holes |
| `cargo du-t3 show-definition <Name> [--json]` | Print the original surface source snippet (with leading doc comments) |
| `cargo du-t3 eval "<expr or block>" [--json]` | Evaluate a type-level expression **or** full `du_t3::program!` surface block (`{ let ...; match ... }`, inline `zstruct`s) and infer its type |
| `cargo du-t3 check-eq "<lhs>" "<rhs>" [--json]` | Decide `IsDefEq<Lhs, Rhs>` and display both normalized sides |
| `cargo du-t3 suggest-arms <Domain> [--json]` | Generate paste-ready exhaustive `match` arms + ATB index hints |
| `cargo du-t3 inspect-goal <file:line:col> [--json]` | Inspect ambient bindings and return goal at a source cursor |
| `cargo du-t3 holes [--hole <name>] [--json]` | Inspect named `?name` typed holes |
| `cargo du-t3 fill-hole <hole> "<expr>" [--apply] [--json]` | Speculatively test and optionally apply a hole fill |

---

## 4. LSP Server (`cargo du-t3 lsp`)

Point any LSP-capable editor (Neovim, Helix, VS Code, Zed) at `cargo-du-t3 lsp` (stdio `Content-Length:` JSON-RPC with full UTF-16 column conversion):

- **Live diagnostics (`textDocument/publishDiagnostics`)** on unsaved buffers (`didOpen`/`didChange`/`didSave`/`didClose`)
- **Rich hover (`textDocument/hover`)** on `zfn`s, matches, and `?name` holes (showing inferred type, site, local context, and matching candidates)
- **Inlay hints (`textDocument/inlayHint`)** showing normalized return types and bindings
- **Quick-fix code actions (`textDocument/codeAction`)** for missing match arms (`suggest_arms`) **and** one-click `?name` hole fills (`Fill ?inner with 'N'`, constructors, and matching functions)

---

## 5. MCP Server (`cargo du-t3 mcp`)

For AI coding agents (Claude Code, OpenCode, Cursor, etc.), `cargo-du-t3 mcp --project-dir .` runs an in-process `rmcp` v3 stdio MCP server exposing **9 tools**:

1. `list_program` — enumerate `zenum`, `zstruct`, `decl zfn`, `zfn`, and holes
2. `check_crate` — run Phase 2A/2B verification and return structured `DttDiagnostic`s
3. `eval` — evaluate plain DTT expressions or full `du_t3::program!` blocks
4. `check_eq` — decide `IsDefEq` between two expressions
5. `suggest_arms` — synthesize paste-ready `match` arms for a domain
6. `inspect_goal` — inspect bindings, goal, and holes at a `file:line:col` cursor
7. `du_t3_holes` — return the complete `fn::hole` → `HoleInfoView` dictionary
8. `show_definition` — extract original surface source for any local item or hole
9. `fill_hole` — speculatively test (and optionally `apply: true`) a hole fill

[^hole-naming]: Writing anonymous `?` or a Rust keyword like `?type` is rejected immediately during `du_t3::program!` macro expansion (`anonymous '?' holes are not supported; name the hole as '?name'` and `hole name '?type' is a Rust keyword and cannot be used as a hole name`).
