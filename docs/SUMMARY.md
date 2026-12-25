# Summary

[Introduction](README.md)

# Part I — Getting Started

- [Installation & Project Setup](01-getting-started/installation.md)
- [Your First `du_t3::program!`](01-getting-started/quickstart.md)
- [Mental Model: Traits as Dependent Types](01-getting-started/mental-model.md)

# Part II — The `du_t3::program!` Language

- [Inductive Types, GADTs & Stateful `zenum`](02-language/zenum.md)
- [Recursion Patterns & Guaranteed Termination](02-language/recursion-and-termination.md)
- [Dependent Records (`zstruct`)](02-language/zstruct.md)
- [Functions & Compute Blocks (`zfn`)](02-language/zfn.md)
- [Higher-Order Functions & Pi Signatures (`decl zfn`)](02-language/pi-and-attachments.md)
- [Runtime Interop, Lifetimes & `AsDynTrait`](02-language/runtime-and-dyn.md)
- [Standard Library (`du_t3::std`) & Domain Macros](02-language/std-and-macros.md)

# Part III — Practical Patterns & Flagship Showcases

- [Practical DTT Design Patterns](03-patterns-and-examples/patterns.md)
- [Showcase: Zero-Overhead Strided Tensors (`examples/tensor`)](03-patterns-and-examples/example-tensor.md)
- [Showcase: Statically Typed Columnar Table (`examples/registry`)](03-patterns-and-examples/example-registry.md)

# Part IV — Tooling & Interactive Workflows

- [`cargo-du-t3` CLI & Build Wrapper](04-tooling/cli.md)
- [Typed-Hole Driven Development (`?name`)](04-tooling/typed-holes.md)
- [Editor LSP & AI-Agent MCP Workflow](04-tooling/lsp-and-mcp.md)
- [Containerized OpenCode Coder (`docker/coder`)](04-tooling/docker-coder.md)
- [Reading Diagnostics & Troubleshooting](04-tooling/troubleshooting.md)

# Part V — Internals & Architecture

- [Kernel & Trait-Solver Foundations](05-internals/foundations.md)
- [Macro & Builtins Compiler](05-internals/macro-compiler.md)
- [Driver & Interactive DX Stack](05-internals/driver.md)
- [Type Theory Rosetta Stone & Error Maps](05-internals/type-theory-and-errors.md)
- [System Architecture & Testing](05-internals/architecture.md)
