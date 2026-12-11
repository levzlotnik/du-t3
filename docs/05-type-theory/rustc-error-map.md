# Dependent Type Error → Stable `rustc` Error Map

Because **`rustc` itself is the kernel**, every dependent-type violation translates deterministically into a specific stable `rustc` error code (or a spanned `du_t3::program!` `compile_error!`).

Use this index in the **DTT → `rustc` direction**: look up the type-theory mistake you wrote to see a minimal **Example**, **which `rustc` error fires**, **which underlying ABI obligation rejects it**, and **which live failing fixture** in `crates/du-t3-corpus/tests/ui/` (**57 UI fixtures** total) verifies it.

---

## 1. Inductive Types (`zenum`) & Pattern Matching (`match`)

| DTT Incorrect Usage | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **Non-exhaustive `match`** (omitted constructor arm) | `match V as Vec::AsTrait<T, N = V::N> { VCons<...> => Zero }` *(no `VNil`)* | **`E0046`** | `impl Dom::Matcher for _match_k::Matcher` is missing `type {Ctor}<...>` | `missing_arm_zenum.rs`, `missing_arm_vec.rs`, `missing_arm_expr_scrutinee.rs`, `missing_arm_zfn_as.rs` |
| **Duplicate constructor arm** (non-deterministic `match`) | `match M { Fast => Safe, Fast => Fast, Safe => Fast }` | **`E0119`** | Conflicting `impl`s emitted for the same constructor arm | `duplicate_arm_determinism.rs` |
| **Wrong pattern field bound** (incompatible bound on unpacked field) | `Succ<K: Mode::AsTrait> => Zero` *(expected `Nat::AsTrait`)* | **`E0271`** | `Arm{Ctor}` bound does not match `Dom::Matcher::{Ctor}` GAT bound | `wrong_arm_field_bound.rs` |
| **Matching on a value of the wrong domain** (ill-typed scrutinee) | `match Nat::Zero as Mode::AsTrait { Fast => ..., Safe => ... }` | **`E0277`** | Scrutinee does not implement `Dom::HasElim` | `bad_scrutinee_expr_type.rs` |
| **Directly evaluating an impossible `=> !` arm** | `ArmVNil<...>: Eval` *(calling `=> !` branch directly)* | **`E0277`** | `Arm{Ctor}` intentionally omits `impl Eval` | `impossible_arm_direct_call.rs` |
| **Omitting `as Dom::AsTrait` on a compound / unbounded / unknown scrutinee** | `match Mode::Safe { Fast => ..., Safe => ... }` or `match Q { ... }` | `compile_error!` | Macro scrutinee inference rejects ambiguous or non-variable scrutinees | `inferred_match_needs_type.rs`, `inferred_match_unknown_variable.rs`, `inferred_match_unbounded_variable.rs`, `inferred_match_non_astrait_bound.rs` |

---

## 2. Indexed Families (GADTs) & Definitional Equality (`IsDefEq`)

| DTT Incorrect Usage | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **False definitional equality** (`L: IsDefEq<R>` when normal forms differ) | `assert_defeq::<MapNat::Call<Double, List012>, List012>()` | **`E0271`** | `<L as Eval>::__DttEvalOut != <R as Eval>::__DttEvalOut` | `nonvacuity_wrong_assert_eq.rs`, `where_assert_eq_precondition.rs` |
| **Calling a non-empty-only function on an empty indexed value** | `VecHead::Call<Nat::AsType, Zero, Vec::VNil<Nat::AsType>>` | **`E0271`** | `<VNil as HasElim>::N == Zero` mismatches required `Succ<K>` | `vec_head_on_vnil.rs`, `vec_head_helper_vnil_tt.rs` |
| **Length / index mismatch between indexed arguments** | `VecZip::Call<..., VLen1, VLen2>` | **`E0271`** | ATB index projection `<V2 as HasElim>::N` mismatches `<V1 as HasElim>::N` | `vec_zip_mismatched_lengths.rs`, `vec_wrong_len_in_list.rs` |
| **Wrong ATB index equality on a `match` scrutinee** | `match V as Vec::AsTrait<T, N: Nat::AsTrait = Zero>` *(when `V::N = Succ<K>`)* | **`E0271`** | Scrutinee's `HasElim::Idx` mismatches `Idx = ...` in `as Dom::AsTrait<...>` | `bad_scrut_atb_vec.rs` |
| **Missing bound on an ATB index variable in `match`** | `match V as Vec::AsTrait<T, N = V::N>` *(missing `: Nat::AsTrait`)* | **`E0277`** | Index variable lacks its declared domain `AsTrait` bound | `bad_scrut_atb_missing_bound.rs`, `inferred_match_indexed_atb.rs` |

