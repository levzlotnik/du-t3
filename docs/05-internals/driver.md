# Driver & Interactive DX Stack (`du-t3-driver`)

Plain stable `rustc` is already a sound kernel — **but** raw trait-solver errors can expose lowered `_match_k` / `Arm*` / `Eval` machinery, and plain `rustc` has no built-in termination checker or interactive typed-hole assistant.

**`crates/du-t3-driver`** (core verifier library) together with **`crates/du-t3-lsp`**, **`crates/du-t3-mcp`**, and **`crates/cargo-du-t3`** (shipping as the single unified **`cargo-du-t3`** binary behind `--features driver`, targeting Linux and macOS) sits cleanly above `rustc`:
1. Preempts raw `rustc` noise via proactive Phase 1 / 2A / 2B checks inside `rustc_driver::Callbacks::after_expansion`.
2. Enforces totality (Lee–Jones–Ben-Amram SCT) and closed-world invariants.
3. Powers CLI queries, named `?name` typed holes (`holes` / `fill-hole`), LSP, and the 10-tool MCP server **entirely in-process** with zero subprocess IPC and zero temp files.

---

## 1. Execution Phases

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

## 2. Deep-Embedded `Program<'tcx>` IR (`program/`)

Phase 1 transforms `TyCtxt<'tcx>` into an eagerly collected, cross-linked, **zero-`String`** compiler IR (`Program<'tcx>`). Every entity is represented strictly by `DefId`s, `Symbol`s, `Ty<'tcx>`, `Clause<'tcx>`, and strongly typed IDs — obtained exclusively from `rustc`'s trait system (`Dtt::ExprKind` + the 10 global `Dtt::*` markers), **never** by string-matching item, trait, or module names.

```mermaid
flowchart LR
    k["<code>collect/kernel.rs</code><br/><code>KernelDefs</code> (strictly <code>du_t3_core</code>)<br/>+ <code>StdDefs</code> (<code>du_t3::std</code>)"]
    t["Trait Layer: <code>collect/traits.rs</code><br/><code>GlobalTraitCollect</code> → 10 typed fields on <code>GlobalTraits</code>"]
    e["Expr Layer: <code>expr_kind.rs</code> + <code>expr_decode.rs</code><br/><code>ExprDecode</code> / <code>ExprView</code> → <code>ctx.exprs_of::&lt;E&gt;()</code>"]
    d["Entity Layer: <code>collect/{mod,domains,funcs}.rs</code><br/><code>DriverCollect&lt;'tcx&gt;</code> → 9 typed maps + <code>abi_errors</code>"]
    p["<code>Program&lt;'tcx&gt;</code><br/>Typed IDs + reverse <code>DefId</code> tables + <code>holes/</code>"]

    k --> t
    k --> e
    t --> d
    e --> d
    d --> p
```

