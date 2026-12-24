# `du-t3` Evaluation Dataset

Fourteen orthogonal evaluation crates, each shipped as a verified reference
(`_solved/<task>/`) and an eval seed (`_unsolved/<task>/`). Every crate is a
standalone offline workspace depending only on `du-t3` by path.

## Verification

Each `_solved/<task>/` was verified with:

```sh
cargo-du-t3 check
cargo-du-t3 test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```

All 14 solved crates pass all three commands with zero warnings. The two
`fill_holes` seeds report exactly their declared holes with
`total_errors: 0` and empty `rustc_errors`; every `fix` / `new_feature` seed
fails its test contract as intended.

`tests/` and `.eval-ro` are byte-identical between each `_solved` and
`_unsolved` pair. The only exception is `t8_compile_fail_authoring`, where the
agent authors doctests in the writable `src/gates.rs`.

### Toolchain caveat

The prebuilt `target/release/cargo-du-t3` in the repository was stale relative
to the current `du-t3-core` metadata and ICEs on clean crates
(`missing associated_item_or_field_def_ids for du_t3_core::Eval`). To avoid
writing outside `evals_dataset/`, verification used a fresh `cargo-du-t3`
built from the current source into a temporary
`evals_dataset/.tooling-target/` directory. That temporary toolchain and all
crate `target/` / `Cargo.lock` artifacts were removed after verification.

## Task index

| ID | Group | Workflow | Runtime tests | `compile_fail` doctests | Holes | Status |
|---|---|---|---:|---:|---:|---|
| `t1_typed_ast_eval` | B | `fill_holes` | 2 | 1 | 5 | verified |
| `t2_fix_recursion_gadt` | B | `fix` | 4 | 0 | 0 | verified |
| `t3_fix_lifetimes_pi` | B | `fix` | 3 | 1 | 0 | verified |
| `t4_refactor_add_ctor` | B | `new_feature` (refactor) | 2 | 0 | 0 | verified |
| `t5_refactor_extract_pi` | B | `new_feature` (refactor) | 3 | 0 | 0 | verified |
| `t6_micro_holes` | B | `fill_holes` | 3 | 0 | 5 | verified |
| `t7_micro_where_clauses` | B | `new_feature` (micro) | 2 | 2 | 0 | verified |
| `t8_compile_fail_authoring` | B | `new_feature` | 2 | 3 | 0 | verified |
| `u1_zero_copy_frame` | A | `new_feature` | 3 | 2 | 0 | verified |
| `u2_signal_pipeline` | A | `new_feature` | 3 | 3 | 0 | verified |
| `u3_columnar_table` | A | `new_feature` | 3 | 2 | 0 | verified |
| `u4_typestate_io` | A | `new_feature` | 3 | 2 | 0 | verified |
| `u5_units_ledger` | A | `new_feature` | 2 | 4 | 0 | verified |
| `u6_upgrade_untyped` | A | `new_feature` (refactor) | 2 | 2 | 0 | verified |

Totals: 37 runtime tests and 22 `compile_fail` doctests.

## Design notes

- `t1_typed_ast_eval` uses two typed evaluators (`EvalNat` and `EvalBool`)
  rather than a single large-elimination `ValSort` family. This is the
  task's allowed "typed runtime evaluator" alternative and avoids a generic
  `Eval<ValSort<Ty>>` limitation.
- `t4_refactor_add_ctor` uses a local `EventList` cons-list for replay because
  a recursive `TVec` traversal with a cross-module `Head: Event::Value` arm
  bound hit a macro limitation. The full four-constructor state machine and
  runtime dispatch are still exercised.
- `u5_units_ledger` uses the clean `TOption` design: `MulUnit<A, B>` returns
  `TOption::Some`/`None`, and `Mul` is gated by
  `TOption::IsSome<...> := TBool::True` with
  `Eval<TOption::UnwrapOr<...>>` as the output unit. There are no hand-rolled
  type-level lookup traits.
- `u6_upgrade_untyped/_unsolved` is a working ordinary Rust ring buffer with
  runtime `assert!`/`Option` checks and an untyped unit test; the typed
  `tests/ring_pass.rs` contract is identical to the solved crate.

## Layout

- `_solved/<task>/` — complete reference solution.
- `_unsolved/<task>/` — eval seed (holes, bugs, stubs, or untyped starting
  code) with identical `tests/` and `.eval-ro`.
- `.eval-ro` — protected read-only files for the eval harness.
- `manifest.json` — machine-readable task metadata, prompts, writable/read-only
  files, test counts, and hole lists.
