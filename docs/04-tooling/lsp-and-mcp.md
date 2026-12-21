# Editor LSP & AI-Agent MCP Workflow

Because `WorkspaceService` runs the entire `du-t3` analysis pass **in-process** over in-memory file overlays (`FileLoader`), both human editors (**LSP**) and AI coding agents (**MCP**) get fast, structured access to the exact same `Program<'tcx>` IR, `HoleInfoView`, and `IsDefEq` evaluator — with zero subprocess scraping and zero temporary files.

---

## 1. Editor Integration via LSP (`cargo du-t3 lsp`)

`cargo-du-t3 lsp` speaks standard LSP (`Content-Length:` framed JSON-RPC over stdio) with full **UTF-16 ↔ char column conversion**, so non-BMP Unicode characters in docstrings or strings never drift hover or diagnostic columns.

### Supported LSP Features

| LSP Request / Notification | What `cargo-du-t3 lsp` Provides |
|---|---|
| `textDocument/didOpen`, `didChange`, `didSave`, `didClose` | Updates live in-memory `FileLoader` overlays — diagnostics refresh even on **unsaved editor buffers** |
| `textDocument/publishDiagnostics` | Live `[dtt]` diagnostics (exhaustiveness, ATBs, SCT cycles, `let`/return mismatches, `IsDefEq` diffs, named `?name` holes) |
| `textDocument/hover` | Rich Markdown hover on `zenum`, `zstruct`, `decl zfn`, `zfn`, `match`, and **`?name` typed holes** (displaying site, local context, `goal.direct`/`indirect`, and solver-validated candidates) |
| `textDocument/inlayHint` | Inline normalized return types and computed `let` / expression bindings |
| `textDocument/codeAction` | **One-click quick-fixes** for: (1) inserting missing `match` arms from `suggest_arms`, and (2) filling `?name` typed holes (prioritizing `in_scope` bindings, then GADT-filtered constructors, then compatible `zfn`s) |

### Example Hover & Quick-Fix Experience

When you hover over `?lhs` in:

```rust,typed_hole
zfn Step<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait {
    match A {
        TNat::Zero => B,
        TNat::Succ<P: TNat::AsTrait> => TNat::Add::Call<?lhs, B>,
    }
}
```

The LSP hover card displays:
- **Hole**: `?lhs` (`Step::lhs`) — `match_arm` inside `TNat::Add::Call<?lhs, B>`
- **Direct goal**: `TNat::AsTrait`
- **Indirect obligations**: `(): TNat::Add::CanCall<?lhs, B>`
- **In scope**: `B: TNat::AsTrait`, `P: TNat::AsTrait`
- **Suggestions**: `B`, `P`, `TNat::Zero`, `TNat::Succ<?n>`, `Step::Call<?a, ?b>`

Triggering **Code Actions** on `?lhs` offers instant one-click replacements (`Fill ?lhs with 'P'`, `Fill ?lhs with 'B'`, `Fill ?lhs with 'TNat::Zero'`, …) that splice the exact `?lhs` span cleanly!

### Editor Configurations

`cargo-du-t3 lsp` runs comfortably **alongside `rust-analyzer`**: `rust-analyzer` handles ordinary Rust completion and navigation while `du-t3` supplies DTT diagnostics, typed-hole hovers, and match-arm / hole-fill code actions.

#### Neovim (`vim.lsp.start`)

```lua
vim.api.nvim_create_autocmd("FileType", {
  pattern = "rust",
  callback = function(args)
    local root = vim.fs.root(args.buf, { "Cargo.toml" })
    if not root then return end
    vim.lsp.start({
      name = "du-t3",
      cmd = { "cargo-du-t3", "lsp", "--project-dir", root },
      root_dir = root,
    })
  end,
})
```

#### Helix (`~/.config/helix/languages.toml`)

```toml
[language-server.du-t3]
command = "cargo-du-t3"
args = ["lsp", "--project-dir", "."]

[[language]]
name = "rust"
language-servers = ["rust-analyzer", "du-t3"]
```

---

## 2. AI-Agent Integration via MCP (`cargo du-t3 mcp`)

For AI coding agents (OpenCode, Claude Code, Cursor, Windsurf, etc.), `cargo-du-t3 mcp` runs an in-process **`rmcp` v3 stdio MCP server** exposing **10 specialized DTT tools** under the server name `du_t3_mcp`.

### One-Command Setup

```bash
cargo du-t3 init --with-mcp --with-skill
```

This writes two opt-in files:
1. **`.mcp.json`**:
   ```json
   {
     "mcpServers": {
       "du_t3_mcp": {
         "command": "cargo-du-t3",
         "args": ["mcp", "--project-dir", "."]
       }
     }
   }
   ```
2. **`.agents/skills/du-t3/SKILL.md`**: a complete, self-contained userspace syntax & workflow handbook teaching AI agents every `du_t3::program!` construct (`zenum`, stateful constructors, `zstruct` GATs/defaults, `zfn`, `decl zfn`, `impl ... as ...;`, `?name` holes, and idiomatic patterns) so agents write valid DTT code on the first pass instead of guessing macro syntax.

### Complete 10-Tool MCP Catalog

