# Pretty Printer & `DttEmitter` (Phase 3)

Even when a DTT failure surfaces from inside `rustc`'s own trait solver rather than Phase 2A/2B, `du-t3-driver` never dumps raw macro internals onto the user. Two components make every diagnostic readable: **`pretty.rs`** and **`emitter.rs`**.

---

## 1. DTT Term Pretty-Printer (`pretty.rs`)

`pretty.rs` translates internal `rustc` `Ty<'tcx>` and `DefId` paths back into clean surface `du_t3::program!` syntax across all CLI, LSP, MCP, and snapshot outputs:

| Lowered `rustc` Type / Projection | Pretty-Printed Surface Form |
|---|---|
| `du_t3::std::TNat::Succ<Succ<Zero>>` | `TNat::lit!(2)` (Peano folding on closed ground chains) |
| `TFin::FSucc<FZero<Zero>>` | `TFin::lit!(1 below 2)` |
| `TList::Cons<T, A, Cons<T, B, Nil<T>>>` | `TList::lit![T; A, B]` |
| `TVec::VCons<T, ..., A, VNil<T>>` | `TVec::lit![T; A]` |
| `<() as Callee::CanCall<A, B>>::Out` | `Callee::Call<A, B>` |
| `<Callee::App<A, B> as Eval>::__DttEvalOut` | `Callee::Call<A, B>` |
| `<V as TVec::HasElim<T>>::N` | `V::N` |
| `Dom::formation::AsType`, `Dom::intro::Ctor` | `Dom::AsType`, `Dom::Ctor` (strips internal ABI segments) |
| `<zfn>::holes::<name>::Hole<Caps...>` | `?name` |

---

## 2. Structured In-Memory Diagnostics (`diag.rs`)

`crates/du-t3-driver/src/diag.rs` defines a completely `rustc_private`-independent data model (`DttDiagnostic`, `DiagKind`, `Severity`, `SpanInfo`, `Suggestion`, `HoleInfoView`, `DiagSink`):

- **18 `DiagKind` variants**:
  `MissingMatchArm`, `DuplicateMatchArm`, `MissingAtb`, `WrongArmConstructor`, `ArmBoundMismatch`, `IncompleteStructLiteral`, `ClosedWorldViolation`, `SealPrivacy`, `NonTermination`, `LetBoundMismatch`, `ScrutineeTypeMismatch`, `StructFieldTypeMismatch`, `ReturnTypeMismatch`, `AssertEqMismatch`, `CallMismatch`, `InferTypeMismatch`, `SolverOverflow`, and `TypedHole`.
- **Zero-I/O collection**: `DiagSink` wraps an `Arc<Mutex<Vec<DttDiagnostic>>>` shared between the `rustc_driver` callback thread and the caller (`run_collecting`), eliminating subprocess stdout scraping and temp JSON files.

---

## 3. Phase 3 — `DttEmitter` (`emitter.rs`)

`DttEmitter` wraps `rustc`'s `AnnotateSnippetEmitter` (or `make_silent_snippet_emitter` during in-process `WorkspaceService` runs):

1. **Preemption**: When Phase 2A or 2B has already reported structured `[dtt]` errors for a crate, `DttEmitter` suppresses noisy downstream raw `rustc` follow-up errors from expanded macro internals so the user sees only the crisp root cause.
2. **Residual translation**: If an error reaches `rustc` directly (for instance a `IsDefEq` mismatch in a complex generic Rust function, a private `seal` access `E0603`, or a solver overflow `E0275`), `DttEmitter` classifies the `DiagInner`, strips ABI noise with `pretty.rs`, emits a clean `[dtt]` diagnostic, and records it in `DiagSink`.
3. **Snapshot stability**: Five blessed `.stderr` snapshots under `crates/du-t3-driver/tests/snapshots/` lock down exact CLI rendering for missing arms, `IsDefEq` mismatches, SCT non-termination, missing ATBs, and incomplete struct literals.
