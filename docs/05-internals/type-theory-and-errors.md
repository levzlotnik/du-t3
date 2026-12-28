# Type Theory Rosetta Stone & Error Maps

If you come from **Lean 4**, **Agda**, **Coq / Rocq**, or **Idris 2**, this chapter translates dependent-type-theory constructs straight into `du-t3`'s surface syntax and Rust trait ABI — and maps every DTT failure mode to both its exact **stable `rustc` error code** (verified across **76 live UI fixtures** in `crates/du-t3-corpus/tests/ui/`, driven by `crates/du-t3-corpus/tests/fail.rs`) and its **`[dtt]` `cargo-du-t3` diagnostic**.

---

## 1. Core Mental Model for Type Theorists

- **Universe (`Type`)**: Open Rust trait `du_t3::Type: HasEval`. Reflected type formers (`TNat::AsType`, `TVec::AsType<T>`) are zero-sized `struct`s implementing `Type`. Large elimination lifts into `elim::large::LargerType` (`SortBump`) with Tarski codes (`SortWrap<OutTy>` decoding via `LargeInfer::__DttUnwrap: Type`).
- **Typing judgement (`Γ ⊢ e : T`)**: the polymorphic value judgement **`e: OfType<T>`** (= blanket `Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>`, enforcing subject reduction). Domain membership is expressed by the blanket NbE judgements `Dom::Term` (lazy syntax), `Dom::Expr` (normalizable expressions), and sealed `Dom::Value` (evaluated mono-safe normal forms inside constructors, matchers, `__CanCall` parameters, and runtime structs).
- **Single-trait userspace (`Dom::Value`)**: inside `du_t3::program!`, users write only `Dom::Value` (plus `:=` and `Eval<L> = R`); the macro lowers across `Dom::Term`, `Dom::Expr`, and `Dom::Value`. Definitional equality is decided by normalizing both sides under `HasEval::__NF` — normalization-by-evaluation performed *inside* rustc's solver via the sealed `Dtt::Evaluator`.
- **Definitional equality (`e₁ ≡ e₂`)**: `e₁ := e₂` (desugaring to `e₁: IsDefEq<e₂>`, i.e. `HasEval<__NF = Eval<Rhs>>`), decided by `rustc`'s trait solver on both the default and next solvers.
- **No `Prop` / theorem-proving library**: Formal theorem proving (`Eq`, `Not`, `Decidable`) is an intentional non-goal (parked in [`IDEAS.md`](https://github.com/levzlotnik/du-t3/blob/main/IDEAS.md)). Impossible GADT branches use `=> !`.

---

## 2. DTT Rosetta Stone

| Type-Theory Concept | Lean 4 / Agda | `du-t3` Surface Syntax | Underlying Rust Trait ABI & Relationships |
|---|---|---|---|
| **Universe (`Type`)** | `Type` / `Set` | `T: Type` | Open trait `pub trait Type: HasEval {}`. Evaluated domain formers (`Dom::AsType<...>`) implement `Expr + HasEval<__NF = Self> + Type`. |
| **Checking (`x : T`)** | `x : T` | `X: OfType<T>` | `InferType: Expr { type Type: Type; }`; `Normalizes` (blanket: typed, idempotent normal form); `OfType<T: Type>: Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>` with blanket `impl` (subject reduction). |
| **Definitional equality (`a ≡ b`)** | `rfl` / conversion | `A := B` / `A: IsDefEq<B>` | Arity-1 `IsDefEq<Rhs: HasEval>: HasEval<__NF = Eval<Rhs>>` with blanket `impl`; both sides normalize under `HasEval::__NF` (NbE). |
| **NbE judgements (`Term` \| `Expr` \| `Value`)** | syntax / unevaluated / WHNF | transparent to users (`::Value`) | `Dom::Term` (syntax) / `Dom::Expr` (normalizing) / `Dom::Value` (sealed normal form, `HasEval<__NF = Self>`); `flip_value_eq` puts `IsDefEq` on `Term` and the user ATB on `__NF: Value<..., Idx: IsDefEq<E>>` in `Expr` positions (zero `E0284`). |
| **Inductive type** | `inductive Nat` | `zenum Nat { Zero, Succ<N: Nat::Value> }` | `formation::{seal::Sealed, Gate, AsType}`; each `intro::Ctor` implements `Sealed + Gate + Dtt::Expr<ZenumCtor> + InferType<AsType> + Intro`, deep-NbE `HasEval` (componentwise `Eval` of `OfType`/`Dom::Value` fields), canonical-only `Sealed`, no-op `Ctor__CanCall: Dtt::CanCompute`, and `Ctor__Lambda` (stateful ctors with `{ field: Ty }` also emit `pub fn new`). |
| **Indexed family (GADT)** | `inductive Vec (α : Type) : Nat → Type` | `zenum TVec<T: Type>: <N: TNat::Value> -> Type { ... }` | Each index becomes `type Idx: IdxBound;` on `intro::Intro`; `Value`/`Expr` carry `flip_value_eq` index bounds; callers constrain via ATBs (`TVec::Value<T, N := Expr>`). |
| **Eliminator / Recursor** | `Nat.rec` | `match X as Dom::Value<...> { ... }` | Lowers to `_match_k`: `Matcher<Caps...>: Dom::elim::small::Matcher` maps each `Ctor` to nominal `Arm{Ctor}: ArmCheck + HasEval + Arm*__CanCall`; `<X as Dom::Elim>::Rec<Matcher>` selects lazily via `DirectElim` on `Dtt::Evaluator` before any arm evaluates. |
| **Motive** | `motive : Nat → Type` | Lowered into `_match_k::Motive` | `elim::{small,large}::Motive: Dtt::{Small,Large}Motive { type At<P: Elim>: Type \| LargerType; }`. `_match_k::Motive` maps every `P` to `MatchAsType` (`ExprKind::InternalType`). |
| **Large elimination** | `def T : Bool → Type` | `zfn Pick<B: TBool::Value>: Type { ... }` | `MatchKind::Large` uses `elim::large::{DefaultMotive, Matcher, SortWrap}` + `LargeInfer<SortBump>` arms, giving unconditional `impl Type` on the `zfn` expression (`SortBump`/`SortWrap`/`DefaultMotive` are `ExprKind` constructors 20–22). |
| **Course-of-values recursion** | `Nat.below` / `brecOn` / `brecOn.go` | automatic (`RecStrategy::BelowBRec`) or `pub mod below` | Every recursive `zenum` emits Lean-exact `below::{MotiveFamily, BelowLargeMatcher, Below, BRecMotive, BRecStep, BRecMatcher, BRecOnGo, BRecOn}` on `Dtt::{BelowPairType, BelowPair, BelowPairProj, BelowEntry, BelowLookup}`; non-structural recursive calls fail with `E0277` via the `BelowLookup` trap. |
| **Record / Sigma (`Σ`)** | `structure` / `record` | `zstruct Pair<A: Type, B: Type> { type Fst: OfType<A>; ... }` | Weak `Interface: Dtt::Interface` (syntactic fields, zero-`where` literals); `Data<..., I>(pub I)` newtype (`new`/`into_inner`/accessors/`Deref`/`DerefMut`) with `InferType`/`Intro` unbounded, `Elim` weak, `HasEval`/`Sealed`/`Value` ATB-strengthened; auto `AsDynTrait`; field projections `Dom::Field<...>`. |
| **First-class Pi (`Π`)** | `(x : A) → B x` | `decl zfn Sig { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;` | `#10` ABI: `Interface<TArgs...>: Dtt::PiInterface` with `Apply` GAT bounded by `intro::__Arg_k: Dtt::PiArg` carriers + `Dtt::Evaluator: intro::__ApplyWhere<...>: Dtt::PiApplyWhere`; sealed `Lambda`; `App` + `App__CanCall`/`App__LocalEval` via `Value::__PiInterface` (rigid-`F` DirectElim). |
| **Pi attachment** | `fun x => f x` | `impl zfn Sig { A = TNat::AsType, B = TNat::AsType } for AddOne<N>;` | Requires at least one of `Sig` or `Target` to be local to the `program!` block; emits `impl Sig::Interface<...> for Target__Lambda` with zero repeated bounds. |
| **Pi-valued motive recursion** | recursors with changing indices (`Vec.zip`) | automatic (`RecStrategy::PiMotive`) | 1-step changing-arg `zfn`s synthesize `pub mod _pi_motive` (a full `decl zfn`); `_match_0` gets `OuterMotive`, per-arm `Step_<Ctor>` (`ExprKind::PiMotiveStep`) + `Step_<Ctor>__CanCall` + `Lam_<Ctor>` (`ExprKind::PiMotiveLam`), and `OuterMatcher` — every self-call rewrites to `_pi_motive::App<Fixed..., IH_Child, NewArgs...>` (zero self-calls). |
| **Impossible branch (`absurd`)** | `nomatch` / `()` | `VNil<T> => !` | `_match_k::ArmVNil` implements `Expr` + `InferType` + `Input` (exhaustive) while omitting `Normalizes`, `HasEval`, `ArmCheck`, and `__CanCall`. |
| **Empty type & *Ex Falso*** | `Empty.elim` / `⊥-elim` | `Void::AsType`, `Void::Absurd<T, V>` | `Void` is a full `zenum Void {}` ABI (zero ctors, zero-arm `Matcher`); `Absurd<T, V> = <Eval<V> as elim::small::Elim>::Rec<AbsurdMatcher<T>>: OfType<T>`. |
| **Unit type** | `Unit` / `⊤` | `Unit::AsType`, `Unit::Tt` | Hand-written `du_t3_core::Unit` carrying the exact expanded `zenum Unit { Tt }` ABI with `elim::{small, large}` — no special case in exhaustiveness witnesses. |
| **Typeclasses** | `class` / `instance` | Explicit `zstruct` dictionary (or paired Rust trait) | Lean 4 kernel discipline: no separate `zclass` construct; pass `D: Dict::Value<...>` explicitly. |
| **Typed holes** | `?name` / `_` | `?name` (unique per `zfn`) | `<zfn>::holes::<name>::Hole<Caps...>` implements `Expr<Hole<Owner::AsTerm, Enclosing>>` with `Enclosing: IsHoleEnclosingKind` (8 kinds incl. `Match`, `PiMotiveStep`, `BRecStepImpl`); computing arms feed `IH_*` into `Arm*__CanCall`, so holes under recursive arms see inductive hypotheses. |
| **Termination** | Structural / WF recursion | Checked automatically by `cargo-du-t3` | Recursor-first lowering (`PureIh`/`PiMotive`/`BelowBRec`) emits zero self-calls and terminates by construction; kept self-calls and mutual cycles run Lee–Jones–Ben-Amram Size-Change Termination (`checks/termination.rs`), with HIR direct supertraits preventing `E0391` on mutual `__CanCall` cycles. |
| **Reflection** | `Lean.Expr` | `du_t3::Dtt::ExprKind` + 26 `Dtt::*` markers | 30-ctor relational `zenum` + 4 sealed predicates (`IsDomainKind`, `IsMotiveKind`, `IsMatcherKind`, `IsHoleEnclosingKind`) + 26 global markers (3 sealed `Evaluator`-only, 23 blanket) + kernel `Dtt::Expr` discovered via `tcx.all_impls(Expr)` & `explicit_supertrait_def_ids`. |

---

## 3. Dependent Type Error → Stable `rustc` Error Map (76 Live UI Fixtures)

Every fixture below declares its expectation as `//! EXPECT_ERROR:` / `//! EXPECT_SUBSTRING:` / `//! EXPECT_ABSENT:` headers; `tests/fail.rs` compiles all 76 against the freshly built `du_t3` facade and asserts exact codes.

### 3.1 Inductive Types (`zenum`) & Pattern Matching (`match`)

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Non-exhaustive `match`** | **`E0046`** (substring `` `missing: Cons` `` / `` `missing: VNil` `` / `` `missing: Succ` ``) | `impl Dom::elim::small::Matcher` missing `type {Ctor}<...>` | `missing_arm_zenum.rs`, `missing_arm_vec.rs`, `missing_arm_expr_scrutinee.rs` |
| **Duplicate constructor arm** | **`E0119`** | Conflicting `Normalizes` impls on duplicated `Arm{Ctor}` | `duplicate_arm_determinism.rs` |
| **Wrong pattern field bound** | **`E0271`** + **`E0277`** | `Arm{Ctor}` bound mismatches `Matcher::{Ctor}` GAT bound | `wrong_arm_field_bound.rs` |
| **Unsatisfied cross-crate GADT arm-field ATB** | **`E0271`** (and `EXPECT_ABSENT: E0276`) | Arm ATB equality fails on `Arm{Ctor}`'s `__CanCall`/`ArmCheck` | `bad_arm_field_atb.rs` |
| **Wrong scrutinee ATB equality** | **`E0271`** | Scrutinee `Intro::N` mismatches `= Zero` | `bad_scrut_atb_vec.rs` |
| **Wrong domain scrutinee** | **`E0277`** | Scrutinee lacks `Dom::Elim` / `Dom::Value` | `bad_scrutinee_expr_type.rs` |
| **Directly evaluating `=> !` arm** | **`E0277`** (`ArmVNil`, `Normalizes`) | `Arm{Ctor}` omits `impl Normalizes` | `impossible_arm_direct_call.rs` |
| **Non-variable / unbounded / unannotated inferred scrutinee** | `compile_error!` | Scrutinee inference requires an in-scope `Dom::Value`-bounded variable (or explicit `as Dom::Value<...>`) | `inferred_match_needs_type.rs`, `inferred_match_unknown_variable.rs`, `inferred_match_unbounded_variable.rs`, `inferred_match_non_astrait_bound.rs` |
| **Missing index bound metadata (ATB)** | `compile_error!` (`missing index bound metadata`) | Indexed constructor arm lacks its index bound | `inferred_match_indexed_atb.rs`, `bad_scrut_atb_missing_bound.rs`, `mltt_external_match_missing_bound.rs` |

### 3.2 Definitional Equality, Normalization & Index Arithmetic (`IsDefEq` / `HasEval::__NF`)

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **False `IsDefEq`** | **`E0271`** (`IsDefEq`) | `<L as HasEval>::__NF != <R as HasEval>::__NF` | `nonvacuity_wrong_assert_eq.rs`, `where_assert_eq_precondition.rs`, `mltt_false_def_eq.rs` |
| **Ill-typed arm / body / nested argument** | **`E0271`** / **`E0277`** | `Arm*__CanCall::__Dtt_Arm_Out` / `_ReturnCheck::_Ret` bound violated | `mltt_bad_return.rs`, `mltt_bad_nested_arg.rs`, `mltt_bad_matrix_rows_cols.rs`, `mltt_bad_return_ctor_succ.rs` (`E0271`), `mltt_bad_return_ctor_zero.rs`, `mltt_bad_append_vcons.rs` (`E0277`), `mltt_bad_append_vcons_off_by_one.rs`, `mltt_bad_append_vnil.rs` |
| **Calling non-empty fn on `VNil` / length mismatch** | **`E0271`** (some accept `E0271 \| E0277`) | `Intro::N` index equations unsatisfiable (`Zero != Succ<K>`) | `vec_head_on_vnil.rs`, `vec_head_helper_vnil_tt.rs`, `vec_zip_mismatched_lengths.rs`, `vec_wrong_len_in_list.rs` |
| **Wrong-domain recursive self-call** | **`E0271 \| E0277`** | Self-call target domain mismatch in `__CanCall` supertraits | `mltt_wrong_domain_self_call.rs` |
| **Ill-typed `zstruct` field / Pi argument / return** | **`E0271`** / **`E0271 \| E0277`** | `Interface::Field` bound / `__Arg_k` carrier / `Apply` codomain violated | `wrong_zstruct_field_type.rs`, `pi_wrong_arg_type.rs`, `pi_wrong_return_type.rs` |

### 3.3 Course-of-Values Recursion (`below` / `BRecOn`) & Termination

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Non-structural / growing / same-size recursive call** | **`E0277`** (`not a structurally smaller sub-term`) | `<__Below as Dtt::BelowLookup<Target>>::Ans` unsatisfied — the `#[diagnostic::on_unimplemented]` trap | `mltt_below_nonterm_grow.rs`, `mltt_below_nonterm_same_size.rs`, `mltt_below_unjustified_descent.rs` |
| **Circular mutual `__CanCall` cycle** | **`E0391`** | Recursive supertrait cycle rustc itself rejects (driver SCT preempts the reportable `Ping <-> Pong` case with `[dtt]`) | `mltt_circular_loop.rs` |

### 3.4 Pi Signatures (`decl zfn` / `impl zfn`) & Sealing

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Rogue `Value` / `Gate` impl on a Pi domain** | **`E0277`** (`Sealed`) | `Value: formation::Gate` is sealed to `intro::Lambda` | `pi_rogue_canonical_gate.rs` |
| **Rogue cross-crate `Gate` / private `seal::Sealed`** | **`E0277`** (`Sealed`) / **`E0603`** (substring `` `module seal is private` ``) | `Gate: seal::Sealed` & `pub(super) mod seal` | `rogue_gate_cross_crate.rs`, `seal_path_private.rs` |

### 3.5 Records (`zstruct`), Lifetimes, `let` Blocks, `where` Clauses

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Missing required `zstruct` item** | **`E0046`** (substring `` `missing: MAX_RETRIES` `` / `` `missing: bump` ``) | `impl Dom::Interface` omits non-defaulted item | `missing_zstruct_item.rs`, `missing_zstruct_method.rs` |
| **Non-dyn method via `&dyn AsDynTrait`** | **`E0599`** | Omitted from auto-emitted `AsDynTrait` | `non_dyn_compatible_method.rs` |
| **Escaping short borrow `'a` into `'static`** | **`E0521`** (substring `` `must outlive 'static` ``) | Standard Rust borrow check on `Data<'a, ..., I>` | `lifetime_mismatch.rs` |
| **Ill-typed `let` in compute block / top-level block** | **`E0277`** (+ `EXPECT_ABSENT: E0275` on the recursive cases; pretty `Mode::Value` diff) | `_Let_d` / `Block__CanCall` `let`-bound checks directly (no solver overflow) | `bad_let_bound_direct.rs`, `bad_let_bound_in_block_match.rs`, `bad_let_bound_recursive_preemption.rs` |
| **Unsatisfied Rust `where` bound on `zfn`** | **`E0277`** (`Clone`) | Fails emitted `where` bound on `__CanCall` / `HasEval` | `where_trait_bound_precondition.rs` |
| **Malformed `where` predicate** | `compile_error!` | `where` predicates must be `Subject: Bound` | `where_bare_predicate.rs`, `where_arity2_is_def_eq_rejected.rs` |
| **Empty bound / missing tail** | `compile_error!` | Parser rejects `let X: = ...`, `zstruct type F: ;`, blocks without tails | `bad_let_empty_bound.rs`, `bad_top_let_empty_bound.rs`, `bad_top_let_missing_tail.rs`, `bad_zstruct_empty_bound.rs`, `bad_ctor_empty_bound.rs` |

### 3.6 Typed Holes, Parser & Macro Hygiene

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Unfilled `?name` hole in plain `rustc`** | **`E0277`** | `Hole<Caps...>` omits `impl HasEval` (with the `cargo du-t3 list-holes` / `fill-holes` note) | `hole_named_fails_rustc.rs` |
| **Anonymous `?`, keyword hole, duplicate hole, `r#` duplicate** | `compile_error!` | `lower/holes.rs` rejection (per-`zfn` uniqueness, `r#`-normalized) | `hole_{anonymous,keyword,duplicate,raw_duplicate}_rejected.rs` |
| **`Self` outside `impl zenum\|zstruct Dom`, shadowed `impl` param, wrong `impl` target / kind** | `compile_error!` | Macro lowering / parser rejection | `self_outside_impl.rs`, `self_outside_impl_body.rs`, `impl_param_shadowed.rs`, `impl_{target_not_domain,target_other_block,unknown_target,kind_mismatch_zenum_on_zstruct,kind_mismatch_zstruct_on_zenum}.rs` |
| **Unknown top-level keyword** | `compile_error!` | Parser rejection (expected `zenum`, `zstruct`, `decl`, or `zfn`) | `bad_syntax_unknown_keyword.rs` |
| **Out-of-range literals** | `compile_error!` | `du-t3-builtins` (`MAX_LITERAL = 256`, `i < n`) | `nat_lit_too_large.rs`, `fin_lit_index_out_of_bounds.rs` |

---

## 4. `#[diagnostic::on_unimplemented]` Message Map (Pure `rustc`, No Driver)

Every kernel judgement and emitted computation trait carries a stock-rustc diagnostic attribute, so even a bare `rustc` build explains DTT failures:

| Trait | `message` (abridged) | Note highlights |
|---|---|---|
| `HasEval` | `` `{Self}` does not satisfy `HasEval`: this expression has no normal form (`__NF`) `` | Points `?name` holes at `cargo du-t3 list-holes` / `fill-holes` |
| `IsDefEq` | `` `{Self}` is not definitionally equal to `{Rhs}`: `IsDefEq` failed after normalization under `HasEval` `` | Both sides must reduce to the same normal form; hole guidance |
| `Type` | `` `{Self}` does not satisfy `Type`: this expression is not a type former `` | Types come from `AsType` formers, signatures, `Type`-bounded generics |
| `InferType` | `` `{Self}` does not satisfy `InferType`: this expression carries no inferable type `` | Hole guidance |
| `Normalizes` | `` `{Self}` does not satisfy `Normalizes`: this expression does not infer a type and evaluate to a typed idempotent normal form `` | Typed, idempotent normal form definition |
| `OfType` | `` `{Self}` does not satisfy `OfType`: the inferred type of this expression is not the target type `` | Check that the inferred type and normal form's type both reduce to the target (subject reduction) |
| `Dtt::BelowLookup` | `` `{Target}` is not a structurally smaller sub-term available in `{Self}` `` | Course-of-values `below` stores answers only for strict sub-terms |
| `formation::seal::Sealed` | `` `{Self}` cannot implement the `Sealed` trait of the `Dtt::ExprKind` meta-domain `` | Closed-world invariant |
| Emitted `Fn__CanCall` | `` cannot evaluate `{Fn}<...>` `` (per-`zfn` message) | Axis A of the `#15` ABI |
| Emitted `Arm*__CanCall` | per-arm "cannot evaluate arm body" messages bundling `IH_*` hypotheses | Axis C |
| Emitted `_Let_d` / `Block__CanCall` / `Match__CanCall` | per-layer / per-block / per-match evaluation messages | Topological-frontier + nested-match carriers |
| Emitted `App__CanCall` | `` `{Self}` does not satisfy `App__CanCall` `` | `#10` Pi application |
| Emitted `_ReturnCheck` / `ArmCheck` / `Term` / `Expr` / `Value` / `Gate` | declared-return-bound, arm-result, and NbE judgement messages | Rule B non-vacuity + domain closure |

---

## 5. `[dtt]` Driver Diagnostics Map (20 `DiagKind` Variants)

| `DiagKind` (`snake_case`) | Phase | Underlying `rustc` Error Preempted | Structured Payload / Automated Fix |
|---|---|---|---|
| `malformed_domain` | 1 / 2A | Missing `Dtt::Elim` / `Dtt::SmallEliminator` / `Dtt::LargeEliminator`, `Block__CanCall::__Dtt_Block_Out`, or Pi-domain trait ABI violation | Rejects domains missing any mandatory uniform-ABI item |
| `missing_match_arm` | 2A (`exhaustiveness`) | `E0046` on `_match_k::Matcher` / `BRecStep` | Paste-ready missing arm snippet (`suggest_arms` + LSP quick-fix) |
| `duplicate_match_arm` | 2A (`exhaustiveness`) | `E0119` conflicting impl | Names duplicated constructor and both arm spans |
| `missing_atb` | 2A (`exhaustiveness`) | `E0277` / `E0271` / `E0275` / `E0107` | Lists every missing ATB index binding (`Idx: Bound = Scrut::Idx`) |
| `wrong_arm_constructor` | 2A (`exhaustiveness`) | `E0407` / `E0046` | Identifies domain mismatch between arm ctor and scrutinee |
| `arm_bound_mismatch` | 2A (`arm_bounds`) | `E0271` / `E0284` / `E0277` on `impl Matcher` | `expected` constructor bound vs `found` pattern bound |
| `incomplete_struct_literal` | 2A (`struct_lits`) | `E0046` on `_struct_k::Carrier` | Lists every missing non-defaulted `type`/`const`/`fn` |
| `closed_world_violation` | 2A (`closed_world`) | Rogue `InferType` forgery / `E0277` | Rejects unauthorized `InferType`, `Gate`, or `Sealed` impls across all 30 expression kinds |
| `seal_privacy` | 3 (`emitter`) | `E0603` private `seal` module | Clean explanation of domain closure |
| `non_termination` | 2A (`termination`) & 3 (`emitter` — `BelowLookup` trap) | `E0275` solver overflow / `E0277` `BelowLookup` | SCT cycle trace in `notes` (skips `?hole` edges); HIR direct supertraits keep mutual `__CanCall` cycles query-safe |
| `typed_hole` | Post-2B (`holes`) | `E0277: Hole: HasEval` | Full `HoleInfoView` + LSP quick-fixes + `fill-holes` |
| `let_bound_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `_Let_d` / `Block__CanCall` | Pretty `expected` bound vs `found` `let` RHS type |
| `scrutinee_type_mismatch` | 2B (`solver`) | `E0277` (`Elim` unsatisfied) | Pretty `expected` domain `Value` vs `found` scrutinee type |
| `struct_field_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `Interface` | Pretty `expected` field bound vs `found` RHS type |
| `return_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `HasEval` / `ArmCheck` / `_ReturnCheck` | Pretty `expected` return bound vs `found` body/arm result |
| `value_param_def_eq` | Post-2B (`value_param_eq`) | `E0284` on `Value`-typed param `where D: IsDefEq<Rhs>` | Directs to `:=` inside `du_t3::program!`, flipped `Rhs: IsDefEq<D>`, boolean `zfn` gate (`EqNat`), or specialized `impl` |
| `assert_eq_mismatch` | 2B (`def_eq`) & 3 (`emitter`) | `E0271` on `IsDefEq` | Pretty normalized `expected` vs `found` terms under `HasEval::__NF` |
| `call_mismatch` | 2B (`solver`) & 3 (`emitter`) | `E0277` / `E0271` on `__CanCall` / `HasEval` / `ReturnCheck` / `ArmCheck` | Pretty-printed failing call or attachment obligation |
| `infer_type_mismatch` | 3 (`emitter`) | `E0271` on `InferType::Type` | Pretty-printed `AsType` mismatch |
| `solver_overflow` | 2B (`solver`) & 3 (`emitter`) | `E0275` recursion limit | Surfaces which DTT term overflowed evaluation |

### The Five Blessed `.stderr` Snapshots (`crates/cargo-du-t3/tests/snapshots/`)

| Snapshot | Locks down |
|---|---|
| `bad_let_bound_recursive_preemption.stderr` | ``[dtt] let binding `S` ... expects `Mode::Value`, but `Double<N>` has type `Nat::AsType` `` — recursive `let`-bound preempted with the pretty domain diff (raw `E0275` absent) |
| `missing_arm_vec.stderr` | ``[dtt] non-exhaustive match on `Vec` ... missing `VNil` `` + `VNil<T> => ...` help arm |
| `missing_atb_vec.stderr` | Paired `E0107` + ``[dtt] match on indexed domain `Vec` ... must explicitly bind index `N` `` with the `Vec::Value<T, N>` fix-it |
| `nonvacuity_wrong_assert_eq.stderr` | ``[dtt] definitional equality failed: expected `List::Cons<...>`, found `List::Cons<...>` `` with full normalized chains |
| `sct_mutual_cycle.stderr` | Two `[dtt] potential non-termination` errors with `cycle: Ping -> Pong -> Ping` / `Pong -> Ping -> Pong` traces |