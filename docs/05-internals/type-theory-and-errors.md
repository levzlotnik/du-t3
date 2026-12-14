# Type Theory Rosetta Stone & Error Maps

If you come from **Lean 4**, **Agda**, **Coq / Rocq**, or **Idris 2**, this chapter translates dependent-type-theory constructs straight into `du-t3`'s surface syntax and Rust trait ABI — and maps every DTT failure mode to both its exact **stable `rustc` error code** (verified across **58 live UI fixtures** in `crates/du-t3-corpus/tests/ui/`) and its **`[dtt]` `cargo-du-t3` diagnostic**.

---

## 1. Core Mental Model for Type Theorists

- **Universe (`Type`)**: Open Rust trait `du_t3::Type: Eval`. Reflected type formers (`TNat::AsType`, `TVec::AsType<T>`) are zero-sized `struct`s implementing `Type`.
- **Typing judgement (`Γ ⊢ e : T`)**: Two forms reflecting Rust's type/trait split:
  - **Polymorphic checking (`e: TypeCheck<T>`)**: open conversion-based checking (`InferType<Type: IsDefEq<T>>`), used in polymorphic containers (`TList`, `TVec`, `TFn`).
  - **Sealed point judgement (`e: Dom::AsTrait<...>`)**: closed-world domain membership carrying `Dtt::AsTrait + Gate + TypeCheck<AsType> + HasElim + Eval`, required for pattern matching (`match`).
- **Definitional equality (`e₁ ≡ e₂`)**: `e₁: IsDefEq<e₂>` (`Eval<__DttEvalOut = <e₂ as Eval>::__DttEvalOut>`), decided by `rustc`'s trait solver.
- **No `Prop` / theorem-proving library**: Formal theorem proving (`Eq`, `Not`, `Decidable`) is an intentional non-goal (parked in [`../../IDEAS.md`](../../IDEAS.md)). Impossible GADT branches use `=> !`.

---

## 2. DTT Rosetta Stone