---

## 3. Dependent Records (`zstruct`), Lifetimes & Runtime Interop

| DTT Incorrect Usage | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **Missing required `type`, `const`, or `fn` item** in literal or `Interface` | `Config::AsTrait { type Tag = M; fn label() -> &'static str { "" } }` *(no `MAX_RETRIES`)* | **`E0046`** | `impl Dom::Interface` omits a non-defaulted item | `missing_zstruct_item.rs`, `missing_zstruct_method.rs` |
| **Ill-typed `type` field** in a `zstruct` literal | `Config::AsTrait { type Tag = Nat::Zero; ... }` *(expected `Mode::AsTrait`)* | **`E0277`** + **`E0271`** | Field RHS fails `Dom::Interface::Field`'s `AsTrait` / `TypeCheck` bound | `wrong_zstruct_field_type.rs` |
| **Calling a generic or by-value `self` method through `&dyn Dom::AsDynTrait`** | `fn f(h: &dyn Handler::AsDynTrait) { h.tagged::<u8>(); h.consume(); }` | **`E0599`** | Non-dyn-compatible methods are omitted from auto-emitted `AsDynTrait` | `non_dyn_compatible_method.rs` |
| **Escaping a short-lived borrow into a `'static` `zstruct`** | `fn short(s: &str) { needs_static(Borrowed::Data::new(StrRef(s))); }` | **`E0521`** | Standard Rust borrow check on `Dom::Data<'a, ..., I>` | `lifetime_mismatch.rs` |

---

## 4. Functions (`zfn`), Compute Blocks, Pi Signatures (`decl zfn`) & Attachments

| DTT Incorrect Usage | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **Ill-typed `let` binding in a `{ let ...; ... }` block** | `{ let S: Mode::AsTrait = Double::Call<N>; N }` | **`E0277`** (+ **`E0271`**; never `E0275`) | `_block_k::ComputeBlock` checks `let` RHS directly against its bound | `bad_let_bound_direct.rs`, `bad_let_bound_in_block_match.rs`, `bad_let_bound_recursive_preemption.rs` |
| **Unsatisfied Rust trait `where` precondition on a `zfn` call** | `Cloned::Call<NotClone, Zero>` *(requires `T: Clone`)* | **`E0277`** | Caller's type argument fails emitted `where` bound on `CanCall` / `Eval` | `where_trait_bound_precondition.rs` |
| **Attaching a `zfn` whose return type violates `Sig`** | `impl<N: Nat::AsTrait> AlwaysFast<N> as NatOp(N);` *(returns `Mode`)* | **`E0277`** | `adapters::pi_<hash>::Adapter` fails `Sig::ReturnCheck` | `attach_wrong_return_type.rs` |
| **Attaching a `zfn` with wrong GADT index or dependent codomain** | `impl<N: Nat::AsTrait> AlwaysZero<N> as DepPi(N);` | **`E0271`** | `Adapter` fails `Sig::ReturnCheck`'s ATB / `IsDefEq` codomain obligation | `attach_wrong_index.rs`, `attach_dep_codomain_mismatch.rs` |
| **Passing a lambda of the wrong Pi signature to `Sig::Call`** | `OtherSig::Call<NatOp::Lambda<Double::AsTerm>, Zero>` | **`E0277`** | Lambda does not implement `OtherSig::AsTrait` | `wrong_signature_apply.rs` |
| **Attachment param appears only inside an associated-type projection** | `impl<N, X: TypeCheck<Fam::Call<N>>> F<X> as Sig(X);` *(no direct `N` cell)* | `compile_error!` | Lowering rejects un-unifiable projection-only parameters in `impl ... as Sig;` | `attach_projection_only_param.rs` |
| **Using removed `zfn as Sig` syntax** | `zfn as NatOp Bad<N: Nat::AsTrait>: Nat::AsTrait { N }` | `compile_error!` | Parser directs author to `impl<...> [Name =] Zfn<...> as Sig<...>(...);` | `zfn_as_removed.rs` |
| **Non-terminating recursion** (plain `rustc` without `cargo-du-t3`) | `zfn Loop<N: Nat::AsTrait>: Nat::AsTrait { Loop::Call<N> }` | **`E0275`** | Trait-solver recursion limit overflow *(caught as `NonTermination` by `cargo-du-t3`)* | Preempted in `bad_let_bound_recursive_preemption.rs` (`EXPECT_ABSENT: E0275`) |

