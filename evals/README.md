# `du-t3` Evaluations & Benchmarks (`evals/`)

All 22 end-to-end LLM coding evaluations for `du-t3` live under this single directory alongside the unified `manifest.json` and host-side utility scripts. Every eval crate is a standalone offline Cargo workspace depending solely on `du-t3` and runs inside the isolated [`docker/coder`](../docker/coder/) container harness with kernel-enforced `:ro` overlays (`.eval-ro` + `--ro-tests`).

## Directory Structure

```text
evals/
├── README.md                  # You are here
├── manifest.json              # Machine-readable catalog for all 22 tasks (paths, workflows, prompts, RO/writable scope, holes)
├── scripts/
│   ├── run_eval.py            # Parallel eval/suite runner over manifest.json + docker/coder/run.sh + automatic scope audit
│   ├── audit_scope.py         # Gate, exit-code, finish=length, and changes.diff scope auditor
│   ├── verify_evals.py        # Manifest integrity, .eval-ro/tests parity, and optional _solved/hole compiler checks
│   ├── extract_trajectories.py # Aggregate token, latency, throughput, tool-call, and SQLite telemetry extractor
│   └── inspect_trajectory.py  # Full verbatim reasoning, tool-call, gate, and diff trajectory viewer
├── benchmarks/                # 8 standalone DX benchmark seeds (B1–B4 Tier-1 holes, B5–B8 Tier-2 workflows)
│   ├── b1_numerics/ ... b4_runtime/
│   └── b5_kernels/  ... b8_multi_mod/
└── dataset/                   # 14 paired (_unsolved + _solved) evaluation crates (U1–U6 userspace, T1–T8 workflows)
    ├── _unsolved/             # Eval seeds (stubs, holes, injected bugs, or untyped Rust)
    └── _solved/               # Verified reference solutions (byte-identical tests/ and .eval-ro)
```

---

## Task Catalog (22 Evals across 4 Suites)

### 1. Tier-1 Orthogonal Hole-Filling Benchmarks (`suite: tier1`, 43 holes)

| Short | ID | Path | Workflow | Holes | Feature Slice |
|---|---|---|---|---:|---|
| **B1** | `b1_numerics` | `evals/benchmarks/b1_numerics` | `fill_holes` | 15 | Fixed-width doubling tower (`TNibble`, `TUint8`..`TUint1024::Mul -> TUint2048`, `_Let_d` diamond DAGs, Karatsuba, `Reify`/`ReifyHex`) |
| **B2** | `b2_gadt` | `evals/benchmarks/b2_gadt` | `fill_holes` | 10 | ATB-indexed `TVec`/`TFin`, `=> !` impossible arms, `PiMotive`, depth-2 `below`/`BRecOn`, `where IsDefEq` |
| **B3** | `b3_pi` | `evals/benchmarks/b3_pi` | `fill_holes` | 10 | `decl zfn`, direct `impl zfn ... for Target<...>;`, higher-order combinators, large elimination `Fam<N>: Type` |
| **B4** | `b4_runtime` | `evals/benchmarks/b4_runtime` | `fill_holes` | 8 | Stateful `zenum`, `zstruct` with `'a`/`const`/`fn`, `AsDynTrait`, domain-attached `macro_rules!`, `compile_fail` doctest |

### 2. Tier-2 Multi-Workflow Engineering Benchmarks (`suite: tier2`)