| Type-Theory Concept | Lean 4 / Agda | `du-t3` Surface Syntax | Underlying Rust Trait ABI & Relationships |
|---|---|---|---|
| **Universe (`Type`)** | `Type` / `Set` | `T: Type` | Open trait `pub trait Type: Eval {}`. Canonical domain formers (`Dom::AsType<...>`) implement `Expr + Eval<Self> + Type`. |
| **Checking (`x : T`)** | `x : T` | `X: TypeCheck<T>` | `InferType: Expr { type Type: Type; }`; `TypeCheck<T>: InferType<Type: IsDefEq<T>>` with blanket `impl`. |
| **Definitional equality (`a ≡ b`)** | `rfl` / conversion | `A: IsDefEq<B>` | Arity-1 `IsDefEq<Rhs: Eval>: Eval<__DttEvalOut = <Rhs as Eval>::__DttEvalOut>` with blanket `impl`. |
| **Inductive type** | `inductive Nat` | `zenum Nat { Zero, Succ<N: Nat::AsTrait> }` | `formation::{seal::Sealed, Gate, AsType}`; each `intro::Ctor` implements `Sealed + Gate + Expr<ZenumCtor> + Eval<Self> + InferType<AsType>` (stateful ctors with `{ field: Ty }` also emit `pub fn new`); blanket `AsTrait`. |
| **Indexed family (GADT)** | `inductive Vec (α : Type) : Nat → Type` | `zenum TVec<T: Type>: <N: TNat::AsTrait> -> Type { ... }` | Each index becomes `type Idx: IdxBound;` on `elim::HasElim`; each `conv` `impl HasElim for Ctor` pins `type Idx = Expr;`; callers constrain via ATBs (`TVec::AsTrait<T, N = Expr>`). |
| **Eliminator / Recursor** | `Nat.rec` | `match X as Dom::AsTrait<...> { ... }` | Lowers to `_match_k`: `Matcher<Caps...>: Dom::Matcher` maps each `Ctor` to nominal `Arm{Ctor}: InferType<MatchAsType> + Eval + ArmCheck`; `<X as HasElim>::Elim<Matcher>` selects lazily before `Eval`. |
| **Motive** | `motive : Nat → Type` | Lowered into `_match_k::Motive` | `elim::Motive: Dtt::Motive { type At<P: HasElim>: Type; }`. `_match_k::Motive` maps every `P` to `MatchAsType`. |
| **Large elimination** | `def T : Bool → Type` | `zfn Pick<B: TBool::AsTrait>: Type { ... }` | `Pick::App<B>` implements `Eval<__DttEvalOut = <computed AsType>>` (+ conditional `impl Type for App` so unevaluated `App` works inside `TypeCheck<...>`). |
| **Record / Sigma (`Σ`)** | `structure` / `record` | `zstruct Pair<A: Type, B: Type> { type Fst: ...; type Snd: ...; }` | Open `Interface: Dtt::Interface` (supporting verbatim GATs, optional bounds, default `const`/`fn`); sealed `Data<..., I>(pub I)` (`new`/`into_inner`/`Deref`/`DerefMut`); auto `AsDynTrait`; field aliases `Dom::Field<C>`. |
| **First-class Pi (`Π`)** | `(x : A) → B x` | `decl zfn Sig<A: Type, X: TypeCheck<A>>: RetBound;` | 0-generic `Input<'a...>` & `ReturnCheck<'a...>`; open `Interface<TypeParams...>`; sealed `Lambda<..., I>: AsTrait`; `App` dispatches `<F as HasElim>::Elim<ApplyMatcher>` → `Call`. |
| **Lambda / Partial app** | `fun x => f 1 x` | `impl<N: ...> AddOne = Add<One, N> as NatOp(N);` | `adapters::pi_<hash>::Adapter` (`Expr<PiAdapter<Sig, Fn>>`) implements `Sig::Input`, `Eval`, `Sig::ReturnCheck`; `Handle::AsTerm` implements `Sig::Interface`. |
| **Impossible branch (`absurd`)** | `nomatch` / `()` | `VNil<T> => !` | `_match_k::ArmVNil` implements `InferType<MatchAsType>` (exhaustive) while omitting `Eval` and `ArmCheck`. |
| **Empty type & *Ex Falso*** | `Empty.elim` / `⊥-elim` | `Void::AsType`, `Void::Absurd<T, V>` | `Void::AsTrait` sealed with zero ctors; `Absurd<T, V> = <V as Void::HasElim>::Elim<AbsurdMatcher<T>>: TypeCheck<T>`. |
| **Unit type** | `Unit` / `⊤` | `Unit::AsType`, `Unit::Tt` | Hand-written `du_t3_core::Unit` following `{formation, intro, elim, conv}`. |
| **Typeclasses** | `class` / `instance` | Explicit `zstruct` dictionary (or paired Rust trait) | Lean 4 kernel discipline: no separate `zclass` construct; pass `D: Dict::AsTrait<T>` explicitly. |
| **Typed holes** | `?name` / `_` | `?name` (unique per `zfn`) | `<zfn>::holes::<name>::Hole<Caps...>` implements `Expr<Hole<Owner, Enclosing>>`, omitting `Eval`/`InferType`. |
| **Termination** | Structural / WF recursion | Checked automatically by `cargo-du-t3` | Lee–Jones–Ben-Amram Size-Change Termination over inter-procedural call graphs (`checks/termination.rs`). |
| **Reflection** | `Lean.Expr` | `du_t3::Dtt::ExprKind` + 10 `Dtt::*` markers | 17-ctor relational `zenum` + 10 global trait markers discovered via `tcx.all_impls(Expr)` & `explicit_super_clauses_of`. |

---

## 3. Dependent Type Error → Stable `rustc` Error Map (58 Live UI Fixtures)

### 3.1 Inductive Types (`zenum`) & Pattern Matching (`match`)

