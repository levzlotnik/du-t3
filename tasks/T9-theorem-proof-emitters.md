# T9 — The `theorem`/`proof` emitters (the reasoning layer)

**Depends on:** T7 + T8. **Writes:** `crates/dtt-macros/src/{analyze/statement.rs
(extend), plan/{theorem,proof}.rs, emit/{theorem,proof}.rs, emit/shared.rs (extend)}`;
`crates/dtt-corpus/` (the ConcatNil flagship); trybuild negatives.

## Canon (read first)

- `tmp/probe-17/` — **the golden** (T8's output; if T8 produced amendments, read its
  FINDINGS §7f entry first).
- `tasks/T7-theorem-proof-syntax.md` — the pinned grammar + desugar.
- `FINDINGS.md` §3 (the delegation regime — congr! lowering), §2 (Eq), §1 (the guard).
- The congr delegation spellings (`CTrait`/`AuxC`/`aux_seal`) — per the §3 record.

## Spec

### `theorem` emitter

The `Forall` formation — the Prop image of `decl zfn` (T5's emitter parameterized by
tier): `AsProp`, `Prop`-tier `Domain`, phantom motive, the Prop family (no output ATB),
`PropMotiveDomain` (+ Sized per law 19 — verify from the golden), `Interface` with
`Compute<Input: PropMotiveDomain<..>>: {the endpoint-free codomain sort}` — **p17's
central finding (§7f): the desugared statement CANNOT be carried by the ATB bounds** (the
GAT-param WF wall, `tmp/probe-17/err-pos-pass1.txt`); it is carried by the ctor-keyed arms
(assumption clauses) + the teeth — the `Lambda` analog +
blankets, `Apply`.

### `proof` emitter

Proof bodies, each lowering to validated machinery:

1. **`match`** (induction): the Prop-tier motive machinery (mirror of T6's CapMotive with
   `PropMotive`/`PropInd`), arms valued at `Eq::Refl`-shaped witnesses.
2. **direct witnesses**: ctor/witness expressions through the Eq intro.
3. **`Eq::congr!`**: the delegation regime — `CTrait` + pub+sealed `AuxC` + the diagonal
   iota at Refl + the total formation blanket, localized at the proof site (per
   `dtt_design.md` congr! and FINDINGS §3; the Eq hypothesis sits at the scrutinee's type).
4. **`by {Theorem}<{args}>`**: an appeal = `Apply` of the other theorem's proof family.

### Prop-tier `zstruct` emitter (scope broadened 2026-10-27)

The `prop` member marker: `prop MyProp: SomeProp<Self::X>;` emits the ATB **with the
sort bound** — `type MyProp: SomeProp::AsTrait<X = Self::X> + InferProp;` per the
**trait-split ruling (2026-10-27)**: `Prop`/`Type<U>` mark *formations* (the
`::AsType` side), `InferProp`/`InferType` judge *terms* (the `::AsTrait` side — the
F-T4-1 mirror: `+ InferType`, exact `+ PropCheck<SomeProp::AsProp<Self::X>>`);
`type` members stay `type X: Type<L0>;` (`Type<L0>` is the formation-side sort).
`intro::Data` → **`intro::Exists`** at Prop (`Interface` unchanged). The **per-tier
projection filter**: Prop mints `prop`-marked projections only (no `X` — `ex` has no
`proj1`); Type mints all (T3b, read per tier). Family hooks per the tiering law:
`PropFamily` only, never `TypeFamily`, no output ATB — law text in
`tasks/T8-prop-subscription-probe.md` §"The tiering law"; golden = **T8b's**
artifacts (`tmp/probe-17b/`, superseding `tmp/probe-17/`).

### Corpus — the flagship

`theorem ConcatNil` + `proof ConcatNil` (induction on L; Nil arm a Refl witness; Cons arm
a congr step over the IH) — compiled via the macro, with normalization teeth at ctor
points and the passability tooth at Prop.

### trybuild negatives

The T8 negatives, now as fixtures against emitted code: the no-large-elimination guard
(E0277), missing-arm E0046, tier mismatch (the `+ InferProp` sort bound — T8b's
spelling), plus tier-coherence fixtures as T8/T8b discovered them.

## Acceptance

- `cargo build`/`cargo test` green; the flagship proof compiles and normalizes; teeth pass.
- All trybuild negatives fire with the expected codes.
- Structural golden vs `tmp/probe-17b/`'s emission (T8b's artifacts; `tmp/probe-17/`
  is the superseded pre-amendment record).
- `tmp/` untouched by product code (the golden is read-only input).

## Report

Golden inventory diff; which proof forms are implemented vs deferred (nested congr! —
TODO 10 — is explicitly out of scope); the Prop-tier deviation ledger; deviations.
