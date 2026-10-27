# T6 — The `zfn` emitter (match lowering — the heavy slice)

**Depends on:** T5. **Writes:** `crates/dtt-macros/src/{syntax/zfn.rs (extend),
parse/zfn.rs, analyze/match.rs, plan/zfn.rs, emit/zfn.rs, emit/shared.rs (extend)}`;
`crates/dtt-corpus/` (`zfn Concat`); trybuild negatives.

## Canon (read first)

- `tmp/probe-16/pos.rs` — **the golden**: the Concat module (M, InputRec, arms, TMD impls,
  CapMotive, Body, Fn, Apply) — including `err-pos-pass1-specform.txt` for the two forced
  deviations.
- `full_project.md` §Background (witness-in-record), §`dtt-macros` (the analyze duties).
- `FINDINGS.md` §7e (the whole subscription), §8a (the wall this design kills), §4
  (motive machinery), §9 laws 16, 17, 18.
- `dtt_design.md` — law 5 (IH minting), the zfn BNF.

## Spec

### Surface

`zfn {Name}: {DeclPath}<{restated telescope}> { body }` — the telescope is RESTATED
inline (the local-macro ruling); `{DeclPath}` is only a name→path (the convention derives
every shape). Body: `match {var} as {Domain}::AsTrait<{coords}> { arms }` (nested matches
and tactics are FUTURE tasks — the analyzer rejects them with a clean spanned error for
now). Worked fixture: Concat over ListBinOp.

### Analysis (`analyze/match.rs`)

- **Captures**: the free variables of each arm's RHS, plus the telescope vars minus the
  scrutinee — the `Capture` shape for the motive.
- **IH detection**: any arm-RHS application `{OwnName}::Apply<..>` — minted as
  `IH_{Binding}` per `dtt_design.md` law 5. **Classify**: *direct-form* (the call's args
  are exactly bindings + captures) → the motive IH GAT param covers it;
  *modified-args* (any arg is synthesized, e.g. `Apply<Tail, Cons<SH, ST>>`) → a
  per-call-site recursion clause on the containing arm impl, keyed by the call's actual
  coordinates. Concat's own call is direct-form for T6.
- The plan decides the full emission: `M`, `InputRec<..>`, arm structs, ctor-keyed TMD
  impls, motive GAT values, every where-clause.

### Emission (per the golden, exactly — including the forced deviations)

For Concat-over-ListBinOp the emitted module must match probe-16's Concat:

- `pub struct M; impl {DeclPath}::TypeMotive for M {}`.
- `pub struct InputRec<L1, L2>(..)` + the `Domain<U, T>` impl (`type L1 = L1; type L2 = L2;`).
- **Arms**: `Arm__{Ctor}` structs; ctor-keyed **decl-family** impls
  (`impl {DeclPath}::TypeFamily<U, T, InputRec<{Ctor}<..>, {caps}>> for Arm__{Ctor}<..>`
  with `type Out = <arm RHS>`); the recursive Cons arm gets the recursion clause
  `where InputRec<Tail, {caps}>: {DeclPath}::TypeMotiveDomain<U, T, M>`;
  plus **domain-hook impls** on the arms (`impl {Domain}::elim::{Sort}Family<{Ctor} point>
  for Arm__{Ctor}` with the total-space ATB — the motive's GAT bounds demand them).
- **Ctor-keyed TMD impls**: `type TypeInd = Arm__{Ctor}<..>` — mirroring the motive GAT
  values — and **the p16 cascade bound**: the Cons TMD impl ALSO needs
  `where InputRec<Tail, {caps}>: {DeclPath}::TypeMotiveDomain<U, T, M>` (the ATB bound
  check cascades into the arm's recursion clause; rustc suggests exactly this clause —
  see `err-pos-pass1-specform.txt`).
- **`CapMotive`**: `impl {Domain}::elim::{Sort}Motive<{coords}> for CapMotive<{Capture-ish}>`
  with per-ctor GATs valued at the arms — **the E0046 exhaustiveness witness**, generated
  from the arm list (a missing arm detonates HERE).
- **Subscription**: `Body<U, T>` + `impl {DeclPath}::Interface for Body` with
  `type M = M;` and `Compute = <<Input as TMD<U, T, M>>::TypeInd as TypeFamily<U, T,
  Input>>::Out` (the total-by-construction double projection); `Fn = Lambda<Body>`;
  `Apply<..> = <Fn as AsTrait>::Compute<InputRec<L1, L2>>`.

### Corpus teeth (port from probe-16)

- β through the recursion clause: `Concat::Apply<.., TCons, TCons>` ↝ the `[3,3]` shape
  (Assert-pattern `const _:` assertion; plus a flipped-witness trybuild fixture proving
  non-vacuity).
- Passable: `Fn: ListBinOp::AsTrait<U = U0, T = T0>` at a concrete bound; the abstract-F
  generic fn projecting `Compute<Input>` with the record threaded — **no extra bounds
  beyond the generics' own**.

### trybuild negatives

1. missing arm → **E0046** (emit a zfn with a deliberately missing arm in a fixture).
2. rogue TMD impl → **E0119** (hand-written fixture against the emitted ListBinOp).
3. spelling-1 fixture → **E0277** (hand-written: the trait where-clause form — preserved
   as a regression fixture for law 18).

## Acceptance

- `cargo build`/`cargo test` green; all corpus teeth pass; all three trybuild negatives
  fire with the expected codes.
- Structural golden vs probe-16's Concat module (T3's mechanism).
- The two forced deviations are present (`+ Sized` came in T5; the cascade bound asserted
  by the golden test).
- `tmp/` untouched.

## Report

The IH-classification rules as implemented; the golden inventory diff; the deviation
ledger (expected: none beyond the golden's own); trybuild captures.
