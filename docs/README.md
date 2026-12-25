<div align="center">

<img src="assets/du-t3-mascot.png" alt="du-t3 mascot — a vacationing crustacean clearing compile-time customs with a DU-T³ duty-free bag" width="180" />

# `du-t3` — Dependent Uniform Type Theory in Traits

*(pronounced **"duty-free"** — checked at compile time, zero runtime baggage)*

</div>

Welcome to the documentation for **`du-t3`**: a practical dependent-type layer embedded directly in stable Rust where **`rustc`'s own trait solver is the sole soundness kernel**, paired with **`cargo-du-t3`** for proactive verification, Size-Change Termination, named typed holes (`?name`), LSP, and MCP tooling.

> **Scope note:** Formal theorem proving (`Eq`, `Not`, `Decidable`) is an intentional non-goal (sketches are parked in [`IDEAS.md`](https://github.com/levzlotnik/du-t3/blob/main/IDEAS.md)). `du-t3` is built for practical Rust engineering: compile-time layout and schema computation, length- and index-verified containers, zero-bounds-check runtime buffers, stateful records, borrowed `'a` references, dyn-compatible dispatch (`AsDynTrait`), and interactive IDE/AI-agent workflows.

---

## How This Book Is Organized

### I want to start writing Rust with `du-t3`
1. **[Part I — Getting Started](01-getting-started/installation.md)**: install `du-t3` and `cargo-du-t3`, run your first `du_t3::program!`, and build a crisp userspace mental model (`AsType` vs. `Value`, direct `Fn<...>` calls, `OfType<T>`).
2. **[Part II — The `du_t3::program!` Language](02-language/zenum.md)**: master `zenum` (including GADTs and stateful runtime constructors), [recursion patterns & guaranteed termination](02-language/recursion-and-termination.md) (1-step, accumulator/parallel, multi-step/course-of-values, and mutual recursion), `zstruct` (including GATs, default items, and inline literals), `zfn` and `{ let ...; ... }` compute blocks, `decl zfn` Pi signatures, runtime interop + `AsDynTrait`, and the expanded [`du_t3::std`](02-language/std-and-macros.md) (4096-bit `zstruct` Karatsuba tower, `TStr`, radix domains, `TFn`/`TFn2` combinators).
3. **[Part III — Practical Patterns & Flagship Showcases](03-patterns-and-examples/patterns.md)**: learn reusable DTT idioms and walk through two complete multi-file flagship crates — [`examples/tensor`](03-patterns-and-examples/example-tensor.md) (pointer-sized strided tensors with quarantined `unsafe`) and [`examples/registry`](03-patterns-and-examples/example-registry.md) (`#![forbid(unsafe_code)]` statically typed columnar tables with static lenses).
4. **[Part IV — Tooling & Interactive Workflows](04-tooling/cli.md)**: use `cargo-du-t3` CLI queries, iterative `?name` typed-hole refinement (`list-holes` / `inspect-hole` / `fill-holes`), the LSP server, the 13-tool MCP server, and the troubleshooting guide.

### I come from Lean 4, Agda, Coq/Rocq, or Idris — or I am contributing to `du-t3`
Jump to **[Part V — Internals & Architecture](05-internals/foundations.md)**, five comprehensive reference chapters covering:
1. **[Kernel & Trait-Solver Foundations](05-internals/foundations.md)** — the 7 judgement traits (`Expr`, `HasEval`, `IsDefEq`, `Type`, `InferType`, `Normalizes`, `OfType` plus `Eval<X>`), the `Dom::{Term, Expr, Value}` NbE system, uniform `{formation, intro, elim, conv}` ABI, recursive module nesting, `Dtt::ExprKind`, and `-Znext-solver`.
2. **[Macro & Builtins Compiler](05-internals/macro-compiler.md)** — zero-`syn` compiler, formal grammar, lowering cascades, exact emitted Rust ABI, and the 12 `du-t3-builtins` macros.
3. **[Driver & Interactive DX Stack](05-internals/driver.md)** — trait-system reflection into `Program<'tcx>`, Phase 2A/2B verification, the 7-file `holes/` engine, `pretty.rs` & `DttEmitter`, and in-process `WorkspaceService` / CLI / LSP / MCP.
4. **[Type Theory Rosetta Stone & Error Maps](05-internals/type-theory-and-errors.md)** — Lean/Agda/Idris Rosetta Stone, exact stable `rustc` error-code map (backed by 76 UI fixtures), and `[dtt]` driver diagnostics map.
5. **[System Architecture & Testing](05-internals/architecture.md)** — workspace crate graph, end-to-end compilation lifecycle, toolchain pinning & `compat.rs`, and the 4-layer testing pyramid.

---

## Code-Block Status Badges

Throughout this book, Rust snippets carry a corner status badge indicating how they behave under `rustc` and `cargo-du-t3`:

- **`compiles`** — compiles cleanly under both plain stable `rustc` and `cargo-du-t3`.
- **`does not compile`** — rejected at compile time by `rustc` (the exact error code is explained alongside).
- **`cargo-du-t3 error`** — caught proactively by `cargo-du-t3` (such as Size-Change Termination or missing ATB bindings).
- **`typed hole`** — unfinished snippet containing a named `?hole` intended for interactive inspection and `fill-holes` refinement.

---

## Building This Book Locally

This directory is simultaneously GitHub-browsable Markdown and a valid [`mdBook`](https://rust-lang.github.io/mdBook/) project configured by [`book.toml`](https://github.com/levzlotnik/du-t3/blob/main/book.toml) and [`SUMMARY.md`](SUMMARY.md):

```bash
mdbook build        # renders searchable HTML into target/book/
mdbook serve --open # live preview in your browser
```
