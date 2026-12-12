# 04 — `du-t3-driver` (`rustc_private` Pass & DX Stack)

Because `du-t3` compiles surface syntax straight to Rust traits, plain stable `rustc` is already a sound kernel — **but** raw trait-solver errors can expose lowered `_match_k` / `Arm*` / `Eval` machinery, and plain `rustc` has no built-in termination checker or interactive typed-hole assistant.

**`crates/du-t3-driver`** (shipping as the single unified **`cargo-du-t3`** binary behind `--features driver`, targeting Linux and macOS) solves both problems without touching kernel soundness:

1. **Preempts raw `rustc` noise** by running proactive Phase 1 / 2A / 2B checks inside `rustc_driver::Callbacks::after_expansion` — *before* `rustc`'s full `analysis` pass runs.
2. **Enforces totality and closed-world invariants** via Size-Change Termination (SCT) and closed-world `InferType`/`Gate` auditing.
3. **Powers an interactive dependent-type workflow** through deep-embedded named `?name` typed holes, speculative `fill-hole`, full-block `eval`, `show-definition`, `check-eq`, `suggest-arms`, an LSP server, and a 9-tool MCP server — all running **in-process** with zero subprocess JSON IPC and zero temporary files.

---

## High-Level Execution Phases

```mermaid
flowchart TD
    hook["<code>rustc_driver::Callbacks::after_expansion</code>"]
    p1["Phase 1: <code>program/</code><br/>10 global <code>Dtt::*</code> markers + <code>tcx.all_impls(Dtt::Expr)</code> → <code>Program&lt;'tcx&gt;</code> + <code>StdDefs</code>"]
    holes["<code>holes/</code> (7 modules)<br/>Deep-embedded <code>HoleInfo&lt;'tcx&gt;</code> on <code>Program&lt;'tcx&gt;.holes</code>"]
    p2a["Phase 2A: Structural &amp; Totality Checks<br/><code>abi_errors</code> · <code>exhaustiveness</code> · <code>arm_bounds</code> · <code>struct_lits</code> · <code>closed_world</code> · SCT · <code>holes</code>"]
    gate{"Phase 2A<br/>error-free?"}
    p2b["Phase 2B: Targeted Solver Checks<br/><code>solver.rs</code> (<code>InfCx</code>) + <code>def_eq.rs</code> (<code>tcx</code>-level <code>IsDefEq</code>)"]
    p3["<code>rustc</code> Trait Solver + Phase 3: <code>DttEmitter</code><br/>suppresses incidental cascades &amp; appends clean <code>[dtt]</code> notes"]
    abort(["Abort early with clean <code>[dtt]</code> errors"])

    hook --> p1
    p1 --> holes
    holes --> p2a
    p2a --> gate
    gate -- "Yes" --> p2b
    gate -- "No" --> abort
    p2b --> p3
```

---

## Pages in This Section

1. **[`program-ir.md`](program-ir.md)** — pure three-layer Phase 1 collection (`GlobalTraitCollect` over the 10 global `Dtt::*` markers, `ExprDecode` / `ExprView` over `Dtt::Expr`, `DriverCollect` entity tables), `StdDefs`, and typed-ID `Program<'tcx>`.
2. **[`phase2-checks.md`](phase2-checks.md)** — all 8 Phase 2A & 2B passes (`exhaustiveness`, `arm_bounds`, `struct_lits`, `closed_world`, `termination`, `holes`, `solver`, `def_eq`).
3. **[`typed-holes.md`](typed-holes.md)** — the 7-file `holes/` backwards-inference, meet-semilattice, and GADT-filtered suggestion engine.
4. **[`diagnostics-and-pretty.md`](diagnostics-and-pretty.md)** — `pretty.rs` term folding, structured `DttDiagnostic` / `DiagSink`, and Phase 3 `DttEmitter`.
5. **[`service-lsp-mcp.md`](service-lsp-mcp.md)** — single-binary `cargo-du-t3`, in-process `WorkspaceService`, `COMPILER_LOCK`, CLI queries, LSP, and 9-tool `rmcp` MCP server.
