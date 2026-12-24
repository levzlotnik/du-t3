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
du_t3::program! {
    zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => B,
            TNat::Succ<P: TNat::Value> => TNat::Add<?lhs, B>,
        }
    }
}
```

The LSP hover card displays:
- **Hole**: `?lhs` (`Step::lhs`) — `match_arm` inside `du_t3::std::TNat::Add<?lhs, B>`
- **Direct goal**: `du_t3::std::TNat::Value`
- **Indirect obligations**: `du_t3::std::TNat::Add<?lhs, B>: Normalizes`
- **In scope**: `B: du_t3::std::TNat::Value`, `P: du_t3::std::TNat::Value`
- **Suggestions**: `B`, `P`, `du_t3::std::TNat::Zero`, `du_t3::std::TNat::Succ<?n>`, `Step<?a, ?b>`

Triggering **Code Actions** on `?lhs` offers instant one-click replacements titled ``Fill ?lhs with `P` ``, ``Fill ?lhs with `B` ``, ``Fill ?lhs with `du_t3::std::TNat::Zero` `` … that splice the exact `?lhs` span cleanly!

### Editor Configurations

`cargo-du-t3 lsp` runs comfortably **alongside `rust-analyzer`**: `rust-analyzer` handles ordinary Rust completion and navigation while `du-t3` supplies DTT diagnostics, typed-hole hovers, and match-arm / hole-fill code actions.

> **Recommended ordering with `rust-analyzer` (both humans and AI agents):**
> 1. **Finish `du_t3::program!` first** and get `cargo du-t3 check` / `du_t3_mcp_check` green before relying on `rust-analyzer` — unfinished holes or errors inside `du_t3::program!` leave proc-macro expansion incomplete, making `rust-analyzer`'s symbol table noisy.
> 2. **Use `rust-analyzer` for ordinary Rust userspace code** (hover, definitions, references, symbols, completions).
> 3. **Treat `cargo-du-t3` / `du_t3_mcp_cargo_verify` as the sole authority** for DTT bounds and final verification.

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

For AI coding agents (OpenCode, Claude Code, Cursor, Windsurf, etc.), `cargo-du-t3 mcp` runs an in-process **`rmcp` stdio MCP server** exposing **13 specialized DTT tools** under the server name `du_t3_mcp`.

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
         "command": "cargo",
         "args": ["du-t3", "mcp", "--project-dir", "."]
       }
     }
   }
   ```
2. **`.agents/skills/du-t3/SKILL.md`**: a complete, self-contained userspace syntax & workflow handbook teaching AI agents every `du_t3::program!` construct (`zenum` + stateful constructors, `zstruct` GATs/defaults, `zfn` + kind-tagged `use zfn` imports + domain methods, `match` with ATB index refinement and `=> !` impossible arms, compute blocks and inline struct literals, `decl zfn` Pi signatures with `impl zfn Sig { ... } for Target;` attachments, `?name` holes, and idiomatic patterns) so agents write valid DTT code on the first pass instead of guessing macro syntax.

### Complete 13-Tool MCP Catalog

