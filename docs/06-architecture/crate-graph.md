# Workspace Crate Dependency Graph

The workspace (`resolver = "3"`, `edition = "2024"`, `MIT OR Apache-2.0`) is layered cleanly so library crates remain 100% stable pure Rust while `rustc_private` stays strictly isolated inside `du-t3-driver` behind `--features driver`.

---

## Dependency DAG

```mermaid
flowchart TD
    core["<code>du-t3-core</code><br/>(zero deps, hand-written kernel)"]
    macros["<code>du-t3-macros</code><br/>(<code>proc-macro2</code> + <code>quote</code>, no <code>syn</code>)"]
    builtins["<code>du-t3-builtins</code><br/>(<code>proc-macro2</code> + <code>quote</code>, no <code>syn</code>)"]
    std["<code>du-t3-std</code><br/>(<code>TBool</code>, <code>TNat</code>, <code>TFin</code>, <code>TList</code>, <code>TVec</code>, <code>TFn</code>...)"]
    facade["<code>du-t3</code><br/>(single user-facing facade)"]
    corpus["<code>du-t3-corpus</code><br/>(pass + 57 UI fail fixtures, <code>publish=false</code>)"]
    examples["<code>examples/*</code><br/>(<code>tensor</code>, <code>protocol</code>, <code>bytecode</code>, <code>registry</code>)"]
    driver["<code>du-t3-driver</code><br/>(bin: <code>cargo-du-t3</code>, <code>--features driver</code>)"]

    core --> std
    macros --> std
    builtins --> std
    core --> facade
    macros --> facade
    builtins --> facade
    std -. "default feature: <code>std</code>" .-> facade

    facade --> corpus
    facade --> examples
    facade --> driver
```

---

## Crate Inventory

| Crate | Path | Published? | Stability | Role |
|---|---|---|---|---|
| `du-t3-core` | `crates/du-t3-core` | Yes | 100% stable (`no_std`-compatible) | 6 judgement traits (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`), 10 global `Dtt::*` marker supertraits, `Unit`, `Void`, 17-ctor `Dtt::ExprKind`, `prelude`, `#[cfg(test)]` `teeth.rs` |
| `du-t3-macros` | `crates/du-t3-macros` | Yes | 100% stable (zero `syn`) | 64-module `program!` proc-macro compiler |
| `du-t3-builtins` | `crates/du-t3-builtins` | Yes | 100% stable (zero `syn`) | `builtin_nat_lit!`, `builtin_fin_lit!` proc-macros |
| `du-t3-std` | `crates/du-t3-std` | Yes | 100% stable | `TBool`, `TNat`, `TOrdering`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn` + `lit!` + `Reify` |
| `du-t3` | `crates/du-t3` | Yes | 100% stable | Single user-facing facade re-exporting core, macros, builtins, `std` (default feature), `setup!()`, and opt-in `require-driver` |
| `du-t3-driver` | `crates/du-t3-driver` | Yes | Library stable (`diag`); bin + `pretty`/`program`/`holes`/`checks`/`service` require `--features driver` (`rustc_private`, Unix) | Pure 3-layer `Program<'tcx>` (`GlobalTraits`, `ExprDecode`, `DriverCollect`, `StdDefs`), `holes/`, Phase 2A/2B, `DttEmitter`, `WorkspaceService`, single `cargo-du-t3` binary (CLI/LSP/MCP) |
| `du-t3-corpus` | `crates/du-t3-corpus` | `false` | 100% stable | End-to-end passing corpus + 57-fixture failing UI test harness |
| `du-t3-example-*` | `examples/{tensor,protocol,bytecode,registry}` | `false` | 100% stable | Four flagship showcase crates depending solely on `du-t3` |
