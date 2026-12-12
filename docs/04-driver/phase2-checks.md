# Phase 2A & 2B Verification Checks (`checks/`)

`checks::run_all(tcx, prog, sink)` runs inside `Callbacks::after_expansion` before `rustc`'s main `analysis` pass. Every check operates strictly on `Program<'tcx>` `DefId` tables and `ExprKind` trees — never by string-matching trait or struct names. Phase 2A first emits any Phase 1 `prog.abi_errors` (`DiagKind::MalformedDomain` — for example a domain missing `HasElim`, `Motive`, `Matcher`, or `AsTrait`, or a `ComputeBlock` missing `__Return`), then runs all 6 structural passes unconditionally; if Phase 2A emits zero errors, Phase 2B runs targeted `InfCx` solver and `IsDefEq` checks.

---

## Phase 2A — Structural & Totality Passes

### 1. `exhaustiveness.rs` — Match Exhaustiveness, Duplicates & ATB Indices
- Verifies every local `_match_k` covers all constructors of its scrutinee domain (`MissingMatchArm` with a paste-ready `ctor_skeleton` suggestion), has no repeated constructor (`DuplicateMatchArm`), names only constructors belonging to the scrutinee domain (`WrongArmConstructor`), and explicitly binds every ATB index on indexed GADTs (`MissingAtb`).

### 2. `arm_bounds.rs` — Strict Constructor Arm Field Bounds
- Compares every pattern variable's declared bound on `_match_k::Arm{Ctor}` against the constructor's actual parameter bounds (`ArmBoundMismatch`), preempting opaque `E0271` / `E0277` errors on `impl Matcher`.

### 3. `struct_lits.rs` — Inline `zstruct` Literal Completeness
- Compares the items provided by each `_struct_k::Carrier` against the required (non-defaulted) `type`, `const`, and `fn` items on `Dom::Interface`, emitting `IncompleteStructLiteral` naming every missing item.

### 4. `closed_world.rs` — Closed-World Sealing Audit
- Scans `prog.infer_type_impls` and `prog.local_gate_impls` to ensure no local user type forges `impl InferType` targeting a sealed DTT domain's `AsType` or attempts an unauthorized `Gate` / `seal::Sealed` implementation (`ClosedWorldViolation`).

### 5. `termination.rs` — Size-Change Termination (SCT)
- Builds the inter-procedural call graph across all local `zfn`s (including mutual recursion), tracks structural parameter descent across constructor pattern unpacking (`Succ<P>` < `N`, `Cons<H, T>` < `L`, `VCons<K, H, T>` < `V`), computes the transitive closure of size-change matrices (Lee–Jones–Ben-Amram SCT), and rejects any idempotent loop without a strictly descending parameter (`NonTermination`) with the exact cycle trace in `notes`.
- **Hole-aware**: recursive edges that pass through an unfinished `?name` hole are skipped so incomplete functions can still be inspected iteratively without false termination alarms.

### 6. `holes.rs` — Named Typed Hole Diagnostics
- Emits a structured `DiagKind::TypedHole` error at every `?name`'s exact source span, carrying its inferred `goal.direct` / `goal.indirect`, `site`, `context`, and `suggestions` so users see crisp hole reports instead of raw `E0277: Hole: Eval` noise.

---

## Phase 2B — Targeted `InfCx` Solver & `IsDefEq` Passes

When Phase 2A succeeds cleanly, Phase 2B evaluates DTT obligations directly through `compat::check_predicate` / `compat::eval_normalize` (using `TypingMode::non_body_analysis()`):

### 7. `solver.rs` — Return, `let`, Scrutinee & Struct Field Bounds
- Checks each `ComputeBlock` `let` RHS against its declared bound (`LetBoundMismatch`), expression scrutinees against `Dom::HasElim` (`ScrutineeTypeMismatch`), `zstruct` literal field RHSs (`StructFieldTypeMismatch`), and `zfn` / `Arm{Ctor}` return expressions against `RetBound` (`ReturnTypeMismatch`, `CallMismatch`, `SolverOverflow`).

### 8. `def_eq.rs` — Real `tcx`-Level `IsDefEq` Verification
- Walks HIR bodies for calls to free functions, inherent methods (`compat::unify_inherent_impl_args`), and trait associated functions carrying `L: IsDefEq<R>` bounds.
- Lowers concrete call-site generic arguments via `compat::lower_hir_ty` (without invoking body `typeck` so no incidental `.long-type-*.txt` files are created), normalizes both `<L as Eval>::__DttEvalOut` and `<R as Eval>::__DttEvalOut`, and emits `AssertEqMismatch` with pretty-printed `expected` vs `found` terms whenever the two normal forms differ!
