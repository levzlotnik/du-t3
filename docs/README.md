<div align="center">

<img src="assets/du-t3-mascot.png" alt="du-t3 mascot — a vacationing crustacean clearing compile-time customs with a DU-T³ duty-free bag" width="180" />

# `du-t3`

*(pronounced **"duty-free"** — checked at compile time, zero runtime baggage)*

</div>

Welcome to the `du-t3` book.

`du-t3` lets you write type-level enums, structs, pattern matches, and recursive functions directly inside ordinary stable Rust, with **`rustc`'s own trait solver** checking and evaluating them at compile time. An optional companion tool, **`cargo-du-t3`**, adds friendlier error messages, termination checking, named typed holes (`?name`), and an LSP server.

> **Scope note:** Formal theorem proving (`Eq`, `Not`, `Decidable`) is intentionally out of scope (some exploratory notes live in [`IDEAS.md`](https://github.com/levzlotnik/du-t3/blob/main/IDEAS.md)). `du-t3` is aimed at practical compile-time invariants: tensor layouts, protocol state machines, length- and bounds-checked containers, typed schemas, and zero-overhead runtime records with lifetimes and `dyn` dispatch.

---

## How This Book Is Organized

### Using `du-t3` in your Rust code
1. **[Part I — Getting Started](01-getting-started/installation.md)**: add `du-t3`, write your first `du_t3::program!`, and learn the handful of core concepts (`AsType` vs. `Value`, `OfType<T>`, and calling `zfn`s).
2. **[Part II — The `du_t3::program!` Language](02-language/zenum.md)**: `zenum` (plain, indexed, and runtime-field enums), [recursion & termination](02-language/recursion-and-termination.md), `zstruct`, `zfn` & `let` blocks, `decl zfn` higher-order signatures, runtime interop & `AsDynTrait`, and [`du_t3::std`](02-language/std-and-macros.md).
3. **[Part III — Patterns & Examples](03-patterns-and-examples/patterns.md)**: practical design patterns plus walkthroughs of [`examples/tensor`](03-patterns-and-examples/example-tensor.md) (strided tensors with compile-time bounds checks) and [`examples/registry`](03-patterns-and-examples/example-registry.md) (`#![forbid(unsafe_code)]` typed columnar tables).
4. **[Part IV — Tooling](04-tooling/cli.md)**: the `cargo-du-t3` CLI, `?name` typed holes, editor LSP setup (Neovim & Helix), optional MCP integration, and troubleshooting.

### Looking under the hood (contributors & type-theory folks)
Jump to **[Part V — Internals & Architecture](05-internals/foundations.md)** for the full deep dive:
1. **[Kernel & Trait-Solver Foundations](05-internals/foundations.md)** — the kernel judgement traits, how `du-t3` encodes MLTT + NbE in Rust traits, and `-Znext-solver`.
2. **[Macro & Builtins Compiler](05-internals/macro-compiler.md)** — the proc-macro grammar, lowering pipeline, emitted trait ABI, and builtin literal macros.
3. **[Driver & Interactive Tooling](05-internals/driver.md)** — `rustc_private` reflection, extra checks, the typed-hole engine, and the in-process CLI/LSP/MCP service.
4. **[Type Theory Rosetta Stone & Error Maps](05-internals/type-theory-and-errors.md)** — Lean/Agda/Idris mapping, exact `rustc` error codes (backed by 76 UI tests), and `[dtt]` diagnostics.
5. **[System Architecture & Testing](05-internals/architecture.md)** — workspace crate graph, compilation lifecycle, toolchain pinning, and test layers.

---

## Code-Block Badges

Code examples throughout this book carry a corner badge showing how they behave:

- **`compiles`** — compiles cleanly under both plain stable `rustc` and `cargo-du-t3`.
- **`does not compile`** — rejected at compile time by `rustc`.
- **`cargo-du-t3 error`** — caught by `cargo-du-t3`'s extra checks (such as non-terminating recursion).
- **`typed hole`** — unfinished snippet with a `?hole` meant for interactive inspection and refinement.

---

## Building This Book Locally

This directory is both GitHub-browsable Markdown and an [`mdBook`](https://rust-lang.github.io/mdBook/) project:

```bash
mdbook build        # renders HTML into target/book/
mdbook serve --open # live preview in your browser
```
