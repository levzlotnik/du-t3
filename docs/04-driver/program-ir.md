# Deep-Embedded `Program<'tcx>` IR (`program/`)

Phase 1 (`crates/du-t3-driver/src/program/`) transforms `TyCtxt<'tcx>` into an eagerly collected, cross-linked, **zero-`String`** compiler IR (`Program<'tcx>`). Every entity inside `Program<'tcx>` is represented by `DefId`s, `Symbol`s, `Ty<'tcx>`, `Clause<'tcx>`, and strongly typed IDs — all obtained strictly from `rustc`'s trait system (`Dtt::ExprKind` + the 10 global `Dtt::*` marker supertraits), **never** by string-matching item, trait, or module names. String rendering happens strictly at the outer view/diagnostic boundary (`pretty.rs`, `holes/view.rs`, `service/extract.rs`).

---

## 1. Pure Three-Layer Collection Architecture

`Program::collect(tcx)` runs a pure, zero-`&mut` three-layer pipeline across `crates/du-t3-driver/src/program/`:

```mermaid
flowchart LR
    k["<code>collect/kernel.rs</code><br/><code>KernelDefs</code> (strictly <code>du_t3_core</code>)<br/>+ <code>StdDefs</code> (<code>du_t3_std</code>)"]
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

1. **Kernel & Std bootstrap (`collect/kernel.rs`)**:
   - `discover_kernel(tcx)` locates **`du_t3_core` strictly** (no fallback to `du_t3` — linking `du_t3` without `du_t3_core` or missing any kernel item emits a hard `[dtt]` error) and resolves the 6 judgement traits (`InferType::Type` included), the 10 global `Dtt::*` marker traits, and all 17 `Dtt::ExprKind` tags.
   - `discover_std_defs(tcx, &zenums)` resolves `StdDefs` — the exact `du_t3_std` `DefId`s for `TNat` (`Zero`/`Succ`), `TFin` (`FZero`/`FSucc`), `TList` (`Nil`/`Cons`), and `TVec` (`VNil`/`VCons`) — so `pretty.rs` folds literal sugar strictly by `DefId` (and never mis-folds unrelated user domains).
2. **Trait layer (`collect/traits.rs`)**:
   - `GlobalTraits::discover(tcx, &kernel)` scans `compat::all_traits_in_crate_graph(tcx)` once and feeds each trait's `compat::explicit_supertrait_def_ids` into `GlobalTraitCollect::collect_all` for all 10 statically typed trait structs (`AsTraitDef`, `MotiveDef`, `MatcherDef`, `HasElimDef`, `InterfaceDef`, `CanCallDef`, `ComputeBlockDef`, `MatchInputDef`, `ArmCheckDef`, `ReturnCheckDef`), populating the 10 individual fields of `GlobalTraits`.
   - `HasElimDef` directly extracts its mandatory 1-param `Elim<M>` GAT (`elim_assoc`) and ATB `indices`; `ComputeBlockDef` directly extracts its `Capture` supertrait, mandatory `__Return` (`return_assoc`), and ordered `let_names`. Missing mandatory items return `Err(AbiError)`.
3. **Expr layer (`expr_kind.rs` + `expr_decode.rs`)**:
   - Every one of the 17 typed `*Expr<'tcx>` structs implements `ExprDecode<'tcx>` (taking immutable `&[Ty<'tcx>]` slice args and `&impl Fn`) and `ExprView<'tcx>` (typed projection out of `ExprKind<'tcx>`).
   - Phase 1 decodes all well-formed `impl Dtt::Expr` entries (including deferred local `_match_k` and `Hole` carriers) strictly from `raw_exprs` with **zero trait-solver fallback**, exposing typed `ctx.exprs_of::<E>()` queries to entity collectors.
4. **Entity layer (`collect/{mod,domains,funcs}.rs`)**:
   - Every entity table (`ZenumDef`, `ZstructDef`, `DeclZfnDef`, `ZfnDef`, `BlockDef`, `StructLitDef`, `MatchDef`, `AttachmentDef`, `HoleInfo`) implements `DriverCollect<'tcx>`, taking an immutable `&CollectCtx<'tcx>` and returning `Collected<Self::Id, Self>` (its typed map plus any `AbiError`s).
   - Every domain (`ZenumDef`, `ZstructDef`, `DeclZfnDef`) requires non-`Option` `as_trait`, `motive_trait`, `matcher_trait`, `has_elim`, and `elim_assoc` — omitting any produces a hard `[dtt]` `MalformedDomain` error rather than silently storing `None`.

---

## 2. Typed Module IDs & `ModuleRef` (`program/ids.rs`)

Instead of raw untyped `DefId` lookups, `Program<'tcx>` indexes every DTT module via strongly typed newtype IDs:

| Typed ID | Definition Struct | Scope |
|---|---|---|
| `ZenumId` | `ZenumDef` (params, mandatory `AsTrait`/`Motive`/`Matcher`/`HasElim`/`Elim`, ATB indices, constructors, gate/seal) | Local + upstream |
| `ZstructId` | `ZstructDef` (params, mandatory domain traits, `Interface` items with defaultness, `Data`, `AsDynTrait`) | Local + upstream |
| `DeclZfnId` | `DeclZfnDef` (mandatory domain traits, `Interface`, `Lambda`, `Input`, `ReturnCheck`, `CanCall`) | Local + upstream |
| `ZfnId` | `ZfnDef` (`AsTerm`, `App`, `CanCall`, `Out`, `_ReturnCheck`, `ZfnBody` root) | Local + upstream |
| `MatchId` | `MatchDef<'tcx>` (`matcher_struct`, `MatchOwner`, `MatchScrut`, `Input`, `ArmCheck`, `ArmDef`s, `DuplicateArm`s) | Local |
| `BlockId` | `BlockDef<'tcx>` (`ComputeBlock`, `Capture`, mandatory `return_assoc`, `let_names`, `LocalCapture` impl) | Local |
| `StructLitId` | `StructLitDef<'tcx>` (`Carrier`, target `ZstructId`, `Interface` impl) | Local |
| `AttachmentId` | `AttachmentDef<'tcx>` (`Adapter`, target `DeclZfnId`, target `ZfnId`, handle) | Local + upstream |
| `HoleId` | `HoleInfo<'tcx>` (deep-embedded site, context, goal, suggestions) | Local |

Uniform lookups & reverse `DefId` maps (derived purely from the collected tables):
- `prog.module(def_id) -> Option<ModuleRef<'_, 'tcx>>`
- `prog.domain(domain_id) -> Option<DomainRef<'_>>` (`DomainRef::{as_type, as_trait, motive_trait, matcher_trait, has_elim, elim_assoc}`)
- `prog.domain_of_bound(clause) -> Option<DomainId>`
- Domain trait indices: `as_type_to_domain`, `as_trait_to_domain`, `motive_to_domain`, `matcher_to_domain`, `has_elim_to_domain`, `elim_assoc_to_domain`, `gate_to_domain`, `iface_to_domain`, `ctor_to_zenum`
- Call & helper trait indices: `can_call_to_owner` / `can_call_out_to_owner` (`CanCallOwner::{Zfn, DeclZfn}`), `compute_block_to_block`, `capture_to_block`, `matcher_struct_to_match`, `match_input_to_match`, `arm_check_to_match`, `return_check_to_zfn`, `return_check_to_sig`
- Cross-references: `attachments_by_sig`, `attachments_by_zfn`, `holes_by_name`, `abi_errors`, `std_defs`.

---

## 3. Kernel Meta-Domain Filtering

`du_t3_core::Dtt::ExprKind` is itself a full `zenum` inheriting `Dtt::{AsTrait, Motive, Matcher, HasElim}`, so Phase 1 intentionally keeps it in `prog.zenums` and `prog.gate_to_domain` (enforcing closed-world sealing and eliminator completeness on `ExprKind` too). User-facing summaries (`list_program`, `suggest_arms`, hole constructor suggestions) filter it out via `Program::is_kernel_meta_domain(def_id)`.
