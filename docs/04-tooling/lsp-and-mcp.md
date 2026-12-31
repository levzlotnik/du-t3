# Editor LSP & Optional MCP Server

`cargo-du-t3` runs its analysis in-process over live in-memory buffer overlays, so your editor gets `[dtt]` diagnostics, typed-hole hovers, inlay hints, and one-click quick-fixes even on unsaved files (see [Driver & Interactive Tooling](../05-internals/driver.md) for how the server works under the hood). The same engine also powers an optional MCP server if you use AI coding tools.

---

## 1. Editor Integration via LSP (`cargo du-t3 lsp`)

`cargo-du-t3 lsp` speaks standard LSP (`Content-Length:` framed JSON-RPC over stdio) with proper **UTF-16 ↔ char column conversion**, so Unicode characters in docstrings or strings never shift hover or diagnostic spans.

### Supported LSP Features

| LSP Request / Notification | What `cargo-du-t3 lsp` Provides |
|---|---|
| `textDocument/didOpen`, `didChange`, `didSave`, `didClose` | Tracks live in-memory buffer overlays so diagnostics update even before you save |
| `textDocument/publishDiagnostics` | Live `[dtt]` diagnostics (exhaustiveness, missing index bindings, non-termination cycles, `let`/return mismatches, `IsDefEq` diffs, named `?name` holes) |
| `textDocument/hover` | Markdown hover on `zenum`, `zstruct`, `decl zfn`, `zfn`, `match`, and **`?name` typed holes** (site, local context, `goal.direct`/`indirect`, and solver-checked suggestions) |
| `textDocument/inlayHint` | Inline normalized return types and computed `let` / expression bindings |
| `textDocument/codeAction` | **One-click quick-fixes** to insert missing `match` arms or fill `?name` typed holes (ranking in-scope bindings first, then GADT-filtered constructors, then matching `zfn`s) |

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

The hover card shows:
- **Hole**: `?lhs` (`Step::lhs`) — `match_arm` inside `du_t3::std::TNat::Add<?lhs, B>`
- **Direct goal**: `du_t3::std::TNat::Value`
- **Indirect obligations**: `du_t3::std::TNat::Add<?lhs, B>: Normalizes`
- **In scope**: `B: du_t3::std::TNat::Value`, `P: du_t3::std::TNat::Value`
- **Suggestions**: `B`, `P`, `du_t3::std::TNat::Zero`, `du_t3::std::TNat::Succ<?n>`, `Step<?a, ?b>`

Triggering **Code Actions** on `?lhs` offers instant replacements like ``Fill ?lhs with `P` ``, ``Fill ?lhs with `B` ``, and ``Fill ?lhs with `du_t3::std::TNat::Zero` `` that splice the exact `?lhs` span.

### Editor Configurations

`cargo-du-t3 lsp` runs comfortably **alongside `rust-analyzer`**: `rust-analyzer` handles regular Rust completions and go-to-definition while `cargo-du-t3` provides `[dtt]` diagnostics, typed-hole hovers, and match-arm / hole-fill code actions.

> **Working smoothly alongside `rust-analyzer`:**
> 1. Get `du_t3::program!` compiling first (with `cargo du-t3 check` green). Unfinished holes or syntax errors inside the macro leave expansion incomplete, which makes `rust-analyzer`'s symbol table noisy.
> 2. Use `rust-analyzer` for ordinary Rust code (completions, references, rename, navigation).
> 3. Use `cargo du-t3 check` / `cargo du-t3 test` as the authority for type-level bounds and final verification.

#### Neovim 0.11+ (`vim.lsp.config` / `lsp/du_t3.lua`)