1. **Kernel & Std bootstrap (`collect/kernel.rs`)**: `discover_kernel(tcx)` locates **`du_t3_core` strictly** (no fallback to `du_t3`) and resolves the 6 judgements, 10 global `Dtt::*` markers, and 17 `Dtt::ExprKind` tags. `discover_std_defs` resolves canonical `du_t3::std` `DefId`s for `TNat`, `TFin`, `TList`, and `TVec` so literal folding in `pretty.rs` never mis-folds unrelated user domains.
2. **Trait layer (`collect/traits.rs`)**: scans `compat::all_traits_in_crate_graph(tcx)` once and classifies subtraits via `explicit_supertrait_def_ids` into 10 statically typed fields on `GlobalTraits` (`AsTraitDef`, `MotiveDef`, `MatcherDef`, `HasElimDef`, `InterfaceDef`, `CanCallDef`, `ComputeBlockDef`, `MatchInputDef`, `ArmCheckDef`, `ReturnCheckDef`). Missing mandatory items (`Elim<M>` GAT or `__Return`) produce `Err(AbiError)`.
3. **Expr layer (`expr_kind.rs` + `expr_decode.rs`)**: all 17 `*Expr<'tcx>` structs implement `ExprDecode<'tcx>` and `ExprView<'tcx>`, decoding every `impl Dtt::Expr` entry directly from `raw_exprs` with zero trait-solver fallback.
4. **Entity layer (`collect/{mod,domains,funcs}.rs`)**: 9 pure `DriverCollect<'tcx>` tables index `ZenumId`, `ZstructId`, `DeclZfnId`, `ZfnId`, `MatchId`, `BlockId`, `StructLitId`, `AttachmentId`, and `HoleId`. Every domain requires non-`Option` `as_trait`, `motive_trait`, `matcher_trait`, `has_elim`, and `elim_assoc` — omitting any emits `DiagKind::MalformedDomain`.
5. **Kernel meta-domain filtering**: `Dtt::ExprKind` stays in `prog.zenums` and `prog.gate_to_domain` so sealing/eliminator checks cover it too, while `Program::is_kernel_meta_domain` hides it from user-facing `list_program` / `suggest_arms` / hole suggestions.

---

## 3. Phase 2A & 2B Verification Checks (`checks/`)

`checks::run_all(tcx, prog, sink)` first emits any Phase 1 `prog.abi_errors` (`MalformedDomain`), then runs 6 Phase 2A structural passes unconditionally; if Phase 2A is error-free, Phase 2B runs 2 targeted solver passes:

| Pass | Phase | Responsibility |
|---|---|---|
| `exhaustiveness.rs` | 2A | Missing arms (`MissingMatchArm` + paste-ready `ctor_skeleton`), duplicate arms (`DuplicateMatchArm`), wrong domain ctor (`WrongArmConstructor`), missing GADT ATB index bindings (`MissingAtb`) |
| `arm_bounds.rs` | 2A | Compares arm pattern-variable bounds against constructor parameter bounds (`ArmBoundMismatch`) |
| `struct_lits.rs` | 2A | Verifies every required (non-defaulted) `type`/`const`/`fn` on `Dom::Interface` is present in `_struct_k::Carrier` (`IncompleteStructLiteral`) |
| `closed_world.rs` | 2A | Audits `infer_type_impls` and `local_gate_impls` against unauthorized `InferType`/`Gate`/`Sealed` impls (`ClosedWorldViolation`) |
| `termination.rs` | 2A | Inter-procedural Lee–Jones–Ben-Amram Size-Change Termination over constructor structural descent (`NonTermination` + cycle trace); skips edges through unfinished `?name` holes |
| `holes.rs` | 2A | Emits `DiagKind::TypedHole` at each `?name` span with full `HoleInfoView` (`site`, `context`, `goal`, `suggestions`) |
| `solver.rs` | 2B | Targeted `InfCx` (`TypingMode::non_body_analysis()`) checks on `let` bounds (`LetBoundMismatch`), expression scrutinees (`ScrutineeTypeMismatch`), struct fields (`StructFieldTypeMismatch`), and return bounds (`ReturnTypeMismatch`, `CallMismatch`, `SolverOverflow`) |
| `def_eq.rs` | 2B | Walks HIR call sites (free functions, inherent methods via `unify_inherent_impl_args`, trait assoc fns) with `IsDefEq` bounds, lowers concrete args via `lower_hir_ty` without body `typeck` (zero `.long-type-*.txt` side effects), normalizes both sides, and emits `AssertEqMismatch` with pretty `expected` vs `found` terms |

---

## 4. Named `?name` Typed-Hole Engine (`holes/`)

The 7-file `holes/` engine runs in Phase 1 and stores pure `'tcx` `HoleInfo<'tcx>` entries directly on `Program<'tcx>.holes`:

