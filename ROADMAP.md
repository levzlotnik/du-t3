# `du-t3` Roadmap

`du-t3` is currently at **`v0.1.1`**: the stable-Rust library crates (`du-t3-core`, `du-t3-builtins`, `du-t3-macros`, `du-t3` with `#![no_std]` `du_t3::std`), the four example crates (`tensor`, `protocol`, `bytecode`, `registry`), and the optional `cargo-du-t3` CLI/LSP/MCP companion binary are working across `rustc 1.99.1` through `1.103.0-nightly` (including the next-generation trait solver).

Formal theorem proving (`Eq`, `Not`, `Decidable`) remains intentionally out of scope for now; exploratory notes live in [`IDEAS.md`](IDEAS.md).

---

## `v0.2.0` Goals

### 1. Surface Ergonomics & Macro Expressiveness
- **Explore removing kind tags / `extern` via a unified call ABI & add missing-import hints**: `v0.1.1` replaced the `as _` wart with `use ... is <kind>;` and `extern ... is <kind>;`; next, explore whether a unified call ABI can remove kind tags and `extern` declarations completely, and add clear `[dtt]` diagnostics when an import or `extern` is genuinely missing.
- **`match` inside `let` RHSs & multi-scrutinee `match (A, B)`**: allow `let X: ... = match ...;` and tuple scrutinees directly without extracting boilerplate helper `zfn`s.
- **Convention-based `{literal}_{domain}` suffix sugar**: lower suffixed literals like `0xdeadbeef_TUint1024`, `42_TNat`, or `"hello"_TStr` by convention directly into `{domain}::lit!(literal)` — zero hardcoded stdlib knowledge in `du-t3-macros`.
- **Inline `du_t3::eval!(...)` macro**: expand directly into `Eval<{minted expression}>` so type-level expressions can be used inline in any Rust type position.
- **`if` / `else if` / `else` sugar** inside `zfn` bodies (desugaring lazily into `match` on `TBool`).
- **Rust expression edge cases**: handle `<<` / `>>` shift operators cleanly inside `const` / runtime items without colliding with generic angle-bracket parsing, and reduce dead-code noise on private helper modules.

### 2. Trait-Reflected Macro Discovery (`MacroMeta`)
- Add `trait MacroMeta { const SOURCE: &'static str; const NAME: &'static str; const DOC: &'static str; const LOCATION: Span; }` to `du-t3-core`.
- Register macros defined inside `du_t3::program!` (such as `::lit!` and `::expr!`) under `mod __macros_metas::{macro_name}::{ struct Macro; impl MacroMeta for Macro; }` so `cargo-du-t3` discovers local and cross-crate domain macros cleanly through the trait system (powering `list-domain`, `show-definition`, `inspect-hole`, and LSP hover).

### 3. Standard Library, `{domain}::expr!` & Examples
- **Normalize the `{domain}::expr!` convention** across more domains — especially numeric domains — for readable arithmetic expressions.
- **`TStr::format!`** compile-time string formatting niceties.
- **Expanded binary/radix arithmetic & layouts**: `DivRem`, `CeilDiv`, `BitXor`, nibble-packed `Cmp`, and hierarchical tensor layouts (in progress on `upgrade/tensor_example_cuda`).
- **Functional programming abstractions**: type-level domains for `{General, Lieutenant, Bigger}{Functor, Applicative, Monad}` and related higher-order patterns.

### 4. Lean 4 Interop Experiments (`cargo-du-t3`)
- **`du-t3` → Lean 4 export**: experiment with near-lossless export from `Program<'tcx>` (`zenum` → `inductive`, `zstruct` → `structure`, `decl zfn` → Pi types, `zfn` → `def`), making it possible to state and check meta-properties of `du-t3` programs inside Lean 4.
- **Scoped Lean 4 → `du-t3` translator**: translate a computational subset of Lean 4 (erasing `Prop` and universe levels) into `du_t3::program!` Rust code.

### 5. `cargo-du-t3` Tooling, Next-Solver & Distribution
- **Next-generation trait solver (`1.102+`)**: keep `du-t3`, `du_t3::std`, the 76-fixture UI suite, and all examples green as the new solver stabilizes, and contribute minimal reproducers upstream.
- **Progressive hole refinement in `fill-holes` / `fill_holes`**: allow filling a hole with a more-defined expression that introduces fresh subholes (e.g., refining `?x` to `TNat::Succ<?rest>` or `VCons<T, ?h, ?t>`), verifying the outer constructor/call structure while returning the new subholes cleanly.
- **Trait-solver depth profiler (`cargo du-t3 profile` / `--trace-depth`)**: pinpoint which `zfn`s and `match`es consume `recursion_limit` frames when diagnosing `E0275`.
- **Multi-version `compat/` layer**: isolate `rustc_private` API changes behind version-range modules in `crates/cargo-du-t3/src/compat/` so tracking new stable Rust releases is mechanical.
- **Prebuilt binaries & Nix**: GitHub Actions release tarballs wired to `cargo-binstall` for Linux/macOS, plus a repo-root `flake.nix`.
- **Editor LSP polish**: richer Neovim / Helix workflows alongside [`editors/nvim/lsp/du_t3.lua`](editors/nvim/lsp/du_t3.lua).
- **Bug-report bundles**: `cargo du-t3 check --core-dump` to package macro expansion, diagnostics, and toolchain metadata for issue reports.

### 6. Scaled-Up DX Eval Suite (`evals/`, >200 Tasks)
- Scale `evals/` from 22 tasks to **>200 tasks**, including:
  - Meta-programming torture tests (macros that generate `du_t3::program!` blocks which themselves define domain macros).
  - Richer functional-programming tasks (`Functor` / `Applicative` / `Monad` hierarchies and combinators).
  - Real-world multi-file systems engineering tasks across numeric, protocol, layout, and schema domains.

---

## Longer-Term Explorations (`v0.3+`)

- **`const` generic parameters** (`const N: usize`, `const C: char`) across `zenum`, `zstruct`, `decl zfn`, and `zfn`.
- **Higher-order ergonomics**: inline lambdas with captures, returning lambdas from `zfn`s, and lighter `impl zfn` attachment inference.
- **`#[zderive(...)]`**: module-attached derive hooks for domains (e.g. equality or runtime reification).
- **Well-founded recursion**: `termination_by <measure>` for non-structural descents (see [`IDEAS.md`](IDEAS.md)).