| DTT Violation | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **Non-exhaustive `match`** | `match V as Vec::AsTrait<T, N = V::N> { VCons<...> => Zero }` | **`E0046`** | `impl Dom::Matcher` missing `type {Ctor}<...>` | `missing_arm_zenum.rs`, `missing_arm_vec.rs`, `missing_arm_expr_scrutinee.rs`, `missing_arm_zfn_as.rs` |
| **Duplicate constructor arm** | `match M { Fast => Safe, Fast => Fast, Safe => Fast }` | **`E0119`** | Conflicting arm impls | `duplicate_arm_determinism.rs` |
| **Wrong pattern field bound** | `Succ<K: Mode::AsTrait> => Zero` | **`E0271`** | `Arm{Ctor}` bound mismatches `Matcher::{Ctor}` GAT bound | `wrong_arm_field_bound.rs` |
| **Unsatisfied cross-crate GADT arm-field ATB** | `VCons<..., Tail: Vec::AsTrait<..., N = Bad>>` | **`E0271`** | Arm ATB equality fails on `Arm{Ctor}`'s `Eval`/`ArmCheck` | `bad_arm_field_atb.rs` |
| **Wrong domain scrutinee** | `match Nat::Zero as Mode::AsTrait { ... }` | **`E0277`** | Scrutinee lacks `Dom::HasElim` | `bad_scrutinee_expr_type.rs` |
| **Directly evaluating `=> !` arm** | `ArmVNil<...>: Eval` | **`E0277`** | `Arm{Ctor}` omits `impl Eval` | `impossible_arm_direct_call.rs` |
| **Ambiguous / non-variable inferred scrutinee** | `match Mode::Safe { ... }` or `match Q { ... }` | `compile_error!` | Scrutinee inference requires bare `AsTrait`-bounded variable | `inferred_match_needs_type.rs`, `inferred_match_unknown_variable.rs`, `inferred_match_unbounded_variable.rs`, `inferred_match_non_astrait_bound.rs` |

### 3.2 Indexed Families (GADTs) & Definitional Equality (`IsDefEq`)

| DTT Violation | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **False `IsDefEq`** | `assert_defeq::<MapNat::Call<Double, List012>, List012>()` | **`E0271`** | `<L as Eval>::__DttEvalOut != <R as Eval>::__DttEvalOut` | `nonvacuity_wrong_assert_eq.rs`, `where_assert_eq_precondition.rs` |
| **Calling non-empty fn on `VNil`** | `VecHead::Call<Nat::AsType, Zero, VNil<Nat::AsType>>` | **`E0271`** | `<VNil as HasElim>::N == Zero != Succ<K>` | `vec_head_on_vnil.rs`, `vec_head_helper_vnil_tt.rs` |
| **Length / index mismatch** | `VecZip::Call<..., VLen1, VLen2>` | **`E0271`** | `<V2 as HasElim>::N != <V1 as HasElim>::N` | `vec_zip_mismatched_lengths.rs`, `vec_wrong_len_in_list.rs` |
| **Wrong scrutinee ATB equality** | `match V as Vec::AsTrait<T, N: Nat::AsTrait = Zero>` | **`E0271`** | Scrutinee `HasElim::N` mismatches `= Zero` | `bad_scrut_atb_vec.rs` |
| **Missing bound on ATB index var** | `match V as Vec::AsTrait<T, N = V::N>` | **`E0277`** | Index variable lacks its domain `AsTrait` bound | `bad_scrut_atb_missing_bound.rs`, `inferred_match_indexed_atb.rs` |

### 3.3 Records (`zstruct`), Lifetimes, Functions (`zfn`), Pi & Sealing

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Missing required `zstruct` item** | **`E0046`** | `impl Dom::Interface` omits non-defaulted item | `missing_zstruct_item.rs`, `missing_zstruct_method.rs` |
| **Ill-typed `zstruct` `type` field** | **`E0277`** + **`E0271`** | Field RHS fails `Interface::Field` bound | `wrong_zstruct_field_type.rs` |
| **Non-dyn method via `&dyn AsDynTrait`** | **`E0599`** | Omitted from auto-emitted `AsDynTrait` | `non_dyn_compatible_method.rs` |
| **Escaping short borrow `'a` into `'static`** | **`E0521`** | Standard Rust borrow check on `Data<'a, ..., I>` | `lifetime_mismatch.rs` |
| **Ill-typed `let` in compute block** | **`E0277`** (+ **`E0271`**; no `E0275`) | `_block_k::ComputeBlock` checks `let` RHS directly | `bad_let_bound_direct.rs`, `bad_let_bound_in_block_match.rs`, `bad_let_bound_recursive_preemption.rs` |
| **Unsatisfied Rust `where` bound on `zfn`** | **`E0277`** | Fails emitted `where` bound on `CanCall` / `Eval` | `where_trait_bound_precondition.rs` |
| **Pi attachment return / index / codomain mismatch** | **`E0277`** / **`E0271`** | `adapters::pi_<hash>::Adapter` fails `Sig::ReturnCheck` | `attach_wrong_return_type.rs`, `attach_wrong_index.rs`, `attach_dep_codomain_mismatch.rs`, `wrong_signature_apply.rs` |
| **Projection-only attachment param / removed `zfn as Sig`** | `compile_error!` | Macro lowering / parser rejection | `attach_projection_only_param.rs`, `zfn_as_removed.rs` |
| **Rogue cross-crate `Gate` / private `seal::Sealed`** | **`E0277`** / **`E0603`** | `Gate: seal::Sealed` & `pub(super) mod seal` | `rogue_gate_cross_crate.rs`, `seal_path_private.rs` |
| **Unfilled `?name` hole in plain `rustc`** | **`E0277`** | `Hole<Caps...>` omits `impl Eval` | `hole_named_fails_rustc.rs` |
| **Anonymous `?`, keyword hole, duplicate hole, bad `impl Dom`, malformed syntax, out-of-range `lit!`** | `compile_error!` | `lower/holes.rs`, parser, `du-t3-builtins` | `hole_{anonymous,keyword,duplicate,raw_duplicate}_rejected.rs`, `impl_*.rs`, `self_outside_impl*.rs`, `bad_*.rs`, `where_*.rs`, `{nat,fin}_lit_*.rs` |

