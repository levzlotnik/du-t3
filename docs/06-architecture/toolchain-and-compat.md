# Toolchain Pinning & `compat.rs` Isolation Boundary

---

## 1. Toolchain Pin (`rust-toolchain.toml`)

The repository pins a single exact Rust release in [`../../rust-toolchain.toml`](../../rust-toolchain.toml):

```toml
[toolchain]
channel = "1.99.1"
components = ["rustc-dev", "rust-src"]
```

- **Library crates (`du-t3-core`, `du-t3-macros`, `du-t3-builtins`, `du-t3-std`, `du-t3`, `du-t3-corpus`, `examples/*`)** compile on **100% stable Rust** with zero unstable features and zero `rustc_private` dependencies.
- **`du-t3-driver`** compiles its `rustc_private`-free data-model library (`diag.rs`) on stable Rust by default; enabling `--features driver` turns on `rustc_private`, `pretty.rs`, `program/`, `holes/`, `checks/`, `service/`, `rmcp`, `lsp-server`, and the `cargo-du-t3` binary (`RUSTC_BOOTSTRAP=1`).
- **Platform support**: Library crates are platform-independent; `cargo-du-t3` targets **Linux and macOS (Unix)** (using `unix::process::CommandExt::exec` for zero-overhead wrapper passthrough).

Verify your active toolchain and components anytime via:[^linux-linker]

```bash
cargo du-t3 doctor
```

---

## 2. The `compat.rs` Isolation Boundary

Internal `rustc_private` APIs change between Rust releases (`Ty::new_projection`, `TypingMode`, `AnnotateSnippetEmitter`, `clauses_of`, HIR lowering, etc.). To keep upgrades mechanical and localized, **`crates/du-t3-driver/src/compat.rs`** quarantines all version-sensitive `rustc_*` calls behind a small, uniform facade:

- **Type & predicate queries**: `type_of`, `impl_trait_ref`, `predicates_of`, `explicit_predicates_of`, `explicit_supertrait_def_ids`, `instantiate_clause`, `item_bounds`, `param_env`, `explicit_param_env`, `elaborate_clauses`, `elaborated_param_env`
- **Solver & normalization**: `check_predicate`, `predicate_must_hold`, `normalize_ty`, `eval_normalize`, `unique_impl_obligations`, `unify_inherent_impl_args`
- **Crate, trait, module & HIR helpers**: `find_crate`, `all_traits_in_crate_graph`, `module_children`, `find_child`, `find_child_mod`, `local_impls_in_mod`, `assoc_items`, `assoc_item_has_default`, `impl_assoc_type`, `impl_assoc_type_by_def`, `lower_hir_ty`, `append_hir_args`
- **Diagnostics**: `make_snippet_emitter`, `make_silent_snippet_emitter`, `diag_plain_text`

All other driver modules (`program/`, `holes/`, `checks/`, `emitter.rs`, `service/`) program against `compat.rs`, so bumping `rustc` requires editing one concentrated file (and prepares cleanly for a future multi-version `compat/rustc_<range>.rs` matrix in Phase 5.2).

---

## 3. `-Znext-solver` Posture

`du-t3` treats Rust's next-generation trait solver (`-Znext-solver`) as a first-class verification target in CI (`.github/workflows/ci.yml`), ensuring emitted ABI traits, elaborated ATBs, and `IsDefEq` witnesses remain forward-compatible as `rustc` migrates to the next solver by default.

[^linux-linker]: On Linux systems where the default `cc` uses a different glibc than rustup's `librustc_driver.so`, pass `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc` when building `du-t3-driver --features driver`.
