# Diagnostics Map — DTT Failure Modes × Rustc Codes

Correspondence between high-level DTT failure modes and the rustc diagnostics
that enforce them under the uniform `{formation, intro, elim, conv}` ABI.
Acceptance is always rustc's: every obligation is a real Rust trait bound or
coherence/privacy rule.

All rows below are live-verified on **rustc 1.99.1 (edition 2024)** by the
failing corpus runner (`cargo test -p du-t3-corpus --test fail`), with fixtures
under `crates/du-t3-corpus/tests/ui/`.

| DTT failure mode | Plain `rustc 1.99.1` enforcement | `du-t3-driver` (`after_expansion` / `DttEmitter`) | Corpus fixture (`crates/du-t3-corpus/tests/ui/`) |
|---|---|---|---|
| Non-vacuity (false `AssertEq` after normalization) | `E0277` (`AssertEq` unsatisfied on normalized LHS vs RHS) | Phase 3 `DttEmitter` (`[dtt] definitional equality failed`) | `nonvacuity_wrong_assert_eq.rs` |
| Non-exhaustive `match` on `zenum` (missing arm) | `E0046` (`missing: \`Cons\``) | Phase 2A preempts (`[dtt] non-exhaustive match` + arm skeleton) | `missing_arm_zenum.rs` |
| Non-exhaustive `match` inside `zfn as Sig` | `E0046` (`missing: \`Nil\``) | Phase 2A preempts (`[dtt] non-exhaustive match` + arm skeleton) | `missing_arm_zfn_as.rs` |
| Non-exhaustive `match` on expression scrutinee | `E0046` (`missing: \`Succ\``) | Phase 2A preempts (`[dtt] non-exhaustive match` + arm skeleton) | `missing_arm_expr_scrutinee.rs` |
| Wrong field bound in match arm pattern | `E0271` (+ companion `E0284`) | Phase 2A preempts (`[dtt] match arm bound mismatch`) | `wrong_arm_field_bound.rs` |
| Extra partial bound in match arm pattern (`+ ExtraTrait`) | *(open gap in plain rustc)* | Phase 2A closes (`[dtt] match arm bound mismatch`) | `crates/du-t3-driver/tests/driver.rs` |
| Determinism violation (overlapping match arms) | `E0119` (conflicting `Input` impls on `Arm*`) | Phase 2A preempts (`[dtt] duplicate match arm` with both spans) | `duplicate_arm_determinism.rs` |
| Calling an impossible `=> !` arm directly (`TVec::Head<VNil>`) | `E0277` (`ArmVNil: Domain` not satisfied) | Phase 3 `DttEmitter` (`[dtt] DTT call/signature mismatch`) | `impossible_arm_direct_call.rs` |
| Missing `zstruct` item in struct literal | `E0046` (`missing: \`MAX_RETRIES\``) | Phase 2A preempts (`[dtt] incomplete ... literal`) | `missing_zstruct_item.rs` |
| Wrong field type in `zstruct` literal | `E0277` + `E0271` | Phase 2B preempts (`[dtt] field \`Tag\` of ... expects ...`) | `wrong_zstruct_field_type.rs` |
| Cross-crate rogue membership (`zenum`, `zstruct`, `decl zfn`) | `E0277` (`Sealed` not implemented) | Phase 2A preempts (`[dtt] cannot implement sealed DTT domain`) | `rogue_gate_cross_crate.rs` |
| Rogue `impl InferType` targeting a DTT domain | *(open gap in plain rustc)* | Phase 2A closes (`[dtt] rogue \`InferType\` impl`) | `crates/du-t3-driver/tests/driver.rs` |
| Non-terminating recursion (direct or mutual) | *(deferred until concrete call site)* | Phase 2A closes via SCT (`[dtt] potential non-termination`) | `crates/du-t3-driver/tests/driver.rs` |
| Naming private domain seal from downstream | `E0603` (`module \`seal\` is private`) | Phase 3 `DttEmitter` (`[dtt] domain seal privacy`) | `seal_path_private.rs` |
| Higher-order signature mismatch (`Apply` / `AsTrait`) | `E0277` (`AsTrait` / `InDomain` / `Domain` not satisfied) | Phase 3 `DttEmitter` (`[dtt] DTT call/signature mismatch`) | `wrong_signature_apply.rs` |
| Ill-typed `let` binding in `ComputeBlock` (direct RHS) | `E0277` | Phase 2B preempts (`[dtt] let binding \`S\` ... expects ...`) | `bad_let_bound_direct.rs` |
| Ill-typed `let` binding in `ComputeBlock` (recursive callee RHS) | `E0271` + `E0277` (direct mismatch under `CanCall` / `Domain`, no `E0275`) | Phase 2B preempts cleanly (`[dtt] let binding \`S\` ... expects ...`) | `bad_let_bound_recursive_preemption.rs` |
| Ill-typed expression scrutinee in `match` (recursive callee) | `E0271` + `E0277` (direct mismatch under `CanCall` / `Domain`, no `E0275`) | Phase 2B preempts cleanly (`[dtt] match scrutinee ... expects ...`) | `bad_scrutinee_expr_type.rs` |
| Non-exhaustive `match` on ATB-indexed `zenum` (`Vec`) | `E0046` (`missing: \`VNil\``) | Phase 2A preempts (`[dtt] non-exhaustive match` + arm skeleton) | `missing_arm_vec.rs` |
| Missing `Idx = ...` ATB binding on indexed `zenum` `match` | *(open in plain rustc)* | Phase 2A closes (`[dtt] match on indexed domain ... must explicitly bind index`) | `crates/du-t3-driver/tests/driver.rs` |
| False ATB index binding on indexed `zenum` `match` | `E0271` (`_scrut_atb_check`) | Phase 3 `DttEmitter` | `bad_scrut_atb_vec.rs` |
| Index mismatch at GADT call site (`VecHead` on `VNil`, `VecZip` mismatched lengths, `Vec` in `List`, `VecHeadHelper` on `VNil` + `Tt`) | `E0271` (expected vs found normalized index) | Phase 3 `DttEmitter` | `vec_head_on_vnil.rs`, `vec_zip_mismatched_lengths.rs`, `vec_wrong_len_in_list.rs`, `vec_head_helper_vnil_tt.rs` |
| Ill-typed arm return RHS | `E0277` / `E0271` | Phase 2B preempts (`[dtt] return expression ... does not satisfy`) | `crates/du-t3-driver/tests/driver.rs` |
| Surface syntax / removed keyword error | spanned `compile_error!` | proc-macro expansion | `bad_syntax_unknown_keyword.rs` |
| Inferred `match` on a compound expression (no `as Dom::AsTrait<...>`) | spanned `compile_error!` (*requires an explicit scrutinee type*) | proc-macro expansion | `inferred_match_needs_type.rs` |
| Inferred `match` on a variable whose bound is not a `Domain::AsTrait<...>` point judgement | spanned `compile_error!` (*cannot infer the scrutinee type*) | proc-macro expansion | `inferred_match_non_astrait_bound.rs` |
| Inferred `match` on an indexed variable whose inherited index binding carries no `: Bound` (the witness's motive parameter is unbounded, so `Vec::Motive`'s declared `type N: Nat::AsTrait` is unsatisfied; the arms are also ill-typed at the concrete index) | `E0277` (witness) + `E0271` (arms) | Phase 3 `DttEmitter` | `inferred_match_indexed_atb.rs` |
| ATB index binding written without `: Bound` on an index declared with one (`N = V::N` against `<N: Nat::AsTrait>`) | `E0277` (*required by a bound in `Vec::Motive::N`*) | Phase 3 `DttEmitter` | `bad_scrut_atb_missing_bound.rs` |
| Inferred `match` on a name that is not an in-scope variable | spanned `compile_error!` (*cannot infer the scrutinee type ... is not an in-scope variable*) | proc-macro expansion | `inferred_match_unknown_variable.rs` |
| Inferred `match` on an unbounded variable (`<X>` declared without a bound) | spanned `compile_error!` (*cannot infer match scrutinee type for unbounded variable*) | proc-macro expansion | `inferred_match_unbounded_variable.rs` |
| Inferred `match V` on an indexed variable that carries no index binding (`V: Vec::AsTrait<T>`) | `E0046` + `E0049` (the witness's `Motive` lacks the index) | Phase 2A preempts (`[dtt] match on indexed domain ... must explicitly bind index`) | `crates/du-t3-driver/tests/driver.rs` |
| Empty `let` bound (`let X: = N;`) | spanned `compile_error!` (*expected bound after `:` in `let` binding*) | proc-macro expansion | `bad_let_empty_bound.rs` |
| Empty bound on a constructor argument (`Head:`) | spanned `compile_error!` (*expected bound after `:` in argument*) | proc-macro expansion | `bad_ctor_empty_bound.rs` |
| Empty bound on a `zstruct` `type` item (`type Tag:;`) | spanned `compile_error!` (*expected bound after `:` in zstruct item*) | proc-macro expansion | `bad_zstruct_empty_bound.rs` |
| Ill-typed `let` inside `{ let ...; match ... }` | `E0271` + `E0277` (no `E0275`) | Phase 2B preempts (`[dtt] let binding \`S\` ... expects ...`) | `bad_let_bound_in_block_match.rs` |
| Failing `where AssertEq<...>` precondition at a `zfn` call site | `E0277` (`AssertEq` unsatisfied on the normalized arguments) | Phase 3 `DttEmitter` | `where_assert_eq_precondition.rs` |
| Failing `where T: Clone` precondition at a `decl zfn` `Apply` | `E0277` (`Clone` unsatisfied) | Phase 3 `DttEmitter` | `where_trait_bound_precondition.rs` |
| Bare `where` predicate without a subject (not `AssertEq<L, R>`) | spanned `compile_error!` (*`where` predicates need a subject*) | proc-macro expansion | `where_bare_predicate.rs` |
| `impl Dom { ... }` targeting a name that is not a `zenum` / `zstruct` declared in the same `program!` block (unknown name, a `zfn`, or a domain from another block) | spanned `compile_error!` (*impl block target `...` must be a `zenum` or `zstruct` declared in the same `du_t3::program!` block*) | proc-macro expansion | `impl_unknown_target.rs`, `impl_target_not_domain.rs`, `impl_target_other_block.rs` |
| Associated `zfn` parameter redeclaring an `impl` parameter | spanned `compile_error!` (*redeclares the parameter of the same name on `impl`*) | proc-macro expansion | `impl_param_shadowed.rs` |
| `Self` receiver named in a top-level `zfn` (outside `impl Dom`) — as a parameter or in the body | spanned `compile_error!` (*the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`*) | proc-macro expansion | `self_outside_impl.rs`, `self_outside_impl_body.rs` |
| `Fin::lit!(i below n)` with `i >= n` (including `n = 0`) | spanned `compile_error!` (*Fin literal index 5 must be strictly below bound 5*) | proc-macro expansion (`builtin_fin_lit!`) | `fin_lit_index_out_of_bounds.rs` |
| `Nat::lit!(n)` beyond the supported maximum (`256`) | spanned `compile_error!` (*is too large; the supported maximum is `256`*) | proc-macro expansion (`builtin_nat_lit!`) | `nat_lit_too_large.rs` |
| Missing required `zstruct` method on `Interface` impl | `E0046` (`not all trait items implemented`) | Phase 2A / rustc | `missing_zstruct_method.rs` |
| Calling a non-dyn-compatible `zstruct` method through `AsDynTrait` | `E0599` (excluded from `AsDynTrait`) | rustc type checking | `non_dyn_compatible_method.rs` |
| Lifetime parameter mismatch on a borrowed `zstruct` / `zenum` | `E0597` / lifetime error | rustc borrow/lifetime checker | `lifetime_mismatch.rs` |
| Non-exhaustive `match` / missing ATB binding / non-terminating recursion in an associated `zfn` of `impl Dom { ... }` | `E0046` / `E0046` + `E0049` / *(deferred)* | Phase 2A preempts (`[dtt] non-exhaustive match`, `[dtt] match on indexed domain`, `[dtt] potential non-termination in \`Bool::Spin\``) | `crates/du-t3-driver/tests/driver.rs` |
