# T8 — The Prop-tier subscription probe (p17, old protocol)

**User-called — dispatch whenever the user says.** **Depends on:** nothing technical
(T7 may run in parallel). **Writes:** `tmp/probe-17/` ONLY (probe protocol: this is the
last `tmp/`-dwelling experiment), then a FINDINGS.md update.

## Canon (read first)

- `tmp/probe-16/pos.rs` — the Type-tier golden this probe mirrors at Prop.
- `FINDINGS.md` §7e (the witness-in-record design), §1 (Prop decoupling + the guard),
  §2 (Eq/UIP), §3 (the delegation regime), §7d's Prop mirror (PropMotive/PropInd
  spellings from p15, which validated at Prop).
- `dtt_design_rework.md` — the `Forall` note and the Eq zenum emission.

## Spec

The p16 witness-in-record design **at the Prop tier**, hand-written (this is a probe,
not an emission):

1. **`Forall` formation** — the Prop image of `decl zfn`: `AsProp` formation
   (`Prop`-classified, `PropCheck` supertrait), `Domain` record, the phantom
   `TypeMotive` (Prop analog), the Prop `TypeFamily` image (`PropFamily` shape:
   **no output ATB** — the p11 no-large-elimination guard), `PropMotiveDomain`
   (the TypeInd ATB bounded by the Prop family), `Interface` with `{U?, T?, M}` +
   `Compute<Input: PropMotiveDomain<..>>: {the statement Prop}`.
   NOTE: Prop-tier Pi formation needs **no level params** (p11) — verify this survives
   the coord scheme.
2. **A proof end-to-end**: `theorem AppendNil<U: Univ, T: Type<U>, L: List::AsTrait<..>>:
   Concat::Apply<U, T, L, Nil<U, T>> = L` and its proof by match on L:
   - Nil arm: a `Refl` witness (requires β through Concat's Nil arm to normalize the
     Refl coordinates — this is where Prop-tier β meets the Type-tier machinery),
   - Cons arm: a congr step (the p06 delegation machinery) applied to the IH.
3. **Teeth**: the proof normalizes at ctor points; passability at Prop (the proof term
   satisfies the Forall's AsTrait analog).
4. **Negatives**:
   - no-large-elimination: a Prop elim producing a Type-tier value → E0277 (the output
     ATB guard),
   - the missing-arm E0046 at the Prop motive,
   - `Compute` with a `List::AsTrait`-typed output where the Prop machinery demands a
     Prop — whatever the tier-coherence failure looks like, capture it.

## Open questions the probe answers

- Does the witness-in-record translate to Prop without a Type-tier escape (the TypeInd
  ATB's bound is a Prop family — does the `+ Sized` law 19 corner reappear)?
- Does the p16 "zero rides" story hold at Prop (no levels — expected: trivially yes)?
- Where does Prop-tier β interact with Type-tier β (the Refl-coordinate normalization)?

## Report

The standard probe format: per-file verdicts, verbatim diagnostics, the answers to the
three open questions, and a FINDINGS.md §7f entry + index row. This probe's artifacts
become T9's golden.
