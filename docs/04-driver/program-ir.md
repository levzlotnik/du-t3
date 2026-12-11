# Deep-Embedded `Program<'tcx>` IR (`program/`)

Phase 1 (`crates/du-t3-driver/src/program/`) transforms `TyCtxt<'tcx>` into an eagerly collected, cross-linked, **zero-`String`** compiler IR (`Program<'tcx>`). Every entity inside `Program<'tcx>` is represented by `DefId`s, `Symbol`s, `Ty<'tcx>`, `Clause<'tcx>`, and strongly typed IDs — string rendering happens strictly at the outer view/diagnostic boundary (`pretty.rs`, `holes/view.rs`, `service/extract.rs`).

---

## 1. Single-Pass Collection Over `tcx.all_impls(Dtt::Expr)`

`Program::collect(tcx)` locates `du_t3_core` (either directly or re-exported through `du_t3`), resolves `KernelDefs` (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`, and all 17 `Dtt::ExprKind` constructors), and executes **one pass** over `tcx.all_impls(kernel.expr)`:

- **Local + upstream crates uniformly**: upstream crates (like `du-t3-std`) carry their `impl Expr` metadata in `.rlib`, so Phase 1 sees every local and upstream domain, constructor, `zfn`, and Pi attachment automatically.
- **Zero string heuristics**: each `impl Expr` yields its `<Self as Expr>::__DttExprKind`, classified by `program/expr_kind.rs` directly into one of 17 typed Rust structs (`ZenumTypeExpr`, `ZenumCtorExpr`, `ZstructTypeExpr`, `ZstructDataExpr`, `PiTypeExpr`, `PiLambdaExpr`, `ZfnTermExpr`, `ZfnAppExpr`, `PiAppExpr`, `PiAdapterExpr`, `MotiveExpr`, `MatcherExpr`, `MatchArmExpr`, `StructCarrierExpr`, `BlockExpr`, `InternalTypeExpr`, `HoleExpr`).

---

## 2. Typed Module IDs & `ModuleRef` (`program/ids.rs`)

Instead of raw untyped `DefId` lookups, `Program<'tcx>` indexes every DTT module via strongly typed newtype IDs:

| Typed ID | Definition Struct | Scope |
|---|---|---|
| `ZenumId` | `ZenumDef` (params, ATB indices, constructors, gate/seal `DefId`s) | Local + upstream |
| `ZstructId` | `ZstructDef` (params, `Interface` items with defaultness, `Data`) | Local + upstream |
| `DeclZfnId` | `DeclZfnDef` (type/term cells, `Input`, `ReturnCheck`, `Lambda`) | Local + upstream |
| `ZfnId` | `ZfnDef` (`AsTerm`, `App`, `CanCall`, `ZfnBody` root) | Local + upstream |
| `MatchId` | `MatchDef<'tcx>` (`MatchOwner`, `MatchScrut`, `ArmDef`s, `DuplicateArm`s) | Local |
| `BlockId` | `BlockDef<'tcx>` (`LocalCapture`, `ComputeBlock` `let` items + `__Return`) | Local |
| `StructLitId` | `StructLitDef<'tcx>` (`Carrier`, target `ZstructId`, provided items) | Local |
| `AttachmentId` | `AttachmentDef<'tcx>` (`Adapter`, target `DeclZfnId`, target `ZfnId`, handle) | Local + upstream |
| `HoleId` | `HoleInfo<'tcx>` (deep-embedded site, context, goal, suggestions) | Local |

Uniform lookups:
- `prog.module(def_id) -> Option<ModuleRef<'_, 'tcx>>`
- `prog.domain(domain_id) -> Option<DomainRef<'_>>`
- `prog.domain_of_bound(clause) -> Option<DomainId>`
- Reverse indices: `as_type_to_domain`, `as_trait_to_domain`, `gate_to_domain`, `iface_to_domain`, `ctor_to_zenum`, `attachments_by_sig`, `attachments_by_zfn`, `holes_by_name`.

---

## 3. Kernel Meta-Domain Filtering

`du_t3_core::Dtt::ExprKind` is itself a `zenum`, so Phase 1 intentionally keeps it in `prog.zenums` and `prog.gate_to_domain` (enforcing closed-world sealing on `ExprKind` too). User-facing summaries (`list_program`, `suggest_arms`, hole constructor suggestions) filter it out via `Program::is_kernel_meta_domain(def_id)`.