| Short | ID | Path | Workflow | `compile_fail` | Core Skill Tested |
|---|---|---|---|---:|---|
| **B5** | `b5_kernels` | `evals/benchmarks/b5_kernels` | `new_feature` | 5 | Userspace generic `where` clauses (`:=`, `Eval<L> = R`, `Idx := Expr`, `use ... is zfn` / `extern ... is zfn`, `<Zfn as Dom::Value>::ITEM`) & `NbE -> Mono` quoting aliases |
| **B6** | `b6_fix_suite` | `evals/benchmarks/b6_fix_suite` | `fix` | 0 | Diagnosing & repairing 7 broken DTT anti-patterns (`BelowLookup` trap, missing ATB/`=> !`, missing `use ... is zfn` / `extern ... is zfn`, kind-tag mismatch, `=` vs `:=`, `AsDynTrait` vs `Value`, off-by-one compute block) |
| **B7** | `b7_typestate` | `evals/benchmarks/b7_typestate` | `new_feature` | 3 | Greenfield `#![forbid(unsafe_code)]` transactional typestate (`TxMode`, `AuditEntry::AsDynTrait`, borrowed `'a` `Tx<'a, M, Depth>`, `$crate` `macro_rules!`) |
| **B8** | `b8_multi_mod` | `evals/benchmarks/b8_multi_mod` | `new_feature` | 1 | 4-module composition: kind-tagged cross-module `use`, `zstruct` GATs + default `const`, cross-module `impl zfn`, large elim `TagSort<K>: Type`, exact-length `WireBuf` |

### 3. Userspace Paired Dataset (`suite: userspace`, `_unsolved/` + `_solved/`)

| Short | ID | Workflow | Runtime tests | `compile_fail` | Domain |
|---|---|---|---:|---:|---|
| **U1** | `u1_zero_copy_frame` | `new_feature` | 3 | 2 | Zero-copy frame reader/writer, checksum/framing helpers, out-of-bounds guards |
| **U2** | `u2_signal_pipeline` | `new_feature` | 3 | 3 | Typed `Signal1D` DSP pipeline (`Conv1D`, `Downsample`, `Concat`, `Split`, `Sequential`) |
| **U3** | `u3_columnar_table` | `new_feature` | 3 | 2 | Typed columnar table (`select`, `project`, `filter`, `concat_schemas`, `AsDynTrait` rows) |
| **U4** | `u4_typestate_io` | `new_feature` | 3 | 2 | Borrowed typestate client over mock transport (handshake/auth/framed I/O gates) |
| **U5** | `u5_units_ledger` | `new_feature` | 2 | 4 | Zero-overhead `Qty`/`Money` operator traits & `FxRate` using `TOption`-gated `MulUnit` |
| **U6** | `u6_upgrade_untyped` | `new_feature` | 2 | 2 | Upgrading a runtime-checked ring buffer into compile-time `Ring<T, Cap, Len>` |

### 4. Targeted Workflow Paired Dataset (`suite: workflows`, `_unsolved/` + `_solved/`)

| Short | ID | Workflow | Runtime tests | `compile_fail` | Holes | Focus |
|---|---|---|---:|---:|---:|---|
| **T1** | `t1_typed_ast_eval` | `fill_holes` | 2 | 1 | 5 | Typed GADT AST evaluators (`EvalNat` / `EvalBool`) |
| **T2** | `t2_fix_recursion_gadt` | `fix` | 4 | 0 | 0 | Repairing 7 recursion, GADT, and runtime bugs |
| **T3** | `t3_fix_lifetimes_pi` | `fix` | 3 | 1 | 0 | Repairing 7 borrowed-lifetime, cross-module `use`, Pi, and GAT bugs |
| **T4** | `t4_refactor_add_ctor` | `new_feature` | 2 | 0 | 0 | Adding `Pause`/`Paused` constructors across a 3-module state machine |
| **T5** | `t5_refactor_extract_pi` | `new_feature` | 3 | 0 | 0 | Refactoring 6 duplicated traversals into `decl zfn NatFn` + generic combinators |
| **T6** | `t6_micro_holes` | `fill_holes` | 3 | 0 | 5 | Five micro-holes covering `zfn`, compute blocks, `zstruct`, Pi, and reification |
| **T7** | `t7_micro_where_clauses` | `new_feature` | 2 | 2 | 0 | Four userspace generic functions with `Value`-color `where` clauses |
| **T8** | `t8_compile_fail_authoring` | `new_feature` | 2 | 3 | 0 | Runtime invariant gates + authoring genuine `compile_fail` doctests |

