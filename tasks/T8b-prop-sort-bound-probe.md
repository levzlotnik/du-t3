# T8b — The `+ InferProp` sort-bound amendment probe (p17b)

**User-called — dispatched on the user's word.** **Depends on:** T8 (done).
**Writes:** `tmp/probe-17b/` ONLY (probe protocol; `tmp/probe-17/` is the superseded
record and stays untouched), then a `FINDINGS.md` §7f amendment + index-row update.

**Runs under the pinned toolchain (rustc 1.99.1, edition 2024)** — its captures
become **T9's golden** (superseding `tmp/probe-17/`).

## Canon (read first)

- `tasks/T8-prop-subscription-probe.md` — the executed T8 spec + its Amendment
  section (this probe's reason for existing).
- `tmp/probe-17/` — the T8 artifacts (the material being re-validated; read-only —
  copy conventions from it, do not edit it).
- `crates/dtt/src/eq.rs` — **the Eq precedent for the corrected bound**: the
  formation impls the marker (`AsProp: Prop`); the ctor implants the
  inference trait (`Refl: InferProp<Prop = AsProp<U,T,X,X>>`); `AsTrait`
  carries `Gate + PropCheck<AsProp<Self::U, Self::T, Self::X, Self::Y>>`
  with the blanket assuming the bound.
- `crates/dtt/src/univ/mod.rs` — `Prop`, `InferProp { type Prop: Prop; }`,
  `PropCheck<P>: InferProp<Prop = P>` + the kernel blanket
  `impl<P: InferProp> PropCheck<<P as InferProp>::Prop> for P`.
- `FINDINGS.md` §7f (incl. the Amendment paragraph) + F-T4-1 — the Type-side
  mirror: per-ctor `InferType` implants + explicit
  `L: AsTrait<..> + InferType<Type = AsType<..>>` judgement bounds.

## The ruling being validated (author, 2026-10-27)

**Sort markers vs inference traits:** `Prop`/`Type<U>` mark *formations* (the
`::AsType`-side type formers — `List::AsType: Type<U>`, `Eq::AsProp: Prop`);
`InferProp`/`InferType` — with the `PropCheck`/`TypeCheck` exact-judgement sugar —
judge *terms* (the `::AsTrait` side — `Eq::Refl: InferProp`). T8's `+ Prop` on a
`prop` member's ATB put a formation-side marker on a term slot, and the probe
papered over it by inventing a per-ctor `impl Prop for Unit<X>` value class
(`tmp/probe-17/exists.rs:129`) that exists nowhere in the kernel — under it, Eq's
own `Refl` could never discharge a `prop` slot. The bound is **`+ InferProp`**.

## Spec

Mirror the T8/p17 probe protocol: standalone files under `tmp/probe-17b/`,
per-file verdicts, verbatim `.txt` captures (write-tool authorship — never bash),
under the pin. Material:

1. **SomeProp reshaped per the Eq form** (the corrected value class):
   - the ctor gains `impl<X: Type<L0>> InferProp { type Prop = AsProp<X>; }`
     (the `eq.rs` `Refl` shape — `InferProp` implant, `Prop = the formation`);
   - the invented `impl<X: Type<L0>> Prop for Unit<X> {}` is **deleted**
     (`Unit<X>: Prop` was the category error);
   - the formation keeps `impl<X: Type<L0>> Prop for AsProp<X> {}` (marker on the
     formation — correct side).
2. **MyExists under the corrected ATB bound** — `type MyProp:
   SomeProp::AsTrait<X = Self::X> + InferProp;` at BOTH judgement sites
   (formation `AsTrait` + intro `Interface`), law-18 implied at the blanket's
   ATB-value check. Re-run the T8 Exists teeth: intro passability, the blanket,
   the projection filter (`MyProp` nameable, `X` filtered — unchanged), the
   PropFamily-only hook.
3. **The cost capture** (the `t-prop-bound` analog): drop `+ InferProp` from the
   `Interface` ATB → expect E0277 ×2 at the `InferProp` and `AsTrait blankets
   (`<I as Interface>::MyProp: InferProp` unmet). Compare the capture with
   `tmp/probe-17/err-t-prop-bound.txt` — same sites, different trait.
4. **The tier-mismatch tooth** (the `neg-tier-mismatch` analog):
   `prop MyList: List::AsTrait<U = L0, T = Self::X>` + `+ InferProp` — List ctors
   carry `InferType` implants, never `InferProp` → expect E0277 at the Interface
   ATB value (`Nil<L0,TInt>: InferProp` unmet).
5. **The Eq-in-a-prop-slot positive** (the case `+ Prop` could never do): a
   `prop` member over `Eq::AsTrait` discharges via the shipped `Refl` implant —
   e.g. a tiny `zstruct ProofCarrier: Prop { type X: Type<L0>; prop P:
   Eq::AsTrait<U = L0, T = Self::X, X = Self::X, Y = Self::X>; }` with
   `Refl<L0, .., X>` in the slot. This is the regression test that the corrected
   bound composes with the *kernel's own* Prop family.
6. **The S variant (supertrait elaboration)**: `SomeProp::AsTrait: Gate +
    PropCheck<AsProp<Self::X>>` is the mandated form; the sort *elaborates*
    from the family bound, so the explicit `+ InferProp` carriage at the
    ATBs should drop. Measure: (a) does the double-site cost vanish? (b)
    what does the supertrait cost at generic `AsTrait` consumer sites
    (every consumer inherits the `PropCheck` obligation)? (c) Eq uniformity
    now holds — the kernel Eq carries the mandated supertrait; capture the
    cost picture under it.
7. **The formation-impl bound question**: does `AsProp<X, MyProp>: Prop` still
   need an explicit sort bound on `MyProp` under `+ InferProp` (B)? Under S?
   Measure both.

The `Forall`/`ConcatNil` material is **out of scope** — T8 validated it
independently of the sort-bound spelling (the statement carries its own bounds;
`Eq::AsTrait` is not `+ Prop`-bound anywhere in `pos.rs`).

## Open questions the probe answers

1. Does `+ InferProp` discharge at both blanket sites with exactly the double-site
   cost the T8 capture measured for `+ Prop`?
2. Does the Eq-slot positive (item 5) pass — the composition with the shipped Eq?
3. S: does elaboration eliminate the explicit carriage, and at what generic-site
   cost?
4. Does the formation impl need the explicit bound under B? Under S?
5. Do the projection filter / `Exists` / hook shapes change at all?
   (Expected: no.)

## Report

Per-file verdicts, verbatim captures, the answers, the `FINDINGS.md` §7f amendment
+ index-row update (supersession noted), `DIAGNOSTICS.md` row updates if any code
or note shifts (expected: tier mismatch keeps E0277 at the ATB value, only the
trait name in the message changes). This probe's artifacts become **T9's golden**.