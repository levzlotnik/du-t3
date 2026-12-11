# `du-t3` Documentation

Welcome to the documentation for **`du-t3`** (**Dependent Uniform Type Theory in Traits**) — a practical dependent-type layer embedded in stable Rust where `rustc`'s own trait solver is the sole soundness kernel, paired with `cargo-du-t3` for proactive verification and interactive development.

> **Scope note:** Formal theorem proving (`Eq`, `Not`, `Decidable`) is an intentional non-goal (parked in [`../IDEAS.md`](../IDEAS.md)). `du-t3` is designed for practical compile-time computation, indexed structures, protocol/bytecode/tensor/schema invariants, zero-overhead runtime interop (`zstruct`, lifetimes, `AsDynTrait`), and ergonomic IDE/agent workflows.

---

## Reading Paths by Audience

### I want to write Rust with `du-t3`
Start with **[01 — Userspace](01-userspace/README.md)**:
1. [Quickstart](01-userspace/README.md) — `du_t3::setup!()`, `du_t3::program!`, and your first `cargo du-t3 check`.
2. [Inductive Types & GADTs (`zenum`)](01-userspace/zenum.md) and [Dependent Records (`zstruct`)](01-userspace/zstruct.md).
3. [Functions, Pi Signatures & Attachments](01-userspace/zfn-and-pi.md) and [Runtime Interop, Lifetimes & `AsDynTrait`](01-userspace/runtime-and-dyn.md).
4. [Domain Macros & `du_t3::std`](01-userspace/macros-and-std.md), [Patterns](01-userspace/patterns.md), and [Tooling: `cargo-du-t3`, Holes, LSP & MCP](01-userspace/tooling.md).

### I come from Lean 4, Agda, Coq/Rocq, or Idris
Start with **[05 — Type Theory & Error Maps](05-type-theory/README.md)**:
1. [DTT Rosetta Stone](05-type-theory/rosetta-stone.md) — direct translation table from Lean/Agda/Idris constructs to `du-t3`.
2. [Stable `rustc` Error-Code Map](05-type-theory/rustc-error-map.md) — how `E0046`, `E0277`, `E0271`, `E0119`, `E0603`, `E0275` carry exact DTT meaning.
3. [`[dtt]` Driver Diagnostics Map](05-type-theory/driver-diagnostics-map.md) — how `cargo-du-t3` preempts raw solver errors.

### I want to understand how `rustc` acts as the kernel
Read **[02 — Foundations](02-foundations/README.md)**:
- [Core Judgement Traits](02-foundations/judgements.md) (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`)
- [Trait-Solver Evaluation](02-foundations/evaluation.md) (`__DttEvalOut`, `HasElim::Elim`, `CanCall`/`Call`, `ReturnCheck`)
- [Uniform Domain ABI & Sealing](02-foundations/domain-abi.md) (`{formation, intro, elim, conv}`, `Unit`, `Void::Absurd`)
- [Self-Hosted Reflection (`Dtt::ExprKind`)](02-foundations/reflection.md) (17 relational constructors + sealed `IsDomainKind` & `IsHoleEnclosingKind`)
- [Solver Mechanics & `-Znext-solver`](02-foundations/solver-mechanics.md)

### I am contributing to `du-t3`
Read **[03 — Macro Compiler](03-macro/README.md)**, **[04 — Driver & DX Stack](04-driver/README.md)**, and **[06 — System Architecture](06-architecture/README.md)**:
- [Macro Pipeline, Grammar, Lowering & Emission](03-macro/README.md) — zero-`syn` 64-module proc-macro compiler
- [Driver IR, Phase 2 Checks, Typed Holes & Service/LSP/MCP](04-driver/README.md) — single-binary `cargo-du-t3` & deep-embedded `Program<'tcx>`
- [Crate Graph, Compilation Lifecycle, `compat.rs` & 4-Layer Tests](06-architecture/README.md)

---

## Building as an `mdBook`

This directory is simultaneously GitHub-browsable Markdown and a valid [`mdBook`](https://rust-lang.github.io/mdBook/) project configured by [`../book.toml`](../book.toml) and [`SUMMARY.md`](SUMMARY.md):

```bash
mdbook build        # renders searchable HTML into target/book/
mdbook serve --open # live preview in your browser
```
