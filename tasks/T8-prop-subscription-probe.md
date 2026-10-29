# T8 — The Prop-tier subscription probe (p17)

**User-called — dispatched 2026-10-27.** **Depends on:** nothing technical (T7 done:
parse + desugar only). **Writes:** `tmp/probe-17/` ONLY (probe protocol: this is the
last `tmp/`-dwelling experiment), then a `FINDINGS.md` update (§7f + index row).

**Runs under the pinned toolchain (`rustc` 1.99.1, edition 2024).** Unlike the p01–p16
artifacts (1.91.1-validated history, read-only), this probe's captures validate under
the current pin — they become **T9's golden**.

## Canon (read first)

- `crates/dtt/src/univ/mod.rs` — the shipped kernel: `Univ`/`L0..L2`, `Type<W: Univ>`,
  **`Prop`**, `InferType`/`TypeCheck`, `InferProp`/`PropCheck`, and **`PropFamily { InU }`
  (no output ATB — the no-large-elimination guard, already shipped)**.
  `univ/algebra.rs` — `LSucc` (the Girard cap), `LMax`, seals, `OfTerm`/`OfType`.
- `crates/dtt/src/eq.rs` — **Eq is Prop-tier in the kernel** (the foundational zenum:
  `Refl` + the UIP implant, the `AsProp` formation, the Prop elim hook). The probe
  hand-copies/adapts; it does not modify the kernel.
- `tmp/probe-16/pos.rs` — the Type-tier golden this probe mirrors at Prop (decl zfn +
  zfn: `Domain`, `CapMotive`, arms as ctor-keyed decl-family impls, recursion clause).
- `tmp/probe-15/pos.rs` + `FINDINGS.md` §7d's Prop mirror — `PropMotive`/`PropInd`
  spellings, validated at Prop.
- `FINDINGS.md` §7e (the witness-in-record design), §1 (Prop decoupling + the guard),
  §2 (Eq/UIP), §3 (the delegation regime).
- `tmp/probe-06/pos-fixed.rs` — the congr delegation machinery (`CTrait`/`AuxC`/
  `aux_seal`). **F-T4-1 (2026-10-26): the domain-wide `InferType` blanket is
  E0210-blocked in user crates — per-ctor implants everywhere; explicit
  `L: AsTrait<..> + InferType<Type = AsType<..>>` at abstract judgement points (plain
  `+ InferType` is E0271). Re-derive the p06 blanket sites under this policy; do not
  copy verbatim.**
- `dtt_design_rework.md` — the `Forall` note and the Eq zenum emission.

## The tiering law (ruled 2026-10-27; this probe validates its Prop side)

