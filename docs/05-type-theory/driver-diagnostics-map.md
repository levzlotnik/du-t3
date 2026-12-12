# `[dtt]` Driver Diagnostics Map

When compiling under **`cargo-du-t3`**, all 19 structured `DiagKind` variants in [`crates/du-t3-driver/src/diag.rs`](../../crates/du-t3-driver/src/diag.rs) surface clean `[dtt]` diagnostics (in terminal stderr, `--json` CLI output, LSP `publishDiagnostics`, and MCP `check_crate`) — preempting raw macro-expanded `rustc` noise.

---

## Complete `DiagKind` Table

| `DiagKind` (`snake_case`) | Phase | Underlying `rustc` Error Preempted | Structured Payload / Automated Fix |
|---|---|---|---|
| `malformed_domain` | 1 / 2A (`program` / `checks`) | Missing eliminator / `__Return` ABI violation | Rejects domains lacking mandatory `AsTrait`/`Motive`/`Matcher`/`HasElim`/`Elim` or `ComputeBlock` lacking `__Return` |
| `missing_match_arm` | 2A (`exhaustiveness`) | `E0046` on `_match_k::Matcher` | Paste-ready missing arm snippet (`suggest_arms` + LSP quick-fix) |
| `duplicate_match_arm` | 2A (`exhaustiveness`) | `E0119` conflicting impl | Names duplicated constructor and both arm spans |
| `missing_atb` | 2A (`exhaustiveness`) | `E0277` / `E0271` / `E0275` | Lists every missing ATB index binding (`Idx: Bound = Scrut::Idx`) |
| `wrong_arm_constructor` | 2A (`exhaustiveness`) | `E0407` / `E0046` | Identifies domain mismatch between arm ctor and scrutinee |
| `arm_bound_mismatch` | 2A (`arm_bounds`) | `E0271` / `E0277` on `impl Matcher` | `expected` constructor bound vs `found` pattern bound |
| `incomplete_struct_literal` | 2A (`struct_lits`) | `E0046` on `_struct_k::Carrier` | Lists every missing required (non-defaulted) `type`/`const`/`fn` |
| `closed_world_violation` | 2A (`closed_world`) | Uncaught `InferType` forgery / `E0277` | Rejects rogue `InferType`, `Gate`, or `Sealed` impls on sealed domains |
| `non_termination` | 2A (`termination`) | `E0275` solver overflow at call sites | Lee–Jones–Ben-Amram SCT cycle trace in `notes` (skips `?hole` edges) |
| `typed_hole` | 2A (`holes`) | `E0277: Hole: Eval` | Full `HoleInfoView` (`site`, `context`, `goal.direct`/`indirect`, `suggestions`) + LSP quick-fixes + `fill-hole` |
| `let_bound_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `_block_k` | Pretty `expected` bound vs `found` `let` RHS type |
| `scrutinee_type_mismatch` | 2B (`solver`) | `E0277` (`HasElim` unsatisfied) | Pretty `expected` domain `AsTrait` vs `found` scrutinee type |
| `struct_field_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `Interface` | Pretty `expected` field bound vs `found` RHS type |
| `return_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `Eval` / `ArmCheck` | Pretty `expected` return bound vs `found` body/arm result |
| `assert_eq_mismatch` | 2B (`def_eq`) & 3 (`emitter`) | `E0271` on `IsDefEq` | Pretty normalized `expected` vs `found` terms (`TNat::lit!(5)` vs `TNat::lit!(4)`) |
| `call_mismatch` | 2B (`solver`) & 3 (`emitter`) | `E0277` / `E0271` on `CanCall`/`ReturnCheck` | Pretty-printed failing call or attachment obligation |
| `infer_type_mismatch` | 3 (`emitter`) | `E0271` on `InferType::Type` | Pretty-printed `AsType` mismatch |
| `seal_privacy` | 3 (`emitter`) | `E0603` private `seal` module | Clean explanation of domain closure |
| `solver_overflow` | 2B (`solver`) & 3 (`emitter`) | `E0275` recursion limit | Surfaces which DTT term overflowed evaluation |