```mermaid
flowchart LR
    expr["<code>Dtt::ExprKind::Hole</code><br/><code>&lt;Owner::AsTerm, Enclosing&gt;</code>"]
    site["<code>site.rs</code><br/>7 structural <code>HoleSite</code> kinds"]
    ctx["<code>context.rs</code><br/>in-scope bindings &amp; bounds"]
    infer["<code>infer.rs</code><br/>backwards obligation walk"]
    lat["<code>lattice.rs</code><br/><code>rustc</code>-solver meet-semilattice"]
    sug["<code>suggest.rs</code><br/><code>in_scope</code> · GADT ctors · <code>zfns</code>"]
    view["<code>view.rs</code> + <code>pretty.rs</code><br/>serializable <code>HoleInfoView</code>"]

    expr --> site --> infer --> lat --> sug --> view
    expr --> ctx --> infer
    ctx --> sug
    lat --> view
    site --> view
    ctx --> view
```

1. **`site.rs`**: maps `Enclosing`'s `IsHoleEnclosingKind` directly to `zfn_body`, `match_arm`, `match_scrutinee`, `let_rhs` / `block_tail`, or `struct_field` / `struct_type_arg`.
2. **`context.rs`**: collects ambient lifetimes and type parameters in declaration order from `Enclosing`'s generics and `explicit_predicates_of`, reducing each binding's bounds via `lattice.rs`.
3. **`infer.rs`**: walks obligations backwards from the enclosing return/field/`let` bound through constructors (`unique_impl_obligations`) and `zfn`/Pi calls into **direct** obligations on `?name` plus **indirect** super-expression obligations (`CanCall`, `IsDefEq`).
4. **`lattice.rs`**: uses `rustc`'s own trait solver (`compat::predicate_must_hold` in `elaborated_param_env`) to reduce redundant supertraits to maximal elements only.
5. **`suggest.rs`**: queries `rustc`'s solver for `in_scope` matches, **GADT-filtered** constructors (plus `zstruct` inline skeletons and compatible attached `decl zfn` lambdas), and matching `zfn` templates.
6. **`view.rs`**: projects `HoleInfo<'tcx>` through `pretty.rs` into the `rustc_private`-free `HoleInfoView`.

---

## 5. `DefId`-Driven Pretty Printer (`pretty.rs`) & Phase 3 `DttEmitter` (`emitter.rs`)

### `pretty.rs`

Translates `Ty<'tcx>` and `TraitRef<'tcx>` back into surface `du_t3::program!` syntax strictly via `Program<'tcx>` `DefId` tables, `ExprKind`, and `StdDefs` (never string-guessing user domain names):
- Canonical `du_t3::std` `TNat`, `TFin`, `TList`, `TVec` chains fold into `TNat::lit!(n)`, `TFin::lit!(i below n)`, `TList::lit![...]`, `TVec::lit![...]`.
- `<() as Callee::CanCall<...>>::Out` and `<Callee::App<...> as Eval>::__DttEvalOut` fold into `Callee::Call<...>`.
- `<V as HasElim>::Idx`, `<LocalCapture as ComputeBlock>::X`, `<Arm as Input>::P`, and `Hole<Caps...>` fold into `V::Idx`, `X`, `P` (`__Self` → `Self`), and `?name`.
- `clean_def_path` strips `{formation, intro, elim, conv}` so paths print as `Dom::AsType` and `Dom::Ctor`.

### `diag.rs` & `DttEmitter`

- `diag.rs` defines the `rustc_private`-free wire model (19 `DiagKind` variants + in-memory `DiagSink`).
- `DttEmitter` wraps `AnnotateSnippetEmitter` (or `make_capturing_snippet_emitter` during `WorkspaceService` queries): suppresses incidental cascades during Phase 2 probes, classifies residual `analysis` errors (`E0603` seal privacy, `E0275` solver overflow, external call mismatches), and appends concise `[dtt]` notes.
- Five blessed `.stderr` snapshots under `crates/cargo-du-t3/tests/snapshots/` lock down exact CLI rendering:
  1. `missing_arm_vec.stderr` (missing arm + suggestion)
  2. `nonvacuity_wrong_assert_eq.stderr` (pretty `IsDefEq` diff)
  3. `sct_mutual_cycle.stderr` (mutual SCT cycle trace)
  4. `missing_atb_vec.stderr` (missing GADT ATB binding)
  5. `bad_let_bound_recursive_preemption.stderr` (recursive `let`-bound `E0275` preemption)

