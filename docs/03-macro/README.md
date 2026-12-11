# 03 — `du-t3-macros` & `du-t3-builtins` Compiler

`crates/du-t3-macros` (re-exported as `du_t3::program!`) and `crates/du-t3-builtins` (`builtin_nat_lit!`, `builtin_fin_lit!`) form the entire surface-syntax compiler of `du-t3`.

---

## Design Principles

1. **Zero `syn`**: Both crates depend solely on `proc-macro2` and `quote`. A custom recursive-descent parser over `proc_macro2::TokenTree` keeps compile times fast, avoids `syn`'s Rust-expression grammar fighting DTT syntax (such as `?name` holes, `=> !` impossible arms, ATB `N: TNat::AsTrait = V::N` bindings, and `impl Fn<...> as Sig<...>(...);`), and gives exact spanned `compile_error!` diagnostics.
2. **Untrusted translator**: `du-t3-macros` performs **no** type checking — it only validates surface syntax, scope/hole naming hygiene, and structural lowering invariants, leaving all soundness proofs to `rustc`'s trait solver.
3. **Zero hard dependency on `du-t3`**: `du-t3-macros` mints tokens referencing the kernel judgements (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`, `Dtt`, `Unit`, `Void`) via the user's `du_t3::setup!();` import (`use ::du_t3::prelude::*;`). `du-t3` is only a `dev-dependency` for doctests.
4. **Self-contained lint hygiene**: Every top-level emitted module carries `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` (from `emit::render::module_allow`), so user crates never need crate-level `#![allow(...)]`.
5. **Strict modular boundaries**: 64 focused `.rs` files (every file strictly under 1000 LoC) separated cleanly into `tokens`, `syntax`, `parse`, `analyze`, `ir`, `lower`, `emit`, `convention`, and `diagnostics`.

---

## Pages in This Section

1. **[`pipeline.md`](pipeline.md)** — the 7-stage compiler pipeline and module dependency boundaries.
2. **[`surface-grammar.md`](surface-grammar.md)** — formal grammar of `du_t3::program!`.
3. **[`lowering.md`](lowering.md)** — desugarings for `_match_k`, `_block_k`, `_struct_k`, `holes::<name>`, and `adapters::pi_<hash>`.
4. **[`emission.md`](emission.md)** — exact Rust modules emitted for `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl Dom`, and attachments.
5. **[`builtins.md`](builtins.md)** — `du-t3-builtins` (`builtin_nat_lit!`, `builtin_fin_lit!`) and authoring custom `$crate`-relative domain macros.