---

## 5. Domain Closure & Sealing

| DTT Incorrect Usage | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **Forging a cross-crate `impl Dom::formation::Gate`** | `struct Rogue; impl Nat::formation::Gate for Rogue {}` | **`E0277`** | `Gate` requires supertrait `seal::Sealed`, which `Rogue` cannot implement | `rogue_gate_cross_crate.rs` |
| **Naming or implementing `Dom::formation::seal::Sealed` outside `Dom`** | `impl Nat::formation::seal::Sealed for Rogue {}` | **`E0603`** | `formation::seal` is `pub(super)` (private outside `pub mod Dom`) | `seal_path_private.rs` |

---

## 6. Named Typed Holes (`?name`), `impl Dom` Hygiene & Builtin Literals

| DTT Incorrect Usage | Example | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|---|
| **Leaving a named typed hole (`?name`) unfilled in plain `rustc`** | `zfn Todo<N: Nat::AsTrait>: Nat::AsTrait { Nat::Succ<?inner> }` | **`E0277`** | `<zfn>::holes::<name>::Hole<Caps...>` intentionally omits `impl Eval` | `hole_named_fails_rustc.rs` |
| **Anonymous `?`, Rust keyword, or duplicate hole name in one `zfn`** | `?`, `?type`, or `?x` + `?r#x` in the same `zfn` | `compile_error!` | `lower/holes.rs` validates hole naming and per-function uniqueness | `hole_anonymous_rejected.rs`, `hole_keyword_rejected.rs`, `hole_duplicate_rejected.rs`, `hole_raw_duplicate_rejected.rs` |
| **Bad `impl Dom` target, shadowed `impl` param, or `Self` outside `impl`** | `impl Missing { ... }`, `zfn Id<Self>: ...`, `impl<T> W<T> { zfn F<T, Self> ... }` | `compile_error!` | Macro `impl Dom` scope & receiver hygiene checks | `impl_unknown_target.rs`, `impl_target_not_domain.rs`, `impl_target_other_block.rs`, `impl_param_shadowed.rs`, `self_outside_impl.rs`, `self_outside_impl_body.rs` |
| **Malformed syntax, empty bounds, or subjectless `where` predicate** | `theorem Foo {}`, `let X: = Zero;`, `where IsDefEq<A, B>` | `compile_error!` | Hand-rolled parser rejects malformed surface items with exact token spans | `bad_syntax_unknown_keyword.rs`, `bad_ctor_empty_bound.rs`, `bad_let_empty_bound.rs`, `bad_zstruct_empty_bound.rs`, `where_bare_predicate.rs`, `where_arity2_is_def_eq_rejected.rs` |
| **Out-of-range Peano or `Fin` literal** (`> 256` or `i >= n`) | `TNat::lit!(257)` or `TFin::lit!(5 below 5)` | `compile_error!` | `du-t3-builtins` enforces `MAX_LITERAL = 256` and `i < n` | `nat_lit_too_large.rs`, `fin_lit_index_out_of_bounds.rs` |
