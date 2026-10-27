# T4 — The `zenum` slice + the trybuild negative suite

**Depends on:** T3. **Writes:** `crates/dtt-macros/src/{syntax/zenum.rs (extend),
parse/zenum.rs, analyze/, plan/zenum.rs, emit/zenum.rs, emit/shared.rs (extend)}`;
`crates/dtt-corpus/` (List, Nat); `crates/dtt-corpus/tests/ui/` (trybuild infra + first
negatives).

## Canon (read first)

- `tmp/probe-07/pos.rs` — **the golden**: List, Nat, the promotion machinery, double/Concat
  (the Concat part is NOT in scope — T5/T6; use it only as a consumer reference).
- `dtt_design_rework.md` §zenum — the emission template incl. `{Type,Prop}Motive`/`Ind`.
- `FINDINGS.md` §2 (zenum rulings), §4 (the two p13 Motive fixes), §9 laws 1, 2, 5, 6, 11.
- `tmp/probe-13/pos.rs` — the motive machinery spellings (double projection, coords as
  trait params) if probe-07's layout lacks them.

## Spec

### Surface

`zenum {Name}<{telescope}>: Type<{level}> { Ctor{N}<{args}>, ... }` per `dtt_design.md`.
Worked fixtures: the `List` and `Nat` surfaces from the docs.

### Analysis + plan

Telescope → coords; ctor args → per-ctor telescopes; recursive-ctor detection (ctor args
bounding in the enum's own AsTrait — these get IH GAT params in the motive). The plan
decides: seals, gates, per-ctor implants, the promotion blanket + its assumed bound, the InferType
policy (see below), the elim machinery incl. per-ctor motive GATs with IH params.

### Emission

Per the rework's zenum template + the validated fixes:

- `formation`: `sealed` **at the domain root**; `Gate: sealed::Seal`;
  `AsTrait: Gate + TypeCheck<AsType<{coords}>>` with coord ATBs; `AsType<{coords}>` +
  `Type<{level}>` + `InferUniv`.
- `intro`: `Intro: Gate` with coord ATBs; per-ctor `Seal`/`Gate`/`Intro` implants
  (intro-local `mod sealed`); **the promotion blanket**
  `impl<I: Intro> AsTrait for I { coords := <I as Intro>::coords }` — with the
  **TypeCheck supertrait's assumed bound** `where I: TypeCheck<AsType<{<I as Intro>::coords}>>`
  (p04 finding; use probe-06/07's exact spelling); per-ctor `InferType` impls.
- **InferType policy** (law 5): at most ONE domain-wide `InferType` promotion blanket —
  encode the analyzer rule: `List` uses the domain blanket (abstract endpoints demand
  `TypeCheck<AsType<..>>`); `Nat` uses per-ctor implants; the plan flags any two
  domain-wide blankets as an emission error.
- `elim`: `{Type,Prop}Family<P: AsTrait>` hooks (kernel hooks with `InU = <P as AsTrait>::U`
  / `{level}`), `{Type,Prop}Motive` with **coords as TRAIT params (p13 fix 2)** and
  **IH as GAT params**, `{Type,Prop}Ind<M, P>`.
- `conv`: the routing impls with the **double projection (p13 fix 1)** and the
  **recursion clause** (`where {Sort}Ind<M, {binding}>: {Sort}Family<{binding}>`).
- Spans on every item.

### Corpus

`List` and `Nat` as `dtt!` use cases in `dtt-corpus` (the corpus's List/Nat now come from
the macro, not hand-written — this is the slice's point). Teeth: List's InferType blanket
positives; Nat ctor-point normalization.

### trybuild infra + first negatives

Set up `crates/dtt-corpus/tests/ui/` with `trybuild`:
1. rogue downstream `impl List::AsTrait for Rogue` → **E0277** (closure; the sealed-trait
   note should appear — assert on the error code).
2. naming the seal path → **E0603**.
3. a motive impl missing an arm → **E0046**.

## Acceptance

- `cargo build` + `cargo test` green; trybuild suite green (the negatives FAIL with the
  expected codes — trybuild asserts the diagnostics).
- Corpus List/Nat compile via the macro; teeth pass.
- Structural golden vs probe-07's List/Nat emission (same mechanism as T3's test).
- `tmp/` untouched.

## Report

Golden inventory diff vs probe-07; the InferType-policy decisions; trybuild fixture list
with captured diagnostics; deviations.
