# T1 — Workspace + the `dtt` foundation crate

**Depends on:** nothing. **Writes:** workspace root `Cargo.toml`, `crates/dtt/`,
empty crate shells for `crates/dtt-macros/`, `crates/dtt-corpus/`, `crates/dtt-driver/`.

## Canon (read first)

- `full_project.md` §Background, §Project Structure, §`dtt` — the crate spec.
- `tmp/probe-16/base.rs` — **the kernel source**: the idempotent `univ` module
  (`LSucc`/`LMax` with the reflexive blanket + 6 cross rows, 3 reflexive rows deleted),
  the judgement machinery, Eq, concrete fixture types, and the regression teeth.
- `tmp/probe-15/pos.rs` — the Eq module and teeth spellings (same content, other layout).
- `FINDINGS.md` §1 (kernel rulings, incl. the reflexive-blanket findings).

## Spec

1. Workspace `Cargo.toml` at the repo root: `[workspace]` with `members = ["crates/*"]`,
   shared `[workspace.package]` (edition 2024), `[workspace.dependencies]` for
   `proc-macro2`/`quote`/`trybuild` (used later; declare now, resolve once).
2. `crates/dtt/` — populate **from `tmp/probe-16/base.rs`**, reorganized per `full_project.md`:
   - `src/univ/mod.rs` — `Univ` (sealed), `L0/L1/L2`, `Type<W: Univ>`, `Prop`,
     `InferUniv`, `InferType`/`TypeCheck` (+ kernel blanket), `InferProp`/`PropCheck`
     (+ blanket), `TypeFamily { InU, OutU }`, `PropFamily { InU }` (no output ATB —
     the no-large-elimination guard), `Assert` (+ blanket).
   - `src/univ/algebra.rs` — `LSucc` (L0→L1, L1→L2, **NO impl for L2** — the Girard cap),
     `LMax` (6 concrete cross rows + `impl<U: Univ> LMax<U> for U { type Out = U; }`,
     the reflexive blanket; NO `LSucc` analog), the seals (`SealedLSucc`/`SealedLMax`
     as in base.rs, blanket-implemented for `U: Univ` inside the module),
     `Max`/`Succ` aliases, `OfTerm`/`OfType`.
   - `src/eq.rs` — the foundational Eq module: Prop-tier formation (`AsProp`,
     `AsTrait: Gate + PropCheck<...>`), `Refl` with the **UIP implant** (`type Y = X`),
     the promotion path, the `PropFamily` elim hook. Port verbatim from the baselines.
   - `src/lib.rs` — the prelude re-exports.
   - **Do NOT port `List`** (it is a `zenum`, macro-emitted later) and do not port any
     zfn/Pi machinery (T5/T6 territory).
3. Empty shells: `crates/dtt-macros` (a proc-macro crate with a placeholder `#[proc_macro]`
   that panics "T2 will populate this"), `crates/dtt-corpus` (empty `lib.rs` depending on
   `dtt`), `crates/dtt-driver` (`lib.rs` with a doc comment only — its Cargo.toml may
   note the rustc_private pinning, no code).
4. Port the kernel **teeth** from base.rs as compile-time assertions in `crates/dtt`:
   `const _: ()` items or `#[test]`-free static assertions for the positives —
   `Succ<L0>: Assert<L1>`, the Max concrete/cross table results, Eq UIP normalization
   (`<Refl<..> as AsTrait>::Y ↝ X`), the idempotence discharge at an abstract point
   (`fn idem<U: Univ>() where U: LMax<U>` callable). Compile-failure tests (the cap,
   E0277s) are NOT unit-testable here — they come with trybuild in T4.

## Acceptance

- `cargo build` green at the workspace root; all four crates resolve.
- `crates/dtt` compiles standalone; every ported tooth passes as a compile-time assertion.
- `cargo test -p dtt` green (whatever unit tests the porting naturally creates).
- `tmp/` untouched.

## Report

Per-file inventory of what was written; any deviation from base.rs spellings (there should
be none — port verbatim, reorganize only); the tooth list with pass status.
