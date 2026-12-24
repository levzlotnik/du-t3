# Staged Tier-2 Agent Evals (`evals_staged/`)

Four orthogonal Tier-2 evaluations staged for review before promotion to `evals/`.
Unlike Tier-1 (`evals/b1_numerics`–`b4_runtime`, which test hole-filling inside
pre-scaffolded `zfn`s), B5–B8 test distinct real-world engineering workflows:

| ID | Directory | Workflow | Core Skill Tested |
|---|---|---|---|
| **B5** | `evals_staged/b5_kernels` | `new_feature` | Userspace generic `where` clauses (`:=`, `Eval<L> = R`, `Idx := Expr`, `use zfn`, `<Zfn as Dom::Value>::ITEM` UFCS) & `NbE -> Mono` quoting aliases |
| **B6** | `evals_staged/b6_fix_suite` | `fix` | Diagnosing & repairing 7 broken DTT anti-patterns (non-termination `BelowLookup` trap, missing GADT ATB/`=> !`, missing `use zfn`, kind-tag mismatch + shadowed param, `=` vs `:=`, `AsDynTrait` vs `Value`, compute-block off-by-one) |
| **B7** | `evals_staged/b7_typestate` | `new_feature` | Greenfield DTT domain architecture from a test contract (zero pre-written `zenum`/`zstruct`/`zfn`/holes: `TxMode`, `AuditEntry::AsDynTrait`, borrowed `'a` `Tx<'a, M, Depth>`, `$crate` `macro_rules!`, 3 `compile_fail` doctests) |
| **B8** | `evals_staged/b8_multi_mod` | `new_feature` | 4-module composition: kind-tagged cross-module `use`, `zstruct` GATs + default `const`, cross-module `impl zfn` Pi attachments, large elimination `TagSort<K>: Type`, and exact-length `WireBuf` `where` clauses |

All four reference solutions were verified cleanly with `cargo-du-t3 check`,
`cargo-du-t3 test` (runtime + `compile_fail` doctests), and
`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` before stubbing/injecting the
eval seeds.