Copy (or symlink) the crate-aware drop-in at [`editors/nvim/lsp/du_t3.lua`](https://github.com/levzlotnik/du-t3/blob/main/editors/nvim/lsp/du_t3.lua) into your Neovim config directory (`~/.config/nvim/lsp/du_t3.lua`):

```lua
-- ~/.config/nvim/lsp/du_t3.lua
local function read_file(path)
    local f = io.open(path, "r")
    if not f then return nil end
    local content = f:read("*a")
    f:close()
    return content
end

return {
    cmd = { "cargo-du-t3", "lsp" },
    filetypes = { "rust" },
    root_dir = function(bufnr, on_dir)
        local fname = vim.api.nvim_buf_get_name(bufnr)
        if fname == "" then return end

        for dir in vim.fs.parents(fname) do
            local content = read_file(dir .. "/Cargo.toml")
            if content and ("\n" .. content):match("\n%s*%[package%]") then
                if content:find("du%-t3") and not content:match('name%s*=%s*"cargo%-du%-t3"') then
                    on_dir(dir)
                end
                return
            end
        end
    end,
}
```

Then enable it in `init.lua`:

```lua
vim.lsp.enable("du_t3")
```

This attaches `cargo-du-t3 lsp` per-crate to any Cargo package referencing `du-t3` (including individual members of a multi-crate workspace), without spawning on unrelated Rust projects.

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

## 2. Optional MCP Server (`cargo du-t3 mcp`)

If you also use an MCP-compatible coding assistant (OpenCode, Claude Code, Cursor, etc.), `cargo-du-t3 mcp` exposes the same CLI queries as a stdio MCP server under the name `du_t3_mcp`.

### Setup

```bash
cargo du-t3 init --with-mcp --with-skill
```

This creates two opt-in files:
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
2. **`.agents/skills/du-t3/SKILL.md`**: a concise reference covering `du_t3::program!` syntax, imports, pattern matching, and the typed-hole workflow.

### MCP Tool Catalog

| # | MCP Tool | Arguments | Purpose |
|---|---|---|---|
| 1 | **`check`** | `package?`, `file?`, `include_holes?`, `max_errors?` | Run `du-t3` checks and full `rustc` analysis in-process, returning `{ ok, crate_name, diagnostics, holes_summary, rustc_errors }`. Hole diagnostics are omitted unless `include_holes: true`; non-hole errors come first and are capped by `max_errors` (default 50) |
| 2 | **`list_holes`** | `package?`, `file?`, `owner?`, `limit?`, `offset?` | Paginate named `?name` holes with expected goals and in-scope counts |
| 3 | **`inspect_hole`** | `hole`, `max_functions?`, `package?` | Inspect one hole's site, local context, `goal.{direct,indirect}`, solver-checked suggestions, and `matchable_bindings` |
| 4 | **`fill_holes`** | `fills`, `apply?`, `package?` | Test one or more hole fills in a single pass (`[{hole, expr}]`, `{hole: expr}`, or `{hole, expr}`); writes atomically only when `apply: true` and all fills typecheck |
| 5 | **`list_program`** | `package?`, `file?`, `module?`, `kind?` | List `zenum`, `zstruct`, `decl_zfn`, `zfn`, and holes grouped by module |
| 6 | **`list_domain`** | `domain`, `package?` | Describe any local or stdlib domain: constructors, field bounds, arm skeletons, record fields/defaults, Pi signatures, attached `zfn`s, macros, and `AsDynTrait` |
| 7 | **`find_by_type`** | `returns?`, `takes?`, `file?`, `limit?`, `package?` | Search local and upstream functions, constructors, and Pi signatures by return and/or parameter bounds |
| 8 | **`show_definition`** | `name`, `package?` | Print original source snippet (doc comments + body) plus enclosing `use` imports |
| 9 | **`suggest_arms`** | `domain`, `package?` | Return paste-ready exhaustive `match` arms, index parameter names, scrutinee ascription hint, and a full `match` snippet |
| 10 | **`inspect_goal`** | `file`, `line`, `col?`, `package?` | Inspect enclosing `zfn`, return bound, bindings in scope, scrutinee domain, missing arms, and holes at a cursor |
| 11 | **`eval`** | `expr`, `imports?`, `package?` | Evaluate a type expression **or** full `du_t3::program!` block and return `{ normalized, inferred_type }` (unfolding `zstruct` values) |
| 12 | **`check_eq`** | `lhs`, `rhs`, `imports?`, `package?` | Decide `IsDefEq<Lhs, Rhs>`, returning both normalized sides |
| 13 | **`analysis`** | `out_dir`, `stages?`, `code?`, `item?`, `include_deps?`, `pretty?`, `package?` | Write `macro.json`, `expanded.rs`, `abi.json`, `dtt.json` to `out_dir` for the crate or an inline `du_t3::program!` snippet and return only a compact file manifest |
| 14 | **`cargo_verify`** | `mode?`, `test_filter?`, `package?`, `timeout_secs?` | Run `cargo check`, `cargo test [filter]`, or `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` through Cargo and return exit status plus output tails |

### Wall-Clock Deadlines

Every tool has a timeout so a stuck build or slow pass never hangs a session:

| Environment variable | Applies to | Default |
|---|---|---|
| `DU_T3_MCP_TIMEOUT_SECS` | Fast in-process queries (`check`, `list_holes`, `inspect_hole`, `fill_holes`, `list_program`, `list_domain`, `find_by_type`, `show_definition`, `suggest_arms`, `inspect_goal`, `eval`, `check_eq`, `analysis`) | 120s |
| `DU_T3_CARGO_CHECK_TIMEOUT_SECS` | `cargo_verify` (plus a 5s outer margin) | 600s |
| `DU_T3_CARGO_TIMEOUT_SECS` | Nested Cargo runs (dependency build 300s; metadata/child cargo 120s) | 300s / 120s |
| `DU_T3_LOCK_TIMEOUT_SECS` | Waiting on the service lock behind a running analysis | 30s |

---

## 3. Recommended Interactive Authoring Loop

Whether you drive these steps from the CLI (`cargo du-t3 <subcommand>`), your editor's LSP actions, or the optional MCP server (which exposes the same operations with underscores, e.g. `list_program`), the tightest workflow for writing an indexed `zfn` follows the same loop:

```mermaid
flowchart LR
    orient["1. <code>list-program</code> /<br/><code>list-domain</code> /<br/><code>show-definition</code><br/>orient in crate"]
    arms["2. <code>suggest-arms</code> /<br/><code>find-by-type</code><br/>scaffold exhaustive GADT match,<br/>drop <code>?holes</code> into the bodies"]
    holes["3. <code>list-holes</code> →<br/><code>inspect-hole</code><br/>read <code>goal.direct</code>, <code>context</code>,<br/>suggestions &amp; matchable bindings"]
    fill["4. <code>fill-holes</code><br/>batch dry-run sub-holes →<br/><code>--apply</code>"]
    verify["5. <code>check</code> / <code>eval</code> /<br/><code>check-eq</code><br/>verify normal forms &amp; DTT passes"]
    full["6. <code>cargo-verify</code><br/>full Cargo pipeline verification"]

    orient --> arms
    arms --> holes
    holes --> fill
    fill -- "new sub-holes?" --> holes
    fill -- "0 holes left" --> verify
    verify --> full
```

### Worked Example: Writing `Select` in `examples/registry`

1. **Orient**: `list-program` / `list-domain TVec` / `find-by-type --returns TVec` locate existing schema functions and containers.
2. **Match local style**: `show-definition RowWidth` shows the crate's indexed `TVec` match pattern (`match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> { ... }`) and its imports.
3. **Scaffold the match**: `suggest-arms TVec` generates the exhaustive `VNil` / `VCons` arms with index `N` and scrutinee ascription hint. Paste the snippet into `Select`, ascribe `Indices as TVec::Value<ColIndex::AsType<Len>, N: TNat::Value = Indices::N>`, and put `?vnil` / `?vcons` in the two arm bodies.
4. **Inspect holes**: `list-holes` finds `Select::vnil` and `Select::vcons`; `inspect-hole Select::vnil` reports `TVec::Value<ColSpec::AsType, N = TNat::Zero>` with `TVec::VNil<?t>` as the only constructor candidate, and `inspect-hole Select::vcons` reports the `TNat::Succ<K>` goal along with `matchable_bindings`.
5. **Refine & apply**:
   - Apply `Select::vnil = TVec::VNil<ColSpec::AsType>` while `?vcons` stays open.
   - Dry-run `Select::vcons = TVec::VCons<ColSpec::AsType, TVec::Index<ColSpec::AsType, S, ColIndex::Ix<Len, Head>>, Select<Len, S, Tail>>`, check any `new_holes`, and apply with `--apply` once it typechecks.
6. **Verify normal forms & full build**:
   - `eval "RowWidth<ThreeColumnSchema>"` → `du_t3::std::TNat::lit!(28) : du_t3::std::TNat::AsType`
   - `check-eq "RowWidth<FourColumnSchema>" "du_t3::std::TNat::lit!(29)"` → `equal`
   - `cargo du-t3 test -p du-t3-example-registry` (or `cargo du-t3 cargo-verify --mode test`) confirms everything compiles and passes.

---

## 4. Isolated Caching & Freshness

The background service builds dependency `.rlib`s into `<target>/du-t3-service`, so running `RUSTFLAGS="-Znext-solver"` or `--no-default-features` in another terminal never invalidates your live LSP or MCP server. It watches timestamps on `Cargo.toml`, `Cargo.lock`, local workspace dependencies, and `.rlib` artifacts, rebuilding automatically whenever a dependency changes.