1. **No large elimination, except subsingleton-qualified** (Lean's rule): a
   Prop-sorted formation may eliminate into Type iff it has at most one ctor and
   every ctor arg is Prop-sorted or pinned by the family's indices/params.
   - `Eq` **qualifies** (one ctor `Refl`; coords pinned by the family ATBs) — the
     sanctioned exception is `transport` (`Eq.rec` at a Type-valued motive).
   - `Exists` does **not** (a Type-valued member at Prop).
   - An all-`prop` `zstruct : Prop` (the `and` analog) would.
2. **Emission rule:** Type-sorted domains mint both family hooks
   (`elim::{Type,Prop}Family`, T4); **Prop-sorted formations mint the Prop image only —
   never a `TypeFamily` hook; families carry no output ATB** (no levels at Prop, p11).
   Proof elimination is `Apply` (modus ponens).
3. **TODO (author, 2026-10-27):** the `Eq` macro family
   `Eq::{refl,symm,trans,ap,transport}!(...)`, **and with it Eq's subsingleton
   large-elim exception** (transport = `Eq.rec` at a Type motive; Lean 4's recursor
   shape is the design hint — needs its own design pass). **Out of scope here**: the
   probe uses Eq only as the kernel ships it; no `Eq::TypeFamily` is minted.

## Spec

The p16 witness-in-record design **at the Prop tier**, hand-written (a probe, not an
emission). Mirror the p16 probe protocol: standalone files under `tmp/probe-17/`,
per-file verdicts, verbatim diagnostic captures (`.txt`), compiled under the pin.

### 1. `Forall` formation — the Prop image of `decl zfn`

- `AsProp` formation (`Prop`-sorted, `PropCheck` supertrait — **not** `TypeCheck`),
  `Domain` record, the phantom motive analog, the Prop family image (`PropFamily`
  shape: **no output ATB**), `PropMotiveDomain` (the `PropInd` ATB bounded by the Prop
  family — **does the `+ Sized` law-19 corner reappear at Prop?**), `Interface` with
  `{U?, T?, M}` + `Compute<Input: PropMotiveDomain<..>>: {the statement Prop}`.
- **No level params** on the Prop-tier Pi (p11) — verify the coord scheme survives.
- The `CapMotive` analog at Prop: GAT values = the arms; E0046 as the exhaustiveness
  witness.

### 2. `Exists` formation — `zstruct` at Prop (ruled 2026-10-27)

Intended surface (for reference — the probe hand-writes the **target convention**):

```rust
zstruct MyExists: Prop {
    type X: Type<L0>;
    prop MyProp: SomeProp<Self::X>;
}
```

- The `prop` marker **reifies the sort the macro cannot query** (the macro is
  syntactic-only; a family path tells it nothing). Emission: the ATB gains the sort
  bound — `type MyProp: SomeProp<Self::X> + Prop;` — while `type`-marked members stay
  `type X: Type<L0>;` (`Type<L0>` is already the sort bound). **Always-on obligation,
  not a test**: the tier mismatch lands in `predicates_of`, where rustc and the driver
  both see it.
- `intro::Data` → **`intro::Exists`** (`Interface` unchanged — it is the record of
  intro args, not a witness).
- **Projection filter:** at Prop, module projections mint **only `prop`-marked
  members** — no `X` projection (this is `ex`'s missing `proj1`). Type-tier `zstruct`
  mints all members (T3b uniform minting, read per tier).
- Family hooks per the law: `PropFamily` only — **no `TypeFamily`**.
- **The `Prop` sort bound:** the kernel already ships `Prop` as the sort former. The
  probe determines the cheapest elaboration for `SomeProp<Self::X> + Prop` —
  per-formation `Prop` impls vs blankets — and captures what `+ Prop` costs at the
  `AsTrait` blanket/judgement sites under F-T4-1 (E0210/E0119 risk at blanket sites).

### 3. A proof end-to-end

`theorem ConcatNil<U: Univ, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
Concat::Apply<U, T, L, List::Nil<U, T>> = L`, proved by match on `L`:

- **Nil arm**: a `Refl` witness — requires β through `Concat`'s Nil arm to normalize
  the `Refl` coordinates (**where Prop-tier β meets Type-tier β**).
- **Cons arm**: a congr step (the p06 delegation machinery, F-T4-1-adjusted) applied
  to the IH (`IH_Tail`).

### 4. Teeth

- The proof normalizes at ctor points (β at both tiers).
- Passability at Prop: the proof term satisfies the `Forall`'s `AsProp` analog.
- The `Exists` formation: intro passability; the projection filter works (`MyProp`
  nameable at the module, `X` not); the family-hook absence holds.

### 5. Negatives / captures (one file each + verbatim capture)

1. **Tier mismatch:** a `prop`-marked member bound to a Type-domain family → the
   `+ Prop` bound fails at the ATB site (E0277 expected; capture which).
2. **No-large-elim:** hand-minting a `TypeFamily` hook on a Prop domain (or a Prop
   elim producing a Type-tier value) → capture the failure shape.
3. **Missing arm:** E0046 at the Prop motive.
4. **Tier coherence:** `Compute` with a `List::AsTrait`-typed output where the Prop
   machinery demands a Prop → capture whatever it renders as.
5. **Ambient leak (documented, NOT a soundness hole):** `<D as
   MyExists::AsTrait>::X` in hand-written ambient Rust compiles (the ATB itself is
   not hidden from ambient code). Capture it as a **non-diagnostic**. Soundness rests on
   the seals (no `AsTrait` impl for a paradox term; DSL theorems are sealed). The
   `AsWitness` split (pub `AsTrait` carrying only `prop` fields + non-pub
   `AsWitness` supertrait carrying `X`, closing cross-crate via E0603) is
   **capture-don't-build** — decide after this probe's findings.

## Open questions the probe answers

1. Does witness-in-record translate to Prop without a Type-tier escape (the `PropInd`
   ATB's bound is a Prop family — does the `+ Sized` law-19 corner reappear)?
2. Does the p16 bound-free story hold at Prop (no levels — expected trivially yes)?
3. Where does Prop-tier β interact with Type-tier β (the `Refl`-coordinate
   normalization in the Nil arm)?
4. What must the `Prop` sort bound elaborate to for `+ Prop` to work, and what does
   it cost at blanket sites under F-T4-1?
5. Does the projection filter + the PropFamily-only rule leave any DSL-expressible
   large elim? (The probe should try to cheat — e.g. smuggle a Type-tier motive
   through a Prop domain — and capture the attempt.)

## Report

The standard probe format: per-file verdicts, verbatim diagnostics, answers to the
open questions, **`DIAGNOSTICS.md` row seeds** (the new failure modes — tier mismatch,
no-large-elim, tier coherence — × the 1.99.1 default-solver render), and a
`FINDINGS.md` §7f entry + index row. This probe's artifacts become **T9's golden**.

## Amendment (ruled 2026-10-27, post-probe — T8b)

**The `+ Prop` sort bound is RETIRED.** The author's trait-split ruling:
`Prop`/`Type<U>` mark *formations* (the `::AsType`-side type formers —
`Eq::AsProp: Prop`, `crates/dtt/src/eq.rs:26`); `InferProp`/`InferType` (with the
`PropCheck`/`TypeCheck` exact-judgement sugar) judge *terms* — the `::AsTrait` side
(`Eq::Refl: InferProp<Prop = AsProp<..>>`, `eq.rs:57`). A `prop` member's ATB holds
a *term*: its sort bound is **`+ InferProp`** — the F-T4-1 Type-side mirror
(`+ InferType`, exact `+ InferType<Type = AsType<..>>` / `+ PropCheck<AsProp<..>>`).
The tell that `+ Prop` was wrong: the probe had to invent a per-ctor
`impl Prop for Unit<X>` value class (`exists.rs:129`) — a channel the kernel doesn't
have; under `+ Prop`, Eq's own `Refl` could never discharge a `prop` slot
(`Refl: InferProp` holds; `Refl: Prop` is false). This probe's §2/§5.1 material is
re-validated under the corrected bound by **T8b**
(`tasks/T8b-prop-sort-bound-probe.md`, `tmp/probe-17b/`) — its artifacts supersede
`tmp/probe-17/` as **T9's golden**. The rest of the probe (the projection filter,
`Exists`, the PropFamily-only hooks, the `ConcatNil` proof) is unaffected.