---

## Quick Start

### 1. Build (or Load) the Coder Image

From the repository root:

```bash
docker build -f docker/coder/Dockerfile -t du-t3-coder:latest .
```

### 2. List & Run Evals (`evals/scripts/run_eval.py`)

`run_eval.py` reads `evals/manifest.json`, copies each golden seed to a fresh scratch directory under `/tmp/opencode/`, runs `docker/coder/run.sh` in parallel, preserves trajectories under `semantics_probes/dx_loop_logs/`, and automatically runs `audit_scope.py` when finished.

```bash
# List all 22 tasks
python3 evals/scripts/run_eval.py --list

# Preview a full suite without launching Docker
python3 evals/scripts/run_eval.py --suite tier1 --dry-run

# Run specific tasks by ID or short ID
python3 evals/scripts/run_eval.py B1 u5_units_ledger \
  --model <provider>/<model> \
  --campaign smoke --iter 1 --jobs 2

# Run an entire suite (tier1 | tier2 | userspace | workflows | benchmarks | dataset | all)
python3 evals/scripts/run_eval.py --suite all \
  --model <provider>/<model> \
  --campaign epoch1 --iter 1 --jobs 4 --timeout 1800
```

Pass `--host-network` or `--add-host-gateway` when targeting an LLM server on host `localhost`.

### 3. Audit Scope & Gates (`evals/scripts/audit_scope.py`)

A trial passes **only** when:
1. `gates_ok == true` (`cargo-du-t3 check`, `cargo test` including doctests, `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`, and `<1000` LoC),
2. `agent_exit_code == 0`,
3. **Zero `finish=length` turns**, and
4. Every file in `changes.diff` is within `writable_files` and never touches `.eval-ro` / `tests/` / `Cargo.toml`.

```bash
python3 evals/scripts/audit_scope.py semantics_probes/dx_loop_logs/epoch1-*
python3 evals/scripts/audit_scope.py semantics_probes/dx_loop_logs/epoch1-* --json
```

### 4. Inspect & Extract Trajectories

```bash
# Human-readable verbatim reasoning, tool calls, gates, and diff for one trial
python3 evals/scripts/inspect_trajectory.py <log-dir> --tools-only
python3 evals/scripts/inspect_trajectory.py <log-dir> --reasoning-only
python3 evals/scripts/inspect_trajectory.py <log-dir> --turn 5

# Aggregate tokens, latency, generation t/s, tool counts, and SQLite metadata across runs
python3 evals/scripts/extract_trajectories.py semantics_probes/dx_loop_logs/epoch1-* \
  --json /tmp/opencode/epoch1-metrics.json
```

### 5. Maintainer Verification (`evals/scripts/verify_evals.py`)

```bash
# Fast offline integrity check (manifest paths, Cargo.toml deps, .eval-ro parity, hole markers, tests/ identity)
python3 evals/scripts/verify_evals.py

# Full compiler check on all 6 fill_holes seeds and all 14 _solved reference crates
python3 evals/scripts/verify_evals.py --check-holes --check-solved
```

---

## Dataset Design Notes

- `t1_typed_ast_eval` uses two typed evaluators (`EvalNat` and `EvalBool`) rather than a single large-elimination `ValSort` family.
- `t4_refactor_add_ctor` uses a local `EventList` cons-list for replay while exercising the full four-constructor state machine and runtime dispatch.
- `u5_units_ledger` gates `Mul` via `TOption::IsSome<...> := TBool::True` and `Eval<TOption::UnwrapOr<...>>` (zero hand-rolled type-level lookup traits).
- `u6_upgrade_untyped/_unsolved` starts from a working ordinary Rust ring buffer with runtime `assert!`/`Option` checks, sharing the exact same typed `tests/ring_pass.rs` contract as `_solved`.
