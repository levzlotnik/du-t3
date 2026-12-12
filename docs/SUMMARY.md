# Summary

[Introduction](README.md)

# 01 — Userspace Guide

- [Quickstart](01-userspace/README.md)
  - [Inductive Types & Indexed Families (`zenum`)](01-userspace/zenum.md)
  - [Dependent Records (`zstruct`)](01-userspace/zstruct.md)
  - [Functions, Pi Signatures & Attachments (`zfn` / `decl zfn`)](01-userspace/zfn-and-pi.md)
  - [Runtime Interop, Lifetimes & `AsDynTrait`](01-userspace/runtime-and-dyn.md)
  - [Domain Macros & `du_t3::std`](01-userspace/macros-and-std.md)
  - [Practical DTT Patterns](01-userspace/patterns.md)
  - [Tooling: `cargo-du-t3`, Typed Holes, LSP & MCP](01-userspace/tooling.md)

# 02 — Kernel & Trait-Solver Foundations

- [Minimal Kernel Philosophy](02-foundations/README.md)
  - [Core Judgement Traits](02-foundations/judgements.md)
  - [Trait-Solver Evaluation & Normalization](02-foundations/evaluation.md)
  - [Uniform Module Convention, Domain ABI & Sealing](02-foundations/domain-abi.md)
  - [Self-Hosted Reflection (`Dtt::ExprKind` & Global `Dtt::*` Markers)](02-foundations/reflection.md)
  - [Solver Mechanics & `-Znext-solver`](02-foundations/solver-mechanics.md)

# 03 — Macro & Builtins Compiler

- [Zero-`syn` Compiler Overview](03-macro/README.md)
  - [End-to-End Compiler Pipeline](03-macro/pipeline.md)
  - [Formal Surface Grammar](03-macro/surface-grammar.md)
  - [Lowering & Desugarings](03-macro/lowering.md)
  - [Exact Emitted Rust ABI](03-macro/emission.md)
  - [Builtins & Domain-Attached Macros](03-macro/builtins.md)

# 04 — Driver & Interactive DX Stack

- [Why `du-t3-driver` Exists](04-driver/README.md)
  - [Deep-Embedded `Program<'tcx>` IR](04-driver/program-ir.md)
  - [Phase 2A & 2B Verification Checks](04-driver/phase2-checks.md)
  - [Named `?name` Typed-Hole Engine](04-driver/typed-holes.md)
  - [Pretty Printer & `DttEmitter` (Phase 3)](04-driver/diagnostics-and-pretty.md)
  - [In-Process `WorkspaceService`, CLI, LSP & MCP](04-driver/service-lsp-mcp.md)

# 05 — Type Theory & Error Maps

- [Guide for Lean 4 / Agda / Coq / Idris Readers](05-type-theory/README.md)
  - [DTT Rosetta Stone](05-type-theory/rosetta-stone.md)
  - [Stable `rustc` Error-Code Map](05-type-theory/rustc-error-map.md)
  - [`[dtt]` Driver Diagnostics Map](05-type-theory/driver-diagnostics-map.md)

# 06 — System Architecture

- [End-to-End System Overview](06-architecture/README.md)
  - [Workspace Crate Dependency Graph](06-architecture/crate-graph.md)
  - [Full Compilation Lifecycle](06-architecture/compilation-lifecycle.md)
  - [Toolchain Pinning & `compat.rs` Boundary](06-architecture/toolchain-and-compat.md)
  - [Four-Layer Testing Strategy](06-architecture/testing-strategy.md)