---

## 6. Single-Binary `cargo-du-t3`, `WorkspaceService`, LSP & MCP

- **Self-dispatching `cargo-du-t3` (`crates/cargo-du-t3/src/cli/`)**: acts as both user CLI (`check|test|build|clippy|doc|run`, 9 direct `--json` query commands, `init`, `doctor`, `lsp`, `mcp`) and `RUSTC_WORKSPACE_WRAPPER` (`exec`ing real `rustc` on probes/proc-macros/non-`du-t3` crates and calling `du_t3_driver::run` in-process with `--cfg du_t3_driver` on `du-t3` crates).
- **In-process `WorkspaceService` (`crates/du-t3-driver/src/service/`)**:
  - `context.rs`: resolves Cargo metadata, builds dependencies into an isolated `<target>/du-t3-service` target dir, and tracks `manifest_stamp`, `lock_stamp`, workspace dep dirs, and `dep_stamps` for automatic cache invalidation. The dependency build (`deps.rs`) streams `cargo check --message-format=json` and stops the nested Cargo the moment every direct dependency artifact — plus the target's `build-script-executed` when it has a `build.rs` — has been observed, forwarding the build script's `cfg` values into `rustc_args`.
  - `process.rs`: every nested Cargo invocation runs in its own Unix process group under a wall-clock deadline (`DU_T3_CARGO_TIMEOUT_SECS`), with concurrent stdout/stderr drains (64 KiB UTF-8-safe tails), a SIGTERM/SIGKILL group-kill watchdog, and guaranteed reaping — a wedged Cargo can never hang the service.
  - `COMPILER_LOCK` + bounded `try_lock_compiler` acquisition (`DU_T3_LOCK_TIMEOUT_SECS`, poisoned-lock recovery, explicit `service busy` errors) + 16 MB worker threads + in-memory `FileLoader` overlays power live unsaved editor buffers, speculative `fill-hole` splices, and synthetic query probes.
  - `query.rs` (`QueryCallbacks`): when Phase 2A/2B reports zero DTT errors, returns `Compilation::Continue` from `after_expansion` and finalizes `ok`/`has_rustc_errors` in **`after_analysis`**, capturing full Fluent-rendered `rustc` errors via `compat::make_capturing_snippet_emitter` into `CheckCrateResult::rustc_errors` (so `check_crate` and `fill_hole` catch plain Rust `E0308`/`E0311` errors too). `eval` and `check_eq` query probes emit `use crate as <crate_name>;` so both `crate::...` and `<crate_name>::...` imports work cleanly.
  - `source.rs`: exact doc-comment + balanced-body extraction (`show_definition`) and exact span byte-splicing (`fill_hole`, writing to disk only when `apply == true && typechecks == true`).
- **LSP (`crates/du-t3-lsp`)**: built on `lsp-server` + `lsp-types` over stdio with UTF-16 ↔ char column conversion (`publishDiagnostics`, `hover`, `inlayHint`, `codeAction`).
- **MCP (`crates/du-t3-mcp`)**: built on `rmcp` v3 over stdio (`tokio::task::spawn_blocking` → `WorkspaceService`) exposing all 10 DTT tools under the server name `du_t3_mcp`, every tool wrapped in a wall-clock deadline (`DU_T3_MCP_TIMEOUT_SECS` for the fast in-process tools, `DU_T3_CARGO_CHECK_TIMEOUT_SECS` + 5s margin for `cargo_check_full`).