---

## 4. `[dtt]` Driver Diagnostics Map (19 `DiagKind` Variants)

| `DiagKind` (`snake_case`) | Phase | Underlying `rustc` Error Preempted | Structured Payload / Automated Fix |
|---|---|---|---|
| `malformed_domain` | 1 / 2A | Missing eliminator / `__Return` ABI violation | Rejects domains lacking mandatory `AsTrait`/`Motive`/`Matcher`/`HasElim`/`Elim` or `ComputeBlock` lacking `__Return` |
| `missing_match_arm` | 2A (`exhaustiveness`) | `E0046` on `_match_k::Matcher` | Paste-ready missing arm snippet (`suggest_arms` + LSP quick-fix) |
| `duplicate_match_arm` | 2A (`exhaustiveness`) | `E0119` conflicting impl | Names duplicated constructor and both arm spans |
| `missing_atb` | 2A (`exhaustiveness`) | `E0277` / `E0271` / `E0275` | Lists every missing ATB index binding (`Idx: Bound = Scrut::Idx`) |
| `wrong_arm_constructor` | 2A (`exhaustiveness`) | `E0407` / `E0046` | Identifies domain mismatch between arm ctor and scrutinee |
| `arm_bound_mismatch` | 2A (`arm_bounds`) | `E0271` / `E0277` on `impl Matcher` | `expected` constructor bound vs `found` pattern bound |
| `incomplete_struct_literal` | 2A (`struct_lits`) | `E0046` on `_struct_k::Carrier` | Lists every missing non-defaulted `type`/`const`/`fn` |
| `closed_world_violation` | 2A (`closed_world`) | Rogue `InferType` forgery / `E0277` | Rejects unauthorized `InferType`, `Gate`, or `Sealed` impls |
| `non_termination` | 2A (`termination`) | `E0275` solver overflow at call sites | SCT cycle trace in `notes` (skips `?hole` edges) |
| `typed_hole` | 2A (`holes`) | `E0277: Hole: Eval` | Full `HoleInfoView` + LSP quick-fixes + `fill-hole` |
| `let_bound_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `_block_k` | Pretty `expected` bound vs `found` `let` RHS type |
| `scrutinee_type_mismatch` | 2B (`solver`) | `E0277` (`HasElim` unsatisfied) | Pretty `expected` domain `AsTrait` vs `found` scrutinee type |
| `struct_field_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `Interface` | Pretty `expected` field bound vs `found` RHS type |
| `return_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `Eval` / `ArmCheck` | Pretty `expected` return bound vs `found` body/arm result |
| `assert_eq_mismatch` | 2B (`def_eq`) & 3 (`emitter`) | `E0271` on `IsDefEq` | Pretty normalized `expected` vs `found` terms (`TNat::lit!(5)` vs `TNat::lit!(4)`) |
| `call_mismatch` | 2B (`solver`) & 3 (`emitter`) | `E0277` / `E0271` on `CanCall`/`ReturnCheck` | Pretty-printed failing call or attachment obligation |
| `infer_type_mismatch` | 3 (`emitter`) | `E0271` on `InferType::Type` | Pretty-printed `AsType` mismatch |
| `seal_privacy` | 3 (`emitter`) | `E0603` private `seal` module | Clean explanation of domain closure |
| `solver_overflow` | 2B (`solver`) & 3 (`emitter`) | `E0275` recursion limit | Surfaces which DTT term overflowed evaluation |