| # | MCP Tool | Arguments | Purpose |
|---|---|---|---|
| 1 | **`list_program`** | `package?` | Discover every `zenum`, `zstruct`, `decl zfn`, `zfn`, and named `?hole` in the crate |
| 2 | **`check_fast`** | `package?` | Run Phase 2A/2B + full `rustc` `after_analysis` in-process, returning `{ ok, crate_name, diagnostics, rustc_errors }` — the fast iteration tool |
| 3 | **`cargo_check_full`** | `package?`, `timeout_secs?` | Run the full `cargo check` pipeline (manifest, targets, build scripts) returning `{ ok, exit_code, stdout_tail, stderr_tail }` — the authoritative end-of-iteration verification |
| 4 | **`eval`** | `expr`, `imports?`, `package?` | Evaluate a DTT type expression **or** full `du_t3::program!` surface block and report `{ normalized, inferred_type }` |
| 5 | **`check_eq`** | `lhs`, `rhs`, `imports?`, `package?` | Decide `IsDefEq<Lhs, Rhs>` and return both normalized sides |
| 6 | **`suggest_arms`** | `domain`, `package?` | Return paste-ready exhaustive `match` arms, ATB index hints, and a full `match` snippet |
| 7 | **`inspect_goal`** | `file`, `line`, `col?`, `package?` | Inspect enclosing `zfn`, return bound, ambient bindings, scrutinee domain, missing arms, and holes at a cursor |
| 8 | **`get_holes`** | `package?` | Return the complete `fn::hole` → `HoleInfoView` dictionary (`site`, `context`, `goal`, `suggestions`) |
| 9 | **`show_definition`** | `name`, `package?` | Return original surface source snippet (doc comments + balanced body) for any local item or hole |
| 10 | **`fill_hole`** | `hole`, `expr`, `apply?`, `package?` | Speculatively test (dry-run by default) and optionally apply (`apply: true`) a hole fill |

### Wall-Clock Deadlines

Every tool is deadline-bounded so a wedged pass can never hang an agent:

| Environment variable | Applies to | Default |
|---|---|---|
| `DU_T3_MCP_TIMEOUT_SECS` | Fast in-process tools (`check_fast`, `eval`, `check_eq`, …) | 120s |
| `DU_T3_CARGO_CHECK_TIMEOUT_SECS` | `cargo_check_full` (plus a 5s outer wrapper margin) | 600s |
| `DU_T3_CARGO_TIMEOUT_SECS` | The driver's nested Cargo runs (dependency build / metadata) | 300s / 120s |
| `DU_T3_LOCK_TIMEOUT_SECS` | Service lock acquisition behind a running analysis | 30s |

An expired deadline always returns a clean tool-level error (`tool ... timed out after Ns`), and lock contention surfaces an explicit `service busy` error instead of blocking forever.

---

## 3. Recommended Interactive & Agent Authoring Loop

```mermaid
flowchart LR
    list["1. <code>list_program</code> /<br/><code>show_definition</code><br/>orient in crate"]
    arms["2. <code>suggest_arms</code><br/>scaffold exhaustive GADT match with <code>?holes</code>"]
    holes["3. <code>get_holes</code><br/>read exact <code>goal.direct</code>, <code>context</code> &amp; GADT suggestions"]
    fill["4. <code>fill_hole</code><br/>dry-run sub-holes → <code>apply: true</code>"]
    verify["5. <code>eval</code> / <code>check_eq</code> /<br/><code>check_fast</code><br/>verify normal forms &amp; DTT passes"]
    full["6. <code>cargo_check_full</code><br/>full Cargo pipeline verification"]

    list --> arms
    arms --> holes
    holes --> fill
    fill -- "new sub-holes?" --> holes
    fill -- "0 holes left" --> verify
    verify --> full
```

### Example End-to-End Agent Transcript (Writing `Select` in `examples/registry`)

1. **Orient**: `list_program(package: "du-t3-example-registry")` discovers `ColSpec`, `ColIndex`, `TVec`, `TFin`, and existing schema `zfn`s.
2. **Read existing style**: `show_definition(name: "RowWidth")` shows the exact `TVec` ATB match pattern used in the crate.
3. **Scaffold match**: `suggest_arms(domain: "TVec")` produces the exhaustive `VNil` / `VCons` arms with ATB hint `N: TNat::AsTrait = Indices::N` and `?vnil` / `?vcons` holes.
4. **Inspect holes**: `get_holes()` tells the agent `?vnil` needs `TVec::AsTrait<ColSpec::AsType, N = TNat::Zero>` (`suggestions.constructors = ["TVec::VNil<ColSpec::AsType>"]`) and `?vcons` needs `TVec::AsTrait<ColSpec::AsType, N = TNat::Succ<K>>`.
5. **Refine & apply**:
   - `fill_hole(hole: "Select::vnil", expr: "TVec::VNil<ColSpec::AsType>", apply: true)`
   - Dry-run `fill_hole(hole: "Select::vcons", expr: "TVec::VCons<ColSpec::AsType, ?col, ?rest>")` → inspect `?col` and `?rest` → apply final expression.
6. **Verify normal form & DTT passes**:
   - `eval(expr: "RowWidth::Call<Select::Call<TNat::lit!(4), FourColumnSchema, MyIndices>>", imports: ["use du_t3_example_registry::*;"])`
   - `check_fast(package: "du-t3-example-registry")` → confirms `ok: true`, `diagnostics: []`, and zero `rustc_errors`.
7. **Final verification**: `cargo_check_full(package: "du-t3-example-registry")` → the full Cargo pipeline (manifest, targets, build scripts) exits 0 with `ok: true`.

---

## 4. Isolated Caching & Freshness

`WorkspaceService` builds dependency `.rlib`s into an isolated `<target>/du-t3-service` directory so running `RUSTFLAGS="-Znext-solver"` or `--no-default-features` in another terminal never corrupts or invalidates your live LSP/MCP server. It tracks file timestamps on `Cargo.toml`, `Cargo.lock`, local workspace dependencies, and `.rlib` artifacts, rebuilding automatically whenever a dependency changes.
