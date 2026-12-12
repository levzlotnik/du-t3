# Pretty Printer & `DttEmitter` (Phase 3)

Even when a DTT failure surfaces from inside `rustc`'s own trait solver rather than Phase 2A/2B, `du-t3-driver` keeps diagnostics clean and readable through two components: **`pretty.rs`** and **`emitter.rs`**.

---

## 1. `DefId`-Driven DTT Pretty-Printer (`pretty.rs`)

`pretty.rs` (gated behind `--features driver`) translates internal `rustc` `Ty<'tcx>` and `TraitRef<'tcx>` values back into clean surface `du_t3::program!` syntax across all CLI, LSP, MCP, and snapshot outputs. Both `pretty_ty(tcx, prog, ty)` and `pretty_trait_ref(tcx, prog, tr)` operate **strictly** on `Program<'tcx>` `DefId` tables, `ExprKind` tags, and `StdDefs` — with **zero** string-based analysis and **zero** pure-string fallbacks:

| Lowered `rustc` Type / Projection | Recognition Mechanism | Pretty-Printed Surface Form |
|---|---|---|
| `du_t3_std::TNat::Succ<Succ<Zero>>` | `StdDefs::{tnat_zero, tnat_succ}` `DefId`s | `TNat::lit!(2)` (closed ground chains only) |
| `du_t3_std::TFin::FSucc<FZero<Zero>>` | `StdDefs::{tfin_fzero, tfin_fsucc}` `DefId`s | `TFin::lit!(1 below 2)` |
| `du_t3_std::TList::Cons<T, A, Nil<T>>` | `StdDefs::{tlist_nil, tlist_cons}` `DefId`s | `TList::lit![T; A]` |
| `du_t3_std::TVec::VCons<T, ..., A, VNil<T>>` | `StdDefs::{tvec_vnil, tvec_vcons}` `DefId`s | `TVec::lit![T; A]` |
| `<() as Callee::CanCall<A, B>>::Out` | `Program::can_call_out_to_owner` | `Callee::Call<A, B>` |
| `<Callee::App<A, B> as Eval>::__DttEvalOut` | `KernelDefs::eval_out_assoc` + `ExprKind::{ZfnApp, PiApp}` | `Callee::Call<A, B>` |
| `<V as TVec::HasElim<T>>::N` | `Program::has_elim_to_domain` | `V::N` |
| `<LocalCapture as ComputeBlock>::X` | `Program::compute_block_to_block` (`!= return_assoc`) | `X` |
| `<Arm as _match_k::Input>::P` | `Program::match_input_to_match` | `P` (`__Self` → `Self`) |
| `<zfn>::holes::<name>::Hole<Caps...>` | `ExprKind::Hole` | `?name` |
| `Dom::formation::AsType`, `Dom::intro::Ctor` | `clean_def_path` (strips `{formation, intro, elim, conv}`) | `Dom::AsType`, `Dom::Ctor` |

User-defined domains that happen to be named `Nat` or `List` outside `du_t3_std` are rendered faithfully as their exact constructors (`Nat::Succ<Nat::Zero>`, `List::Cons<...>`) rather than falsely folded into `lit!`.

---

## 2. Structured In-Memory Diagnostics (`diag.rs`)

`crates/du-t3-driver/src/diag.rs` defines a completely `rustc_private`-independent data model (`DttDiagnostic`, `DiagKind`, `Severity`, `SpanInfo`, `Suggestion`, `HoleInfoView`, `DiagSink`):

- **19 `DiagKind` variants**:
  `MissingMatchArm`, `DuplicateMatchArm`, `MissingAtb`, `WrongArmConstructor`, `ArmBoundMismatch`, `IncompleteStructLiteral`, `ClosedWorldViolation`, `SealPrivacy`, `NonTermination`, `LetBoundMismatch`, `ScrutineeTypeMismatch`, `StructFieldTypeMismatch`, `ReturnTypeMismatch`, `AssertEqMismatch`, `CallMismatch`, `InferTypeMismatch`, `SolverOverflow`, `TypedHole`, and `MalformedDomain`.
- **Zero-I/O collection**: `DiagSink` wraps an `Arc<Mutex<Vec<DttDiagnostic>>>` shared between the `rustc_driver` callback thread and the caller (`run_collecting`), eliminating subprocess stdout scraping and temp JSON files.

---

## 3. Phase 3 — `DttEmitter` (`emitter.rs`)

`DttEmitter` wraps `rustc`'s `AnnotateSnippetEmitter` (or `make_silent_snippet_emitter` during in-process `WorkspaceService` runs):

1. **Incidental suppression**: While Phase 2 checks probe malformed definitions, `with_incidental_suppressed` suppresses noisy non-`[dtt]` follow-up errors from expanded macro internals so the user sees only the crisp root cause.
2. **Residual classification**: If an error reaches `rustc`'s `analysis` pass directly (for instance a private `seal` access `E0603`, an external call mismatch, a non-body `IsDefEq` bound, or a solver overflow `E0275`), `DttEmitter` appends a concise `[dtt]` note and records a structured `DttDiagnostic` in `DiagSink` — without string-scraping or re-parsing `rustc`'s rendered type text (structured `expected` / `found` `IsDefEq` pretty-printing is handled directly in `TyCtxt<'tcx>` by Phase 2B `checks/def_eq.rs`).
3. **Snapshot stability**: Five blessed `.stderr` snapshots under `crates/du-t3-driver/tests/snapshots/` lock down exact CLI rendering for missing arms (`missing_arm_vec.stderr`), `IsDefEq` mismatches (`nonvacuity_wrong_assert_eq.stderr`), SCT non-termination (`sct_mutual_cycle.stderr`), missing ATBs (`missing_atb_vec.stderr`), and recursive `let`-bound `E0275` preemption (`bad_let_bound_recursive_preemption.stderr`).