| # | MCP Tool | Arguments | Purpose |
|---|---|---|---|
| 1 | **`check`** | `package?`, `file?`, `include_holes?`, `max_errors?` | Run every Phase 2A/2B DTT check in-process and return `{ ok, crate_name, diagnostics, holes_summary, rustc_errors }`. `typed_hole` diagnostics are hidden unless `include_holes: true`; non-hole errors come first and are capped by `max_errors` (default 50) |
| 2 | **`list_holes`** | `package?`, `file?`, `owner?`, `limit?`, `offset?` | Paginate a compact index of named `?name` holes with expected obligations and in-scope counts |
| 3 | **`inspect_hole`** | `hole`, `max_functions?`, `package?` | Deep-dive one hole: structural site, local context, `goal.{direct,indirect}`, solver-validated suggestions, and paste-ready `matchable_bindings` |
| 4 | **`fill_holes`** | `fills`, `apply?`, `package?` | Substitute one or more holes in a single compiler pass. `fills` accepts a list `[{hole, expr}]`, a map `{hole: expr}`, or a single `{hole, expr}`. Reports `typechecks`, `crate_ok`, `errors`, `new_holes`, and `remaining_holes_in_touched_files`; writes all files atomically only when `apply: true` and every fill typechecks |
| 5 | **`list_program`** | `package?`, `file?`, `module?`, `kind?` | Scoped, grouped program index: counts, per-module groups, and items (`zenum`, `zstruct`, `decl_zfn`, `zfn`, holes) |
| 6 | **`list_domain`** | `domain`, `package?` | Full details for any local or stdlib domain: constructors, field bounds, arm skeletons, record items/defaults, Pi signatures, attached `zfn`s, macros, and `AsDynTrait` availability |
| 7 | **`find_by_type`** | `returns?`, `takes?`, `file?`, `limit?`, `package?` | Search local and upstream DTT functions, constructors, and Pi signatures by return and/or parameter bounds |
| 8 | **`show_definition`** | `name`, `package?` | Return original surface source snippet (doc comments + balanced body) plus enclosing program-block `use` imports |
| 9 | **`suggest_arms`** | `domain`, `package?` | Return paste-ready exhaustive `match` arms, the domain's index parameter names, a scrutinee ascription hint, and a full `match` snippet |
| 10 | **`inspect_goal`** | `file`, `line`, `col?`, `package?` | Inspect enclosing `zfn`, return bound, ambient bindings, scrutinee domain, missing arms, and holes at a cursor |
| 11 | **`eval`** | `expr`, `imports?`, `package?` | Evaluate a DTT type expression **or** full `du_t3::program!` surface block and report `{ normalized, inferred_type }` (unfolding `zstruct` carriers to `Dom { Field = Value }`) |
| 12 | **`check_eq`** | `lhs`, `rhs`, `imports?`, `package?` | Decide `IsDefEq<Lhs, Rhs>`, returning both normalized sides plus a note when distinct nominal `zstruct` literals fail equality |
| 13 | **`cargo_verify`** | `mode?`, `test_filter?`, `package?`, `timeout_secs?` | Run `cargo check`, `cargo test [filter]`, or `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` through Cargo's full manifest/target/build-script pipeline and report exit status plus captured tails |

### Wall-Clock Deadlines

Every tool is deadline-bounded so a wedged pass can never hang an agent:

| Environment variable | Applies to | Default |
|---|---|---|
| `DU_T3_MCP_TIMEOUT_SECS` | Fast in-process tools (`check`, `list_holes`, `inspect_hole`, `fill_holes`, `list_program`, `list_domain`, `find_by_type`, `show_definition`, `suggest_arms`, `inspect_goal`, `eval`, `check_eq`) | 120s |
| `DU_T3_CARGO_CHECK_TIMEOUT_SECS` | `cargo_verify` (plus a 5s outer wrapper margin) | 600s |
| `DU_T3_CARGO_TIMEOUT_SECS` | The driver's nested Cargo runs (dependency build 300s; metadata/child cargo 120s) | 300s / 120s |
| `DU_T3_LOCK_TIMEOUT_SECS` | Service lock acquisition behind a running analysis | 30s |

An expired deadline always returns a clean tool-level error (`tool ... timed out after Ns`), and lock contention surfaces an explicit `service busy: previous analysis is still running` error instead of blocking forever.

---

## 3. Recommended Interactive & Agent Authoring Loop

```mermaid
flowchart LR
    orient["1. <code>list_program</code> /<br/><code>list_domain</code> /<br/><code>show_definition</code><br/>orient in crate"]
    arms["2. <code>suggest_arms</code> /<br/><code>find_by_type</code><br/>scaffold exhaustive GADT match,<br/>drop <code>?holes</code> into the bodies"]
    holes["3. <code>list_holes</code> →<br/><code>inspect_hole</code><br/>read <code>goal.direct</code>, <code>context</code>,<br/>suggestions &amp; matchable bindings"]
    fill["4. <code>fill_holes</code><br/>batch dry-run sub-holes →<br/><code>apply: true</code>"]
    verify["5. <code>check</code> / <code>eval</code> /<br/><code>check_eq</code><br/>verify normal forms &amp; DTT passes"]
    full["6. <code>cargo_verify</code><br/>full Cargo pipeline verification"]

    orient --> arms
    arms --> holes
    holes --> fill
    fill -- "new sub-holes?" --> holes
    fill -- "0 holes left" --> verify
    verify --> full
```

### Example End-to-End Agent Transcript (Writing `Select` in `examples/registry`)

1. **Orient**: `list_program(package: "du-t3-example-registry", module: "storage")` discovers existing schema `zfn`s; `list_domain(domain: "TVec", package: "du-t3-example-registry")` and `find_by_type(returns: "TVec", package: "du-t3-example-registry")` surface reusable containers.
2. **Read existing style**: `show_definition(name: "RowWidth")` shows the exact `TVec` ATB match pattern used in the crate (`match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> { ... }`) plus enclosing imports.
3. **Scaffold match**: `suggest_arms(domain: "TVec")` produces the exhaustive `VNil` / `VCons` arms with index name `N` and scrutinee ascription hint `du_t3::std::TVec::Value<..., N = ...>`. The agent pastes the snippet into `Select`, ascribes the scrutinee `Indices as TVec::Value<ColIndex::AsType<Len>, N: TNat::Value = Indices::N>`, and drops `?vnil` / `?vcons` holes into the two arm bodies.
4. **Inspect holes**: `list_holes(package: "du-t3-example-registry")` finds `Select::vnil` and `Select::vcons`; `inspect_hole(hole: "Select::vnil")` reports that `?vnil` needs `TVec::Value<ColSpec::AsType, N = TNat::Zero>` with `suggestions.constructors = ["du_t3::std::TVec::VNil<?t>"]`, and `inspect_hole(hole: "Select::vcons")` reports the `VCons` obligation of length `TNat::Succ<K>` plus paste-ready `matchable_bindings`.
5. **Refine & apply**:
   - `fill_holes(fills: [{ hole: "Select::vnil", expr: "TVec::VNil<ColSpec::AsType>" }], apply: true)` commits the first fill while `?vcons` still remains.
   - Dry-run `fill_holes(fills: [{ hole: "Select::vcons", expr: "TVec::VCons<ColSpec::AsType, TVec::Index<ColSpec::AsType, S, ColIndex::Ix<Len, Head>>, Select<Len, S, Tail>>" }])` → inspect any new sub-holes (`new_holes`) → apply the final expression.
6. **Verify normal form & DTT passes**:
   - `eval(expr: "RowWidth<ThreeColumnSchema>", imports: ["use du_t3_example_registry::{RowWidth, ThreeColumnSchema};"])` → `du_t3::std::TNat::lit!(28) : du_t3::std::TNat::AsType`
   - `check_eq(lhs: "RowWidth<FourColumnSchema>", rhs: "du_t3::std::TNat::lit!(29)")` → `equal`
   - `check(package: "du-t3-example-registry")` → confirms `ok: true`, `diagnostics: []`, and zero holes.
7. **Final verification**: `cargo_verify(mode: "check", package: "du-t3-example-registry")` → the full Cargo pipeline (manifest, targets, build scripts) exits 0 with `ok: true`.

---

## 4. Isolated Caching & Freshness

`WorkspaceService` builds dependency `.rlib`s into an isolated `<target>/du-t3-service` directory so running `RUSTFLAGS="-Znext-solver"` or `--no-default-features` in another terminal never corrupts or invalidates your live LSP/MCP server. It tracks file timestamps on `Cargo.toml`, `Cargo.lock`, local workspace dependencies, and `.rlib` artifacts, rebuilding automatically whenever a dependency changes.