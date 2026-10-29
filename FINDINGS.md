# FINDINGS — rust-as-theorem-prover design sessions (p01–p16 + Lean verification)

This file is the canonical record of the `dtt_design.md` / `dtt_design_rework.md` experimental
program. It is written to survive a context compact: everything needed to continue is here
or on disk under `tmp/`. Toolchains: **rustc 1.99.1 (edition 2024)** (repo-root
`rust-toolchain.toml`; migrated from 1.91.1 on 2026-10-26 — the probe artifacts and
`tmp/driver-explore/runs/1.91.1/` captures remain 1.91.1-validated; the corpus trybuild
blessings were re-blessed under 1.99.1), **Lean 4.35.0** (nix).

Working agreements: experiments live ONLY under `./tmp/` (`tmp/probes/pXX.rs` for p01–p02,
`tmp/probe-{03..15}/` for subagent-run probes, each with verbatim `err-*.txt` captures;
`tmp/lean-verify/` for the Lean checks). Protocol: one experiment at a time, dispatched as a
single `general` subagent, identified in chat first, reported back in prose + code. The user
grants per-probe permission; never touch anything outside `./tmp/` without asking.
Validated Rust baseline (kernel + all emissions, compiles clean): `tmp/probe-07/pos.rs`;
Motive machinery on top of it: `tmp/probe-13/pos.rs`; corrected Pi emission:
`tmp/probe-14/pos.rs`; four-module Pi + renamed kernel: `tmp/probe-15/pos.rs`;
**current baseline — idempotent kernel + coord-scheme Pi + witness-in-record Concat**:
`tmp/probe-16/pos.rs`.

**Naming (p15)**: the fn-traits are `LSucc`/`LMax` per the rework doc. Probes p01–p14 used
the unauthorized spellings `SuccFn`/`MaxFn`; their disk artifacts still carry them. p15
restored the doc names — behavior-neutral, machine-checked (the renamed baseline compiled
clean before anything was added). All spellings in this document read `LSucc`/`LMax`.

---

## 1. Kernel & universe algebra (p01, p01n, p11)

- Sealed `Univ` (`mod seal { pub trait SealUniv {} }` inside `univ`), members `L0/L1/L2`
  (post-p11: pure Type-side — L0 = Type 0, L1 = Type 1, L2 = Type 2).
- `LSucc`: `L0→L1`, `L1→L2`, **no impl for L2** — the Girard cap is enforced by
  unprovability at bound positions, machine-checked (Lean's own tower does the same).
- `LMax`: 6 concrete cross rows + **the reflexive blanket `impl<U: Univ> LMax<U> for U
  { type Out = U; }` (p16 — idempotence, a ⊔ a = a)**. The 3 reflexive concrete rows are
  DELETED (E0119 with the blanket — rustc reports only the first conflicting pair,
  `LMax<L0> for L0`); the blanket is sound because `Univ` is sealed (U ranges over
  L0–L2 only); it is **load-bearing, not decorative** — raw macro-emitted folds
  (`Max<U, OfType<...>>`) normalize at abstract points to the reflexive `U: LMax<U>`,
  which the concrete table cannot discharge (the motivating capture:
  `formation-oldkernel.rs`, E0277 `U: LMax<U>` verbatim; the old-kernel control fails
  all four such sites). **The `LSucc` analog must NOT be added** — it would give
  `L2: LSucc` and break the Girard cap (`neg-cap.rs`: cap survives, E0277). `SealedLMax`
  minted + blanket-implemented for `U: Univ` inside the module (inert-but-faithful;
  the p15 baseline had no LMax seal). `Max`/`Succ` as aliases over the fn-traits;
  `OfTerm<T> = <T as InferType>::Univ`, `OfType<Ty> = <Ty as InferUniv>::Univ`.
- **`Type<W: Univ>` — level params are marker-bound ONLY.** The rework's
  `trait Type<U: LSucc>` is dead (p01n): E0277 at every abstract point — the obligation
  elaborates to the *inner* `<X>::U: LSucc`, and no outer assumed bound discharges it.
- Computed levels at abstract points work **only as assumed where-clauses**:
  `impl<X> Type<Max<X::U, L1>> for T<X> where L1: LMax<X::U>` — clean (p01 Q4).
- Alias bounds are decorative (`type_alias_bounds` warning) — obligations live on impls.
  Fully-concrete fn where-clauses ARE checked (trivial-bounds, rust#48214 — p12 neg1).
- **Prop is decoupled from the ladder (p11)**: `Prop` is a separate marker, has no level,
  never enters LMax/LSucc. `InferProp { type Prop: Prop }`, `PropCheck<P>` + kernel
  blanket. The no-large-elimination guard is **by construction**: the Prop elim hook's
  output ATB is `type Prop: Prop` — producing a Type-tier value is E0277
  (`TInt: Prop` unsatisfied), enforced at the output ATB. Prop/Type tiers are disjoint
  in both directions (E0277). Prop-tier Pi formation needs **no level params at all**
  (p11 neg3, after adding a member-wide `InferProp` blanket source).
- Judgement machinery: `InferType { type Univ: Univ; type Type: Type<Self::Univ>; }`
  (sibling-ATB bound elaborates ✓), `TypeCheck<Ty>: InferType<Type = Ty>` + kernel blanket,
  mirror `InferProp`/`PropCheck`. `TypeFamily { type InU: Univ; type OutU: Univ; }`,
  `PropFamily { type InU: Univ; }` (no output ATB — the guard).

## 2. zenum (p02, p03, p05, p06, p07)

- Emission (validated shape): `mod sealed { pub trait Seal {} }` **at the domain root**
  (TODO 5 resolved — no E0603); formation: `Gate: sealed::Seal`, `AsTrait: Gate` with coord
  ATBs (`type U: Univ; type T: Type<Self::U>;`), `AsType<coords>` + `Type<W>` + `InferUniv`;
  intro: `Intro: Gate + SealIntro` (its own `mod sealed` inside intro) with coord ATBs,
  per-ctor Seal/Gate/SealIntro/Intro implants; promotion blanket
  `impl<I: Intro> AsTrait for I { type U = <I as Intro>::U; .. }`.
- **Closure is machine-checked** (p03): downstream `impl AsTrait for Rogue` → E0277
  (first unmet supertrait `Gate`; rustc 1.91 emits a dedicated "sealed trait" note that
  *enumerates the legal impls*); naming the seal → E0603. TODO 1 resolved.
- **Promotion blanket**: plain form (no TypeCheck supertrait) compiles (p02); the doc form
  `AsTrait: Gate + TypeCheck<AsType<Self::U, Self::T>>` compiles **with the assumed bound**
  `where I: TypeCheck<AsType<<I as Intro>::U, <I as Intro>::T>>` (p04 — prediction
  falsified; rustc normalizes the supertrait obligation through the blanket's own ATB
  assignments). TODO 6 resolved: under-specified, not broken.
- **InferType policy** (p06 + p07): List needs a *promotion blanket*
  `impl<L: List::AsTrait> InferType for L { type Univ = <L as List::AsTrait>::U;
  type Type = List::AsType<..>; }` because abstract endpoints demand
  `X: TypeCheck<AsType<..>>`. Per-ctor implants fail at abstract endpoints. **Only one
  domain may blanket** (List blanket + Nat blanket = E0119; coherence cannot refute
  `L: List::AsTrait ∧ L: Nat::AsTrait`); per-ctor implants (Nat) are fine and coexist.
  Concrete-headed blankets (zstruct `Data<I>`) coexist with param blankets (p10).
- **Eq at Prop tier** (p05): `AsProp` implements `Prop` only; `Refl<U,T,X>`'s Intro implant
  carries **UIP: `type Y = X`** — normalizes through the promotion blanket
  (`<Refl as AsTrait>::Y ↝ X`, abstract + concrete). Emission law 7 confirmed: UIP is a
  ctor implant, consumed by projection, never assumed.
- `PropCheck<..>` supertraits on AsTrait demand a **member-wide InferProp source**
  (Eq gets it from the Refl implant; a ctor-less Pi intro needs an InferProp blanket).
- Downstream Prop-families must be **parameterized by the hypothesis** (bare
  `impl PropFamily for X` is E0207 — p11 neg1).

## 3. Eq::congr — delegation regime (p06)

Validated end-to-end (TODO 11 resolved). Shape:

```rust
pub trait CTrait<U, T, H, A, B, H_Eq: Eq::AsTrait<U = U, T = T, X = A, Y = B>>:
    Eq::PropFamily<H_Eq>
{ type Out: Eq::AsTrait<U = U, T = T, X = Cons<U, T, H, A>, Y = Cons<U, T, H, B>>; }

pub struct Ind<H_Eq: Eq::AsTrait>(PhantomData<fn() -> H_Eq>);
// + total Eq::PropFamily hook blanket for Ind (InU = <H_Eq as Eq::AsTrait>::U)

mod aux_seal { pub trait AuxSeal {} }
pub trait AuxC<..same..>: aux_seal::AuxSeal { type Out: Eq::AsTrait<..same conclusion..>; }
// diagonal iota at Refl — the SOLE value site:
impl<.., X: List::AsTrait<U = U, T = T>> AuxC<U, T, H, X, X, Eq::Refl<U, T, X>>
    for Ind<Eq::Refl<U, T, X>> { type Out = Eq::Refl<U, T, X>; }   // simplified illustration
// formation blanket — TOTAL over AuxC; Out is a PROJECTION:
impl<.., J: AuxC<..> + Eq::PropFamily<H_Eq>> CTrait<..> for J { type Out = <J as AuxC<..>>::Out; }
pub type Apply<..> = <Ind<H_Eq> as CTrait<..>>::Out;
```

- β-normalizes at Refl points (generic + concrete). **The Eq hypothesis must sit at the
  scrutinee's TYPE** — `Eq::AsTrait<T = List::AsType<U, T>, X = A, Y = B>` — not the
  element type (spec bug caught; detonates at the iota).
- Totality gap is real and correct: abstract `H_Eq` → E0277 `Ind<H_Eq>: AuxC<..>`
  (Eq has one ctor; abstract proofs can't be case-analyzed). AuxC is pub+sealed →
  rogue iota E0277 (AuxSeal unreachable).

## 4. Induction — the Motive fork (p07, p13)

- **Branch-handler style** (original doc; p07 validated): per-arm handler structs own
  their family impls (`IH` as generic param: `ConsBranch<.., IH_Tail: Family<Tail>>`);
  ctor-keyed `Ind` routing (disjoint by ctor, no E0119); **recursion clause as a
  where-clause on the routing impl** (`where Ind<.., Tail>: Family<Tail>` — assumed
  abstract, discharged by cascading selection at ctor-shaped points); fixed args are carried by
  `Ind` (Concat's `L2`); double projection (`<Branch<..> as Family<Ctor>>::Out`);
  lazy `Apply` alias. `double 2 ↝ 4`, `Concat ↝ [3,3]`, sanity teeth fail on wrong
  values. **TODO 12 resolved.**
- **Motive style** (rework; p13 validated WITH TWO MANDATORY FIXES):

```rust
pub trait Motive {                       // coords are TRAIT params: Motive<U, T, L2>
    type Zero: Family<Nat::Zero>;
    type Succ<N: Nat::AsTrait, IH_N: Family<N>>: Family<Nat::Succ<N>>;   // IH as GAT param
}
pub struct Ind<M: Motive, P: Nat::AsTrait>(PhantomData<fn(M, P)>);
impl<M: Motive> Family<Nat::Zero> for Ind<M, Nat::Zero> {
    type Out = <<M as Motive>::Zero as Family<Nat::Zero>>::Out;          // ← double projection
}
impl<M: Motive, N: Nat::AsTrait> Family<Nat::Succ<N>> for Ind<M, Nat::Succ<N>>
where Ind<M, N>: Family<N> {                                              // ← recursion clause
    type Out = <<M as Motive>::Succ<N, Ind<M, N>> as Family<Nat::Succ<N>>>::Out;
}
```

  Fix 1: **conv needs the double projection** — the rework's `type Out = <M as Motive>::Zero`
  is E0277 (family member in fiber position) and poisons downstream (member leaks into
  term position). Fix 2: **domain coords must be Motive trait params, not GAT params**
  (parameterized functions — Concat's L2 — are E0271 in the doc's shape: universal GAT
  params can't match `<L2 as AsTrait>::U == U`).
- **Verdict**: emit Motive style for zfn — ~9 downstream items vs ~16, zero per-function
  routing (removes the recursion-clause bug surface per function), and **exhaustiveness is
  enforced at the Motive impl (E0046)** — the rework's "ensure the match is exhaustive",
  machine-checked. Branch-handler style remains the validated fallback; both coexist, but
  **distinct family trait names per style** (ATB sharing across a supertrait edge:
  shorthand → E0221; qualified → E0576; **redeclaration → compiles silently and diverges**
  — `<ZeroH as ShadowFam>::Out` ≠ `<ZeroH as Family>::Out` — new law).
- Works at both valences: term-valued (`Out: Nat::AsTrait`) and type-valued
  (`Type: Type<OutU>` — large elimination), and for parameterized functions (p13
  extra-params: Concat-in-Motive-style == p07's Concat).

## 5. zstruct (p10) — TODO 2, 7, 8 resolved

- Rework's emission compiles **verbatim, no extra bounds**: `Data<I: Interface>` with Seal+Gate
  implants (mandatory when AsTrait carries Gate — neg3 E0277; Gate itself is optional API
  discipline — "Interface is the only door" — neg4 clean), `Data`'s own InferType blanket
  (`type Univ = L0; type Type = AsType<I::E, I::V>;`) which discharges the
  `TypeCheck<AsType<Self::E, Self::V>>` supertrait through our own blanket (p10's blanket-form question —
  contrast p04's `for I`-form which needs the extra bound).
- Associated consts typed by `Self` ATBs work (`const GENERATOR: Self::Generator`,
  forwarded in the blanket + an inherent forwarder; both access paths usable at value
  level). GAT/fn forwarding, mod-root projection aliases, index recoverability
  (`Data<MySchema>: TypeCheck<AsType<E0, V0>>`) all discharge.
- **GAT bounds must be ATB mentions** (`RetType<Self::V>`); bare `RetType<Self>` fails
  E0277 twice (Interface-Self ≠ Data-Self transport + a Sized failure mode).
- **No `?Sized`** anywhere with the `PhantomData<fn() -> (E, V)>` carrier spelling
  (E0277 tuple-DST; ATB-decl `?Sized` is legal but must be dropped for consistency).
- No E0119 between `Data`'s InferType blanket and List's param blanket.
- Doc bug noted: surface says `Type<L0>`, emission says `L1` — L0 works.

## 6. Absorber pattern (p08) — law 9 core confirmed

Total-via-sealed-AuxC, projection-not-value, sealed iota (E0277 + sealed-trait note),
stuck off-diagonal (E0277; the diagnostic names the blanket's bound as the introduction
site — poisoning is localized and legible). **Trap**: an assumed obligation discharges
only if it syntactically matches the needed projection — `T: AuxC<T>` does NOT discharge
`<Ind<T> as AuxC<T>>::Out`; `Ind<T>: AuxC<T>` does. Assumptions match (with alias
expansion) syntactically; obligations are normalized.

## 7. Pi type (p09, p12, Lean verification) — the corrected story

### 7a. What was wrong in the rework's emission (all machine-checked)

1. **E0207, fundamental**: `impl<Input: Domain> InferUniv for AsType` (unit `AsType`) —
   a generic param appearing only in an assoc-type *value* never constrains. A unit
   struct can never carry a domain-dependent universe.
2. **E0091**: four-param aliases (`InU<U, T, L1, L2>`) — alias params must appear in the
   body; fold over `D: Domain` instead.
3. **E0277**: the `TotalU` Max fold demands `LMax` obligations at abstract points.
4. (p12's own errors, superseded): `AsType<D>` with `Type<<D as Domain>::U>` was
   **under-level** (missed the type-binder promotion) and argument-coupled;
   `Lambda<I, D>` indexed the carrier by the **argument** — not a function.

### 7b. The Lean-verified level rule (tmp/lean-verify/, Lean 4.35.0)

```
Nat → Nat : Type                                     ✓
List Nat → List Nat : Type                           ✓
(X : Type u) → List X → List X → List X : Type (u+1) ✓   ← the user's ListBinOp
(X : Type) → X : Type 1 ; Type → Type : Type 1        ✓
List.{u} (α : Type u) : Type u                       ✓
negative control: declaring the full Pi at Type u → hard error:
  "has type Type (u + 1) ... but is expected to have type Type u" ✓
```

Rule (Lean reference: `Type u = Sort (u+1)`; `A : Sort u, B : Sort v ⟹ (x:A)→B : Sort (imax u v)`):

> **Every piece contributes the universe of its type as a member — and `Type<W>` is
> itself a type at `Succ<W>`.**

| piece | contribution |
|---|---|
| term binder `x : A` (`A : Type<W_a>`) | `W_a` — `OfType<A>` / `OfTerm<x>` |
| **type binder `T : Type<W>`** | **`Succ<W>`** — its domain is the classifier, `level(Type<W>) = Succ<W>` |
| codomain `B : Type<W_b>` | `W_b` |
| **Pi / Sigma** | **`Type<Max fold>`** (imax→max; Prop decoupled) |
| Prop-tier Pi | **`Prop`** — no levels (impredicative by omission) |

`InU`/`OutU` as *family bookkeeping* (levels of scrutinees/outputs) stay as the rework
computed them; only the `TotalU` fold (the level of the Pi type *itself*, what `InferUniv
for AsType` wanted) gets the `Succ` row. Worked: `TotalU = Max<Succ<U>, U, U> ↝ Succ<U>`
(by subsumption — Agda level laws: idempotence, associativity, commutativity,
`lsuc (a ⊔ b) = lsuc a ⊔ lsuc b`, subsumption `a ⊔ lsuc a = lsuc a`, lzero neutrality —
implement these as macro-time normalization).

`U: Universe` as a Pi *argument* is Agda's `Setω` — Lean/Agda make levels *level
parameters* (`List.{u}`, `{n : Level}`), never term binders. Surface `U: Universe` params
desugar to level params carried by `AsType`/`AsTrait`/`Interface` — never `Domain` fields.
(Keeping the `U → U` contribution row is a defensible self-capping design choice, but
unfaithful to Lean.)

### 7c. The corrected emission (p14-validated; formation superseded by §7e)

```rust
pub mod ListBinOp {
    mod sealed { pub trait Seal {} }

    // the term telescope at level U — T is a type-binder field (the promotion source):
    pub trait Domain<U: Univ> {
        type T: Type<U>;
        type L1: List::AsTrait<U = U, T = Self::T>;
        type L2: List::AsTrait<U = U, T = Self::T>;
    }

    pub mod formation {
        pub struct AsType<U: Univ>(PhantomData<fn() -> U>);     // level params are ONLY carried by the type former
        impl<U: LSucc> Type<Succ<U>> for AsType<U> {}          // the computed fold — ListBinOp ↝ Succ<U>
        impl<U: LSucc> InferUniv for AsType<U> { type Univ = Succ<U>; }
        pub trait Gate: super::sealed::Seal {}
        pub trait AsTrait: Gate + TypeCheck<AsType<Self::U>> {
            type U: Univ;
            type Compute<Input: super::Domain<Self::U>>:
                List::AsTrait<U = Self::U, T = <Input as super::Domain<Self::U>>::T>;
        }
    }
    pub use formation::{AsTrait, AsType};

    pub mod intro {
        pub trait Interface {
            type U: Univ;                                        // ← declares the level instantiation
            type Compute<Input: super::Domain<Self::U>>:
                List::AsTrait<U = Self::U, T = <Input as super::Domain<Self::U>>::T>;
        }
        pub struct Lambda<I: Interface>(PhantomData<fn(I)>);    // CLOSED — never argument-indexed
        impl<I: Interface> super::sealed::Seal for Lambda<I> {}
        impl<I: Interface> super::formation::Gate for Lambda<I> {}
        impl<I: Interface> InferType for Lambda<I>
        where <I as Interface>::U: LSucc                         // the cap bound: U = L2 unformable
        {
            type Univ = Succ<<I as Interface>::U>;               // same fold, at I's instantiation
            type Type = super::formation::AsType<<I as Interface>::U>;
        }
        impl<I: Interface> super::formation::AsTrait for Lambda<I>
        where <I as Interface>::U: LSucc              // p14: MANDATORY — the TypeCheck supertrait
        {                                              // routes through the InferType impl's clause
            type U = <I as Interface>::U;
            type Compute<Input: super::Domain<Self::U>> = <I as Interface>::Compute<Input>;
        }
    }
    pub use intro::{Interface, Lambda};

    pub type Apply<F, D> = <F as AsTrait>::Compute<D>;   // β (E0091-safe spelling; D: Domain<F::U>)
}
```

- **Lambda story (p14-validated)**: closed carrier; one Interface impl = one level
  instantiation (Lean's universe monomorphism — "different instantiations create
  incompatible values"). The SOLE §7c amendment is the `where <I as Interface>::U: LSucc`
  bound on the `AsTrait for Lambda<I>` blanket — without it, E0277 `Lambda<I>: InferType`
  (rustc even suggests an assumption bound; law 3's minimal spelling matches the InferType
  impl's own clause). Everything else — including the same-trait supertrait
  `AsTrait: Gate + TypeCheck<AsType<Self::U>>` — is verbatim-correct. Teeth: β
  `Apply<Lambda<I0>, D0>` ↝ the right-projection body (non-vacuous — the flipped tooth
  fails E0277); promotion positively testable (`f::<AsType<L0>>()` at `f<X: Type<L1>>`);
  passable-Π at abstract F re-validated with **zero extra bounds** (U5) — TODO 3 resolved.
- **Negatives (p14)**: cap — `Interface for I2 { type U = L2 }` is *accepted*, but
  `g::<Lambda<I2>>()` at `AsTrait` fails E0277 `L2: LSucc` (the bound refuses it);
  under-level control — `PinnedAsType<L0>: Type<L1>` fails E0277 ("expected `L0`, found
  `L1`" — levels are strict, no cumulativity) while `AsType<L0>: Type<L1>` passes;
  monomorphism — `Lambda<I0>: TypeCheck<AsType<L1>>` fails **E0271** (projection
  mismatch `AsType<L0>` vs `AsType<L1>`), *not* E0277: rustc discharges TypeCheck via
  unification with the sole InferType impl and reports the ATB-equality failure. Right
  reason, wrong code — expect **E0271**.
- **Mixed-level telescopes (p14 — prediction falsified: TWO bounds, not one)**: when the
  fold KEEPS a Max node (`Max<Succ<U>, Succ<V>> ↝ Succ<Max<U, V>>`), the normalization
  relocates the LSucc evidence onto the Max projection: `U: LSucc`/`V: LSucc` discharge
  *nothing* in the normalized spelling and drop out. Working form:
  `impl<U: Univ, V: Univ> Type<Succ<Max<U, V>>> for MixedAsType<U, V>
  where V: LMax<U>, Max<U, V>: LSucc {}` — bound 1 `V: LMax<U>` (kernel
  `Max<A,B> = <B as LMax<A>>::Out`; mind the direction — `U: LMax<V>` is transposed),
  bound 2 `Max<U, V>: LSucc` **assumed** (abstract projection; discharges at concrete
  levels). The cap relocates to the Max node: `MixedAsType<L1, L2>` → E0277 `L2: LSucc`.
  Contrast the single-Max collapse (p12): `Max<Succ<U>, U, U> ↝ Succ<U>` — one LSucc
  bound, no Max node survives.
- **LSup** (p09 Form C) is retired to an escape hatch: every Pi lives at a declared
  level inside L0–L2; LSup only for quantification over all levels.
- Sigma: same contribution table (components contribute their levels;
  `Type<W>`-components contribute `Succ<W>`); Prop-tier Σ = the zstruct-at-Prop shape
  (rework's NonZeroNatural) — not yet probed.

### 7d. The Pi eliminator — `elim`/`conv` (p15-validated; fate pending under the
phantom-key ruling — not emitted in p16, see §7e)

Every type module is `{formation, intro, elim, conv}`. For the Pi the eliminator is
**induction on the sole (open) intro form** — the Eq-diagonal situation: conv fires at
`Lambda`-shaped points, including fully abstract `I`:

```rust
pub mod elim {
    pub trait TypeFamily<F: AsTrait>: crate::TypeFamily<InU = Succ<<F as AsTrait>::U>>
    where <F as AsTrait>::U: LSucc                  // trait-level where — REQUIRED (E0277 without it)
    { type Type: Type<Self::OutU>; }
    pub trait PropFamily<F: AsTrait>: crate::PropFamily<InU = Succ<<F as AsTrait>::U>>
    where <F as AsTrait>::U: LSucc
    { type Prop: Prop; }
    // ONE GAT per intro form — Pi has exactly one (Lambda, open in I).
    // p15-forced form — the level is carried as an explicit GAT PARAM (law 16):
    pub trait TypeMotive {
        type Lambda<W: LSucc, I: Interface<U = W>>: TypeFamily<Lambda<I>>;
    }
    pub trait PropMotive { type Lambda<W: LSucc, I: Interface<U = W>>: PropFamily<Lambda<I>>; }
    pub struct TypeInd<M: TypeMotive, F: AsTrait>(PhantomData<fn(M, F)>);
    pub struct PropInd<M: PropMotive, F: AsTrait>(PhantomData<fn(M, F)>);
    // + kernel-hook impls: TypeInd's is Lambda-keyed (OutU = the motive fiber's level,
    //   motive-dependent); PropInd's stays TOTAL (no output ATB — the p11 guard intact).
}
pub mod conv {
    // open-intro iota — double projection (p13 fix 1), NO recursion clause (no children);
    // NO extra assumptions beyond the generics' own bounds:
    impl<M: TypeMotive, W: LSucc, I: Interface<U = W>> TypeFamily<Lambda<I>>
        for TypeInd<M, Lambda<I>>
    {
        type Type = <<M as TypeMotive>::Lambda<W, I> as TypeFamily<Lambda<I>>>::Type;
    }
    // + Prop mirror — fully working (PropInd<PM0, Lambda<I0>>::Prop ↝ P0 asserted)
}
```

- **The abstract-I iota HOLDS** (the big unprobed claim): the fiber
  `<TypeInd<M, Lambda<I>> as TypeFamily<Lambda<I>>>::Type` discharges at fully abstract
  `I, M` with exactly the motive-API bounds — `W: LSucc` + `I: Interface<U = W>` subsume
  the sketched `I::U: LSucc`.
- The restored fold aliases are real and normalize concretely: `InU`/`OutU`/`TotalU`
  over ALL args discharge at concrete points — `InU<L0, TNil, TCons> ↝ L1` passes
  `g::<AsType<L0>>()` at `fn g<X: Type<InU<...>>>()`.
- **`Eval<F, D>` is dropped**: `Eval<F, D1>` and `Eval<F, D2>` both implement
  `TypeFamily<F>` → **E0119** (machine-checked, `neg-eval.rs`; `t-eval-two-ds.rs` shows
  the silent half — a single-D use compiles fine). β lives in the `Compute` GAT + `Apply`.
- The totality gap is the standard one: `TypeInd<M, F>` at abstract `F` → E0277
  (`neg-abstract.rs`), positive contrast at `F = Lambda<I>` in pos.rs.

### 7e. The Pi, third design (p16-validated) — coord scheme + witness-in-record

Three rulings (the some_thoughts design + the validated subscription):

1. **`T` is a coordinate, not a bound binder**: universe-relevant args (`U: Univ`,
   `T: Type<U>`) are carried by `AsTrait`/`Interface` as ATBs and `AsType<U, T>` as params —
   exactly like `List<U, T>`; term args are carried by a `Domain<U, T>` record. The level fold is
   emitted RAW — macro-syntactic parse → dedup → Max/Succ tree — and **rustc reduces
   it**: `InU<U, T> = Max<U, OfType<List::AsType<U, T>>> ↝ U` (List's InferUniv + the
   reflexive LMax blanket). Consequences: the §7c formation `Type<Succ<U>>` and ALL its
   `LSucc` assumptions are dead (no Succ node in the coord fold — `Lambda`'s InferType and
   AsTrait blankets have ZERO where-clauses); **`U = L2` is now FORMABLE**
   (`AsType<L2, T_L2>: Type<L2>`) — the Girard-dangerous ∀T object no longer exists in
   the object language: Girard prevention by non-existence. Strict levels bar
   cross-level nesting (`AsType<L1, ..>: Type<L2>` → E0277, `t-nesting.rs`), so L2-level
   bases are minted, not nested.
2. **The phantom key** — `pub trait TypeMotive {}` (open). No motive ceremony for the
   Pi: one intro form (`Lambda<I>`); a motive over a record domain degenerates to
   Compute (one GAT, no IHs); the coproduct-of-motives shape is wrong (the domain is a
   product) — the zstruct no-Motive ruling, inherited. The genuine induction for a
   record-with-a-match lives at the FIELD's domain (`List::elim::TypeMotive`), keyed
   by captures.
3. **Witness-in-record (spelling 2 — the ATB)** — the subscription that kills §8a:

```rust
pub trait TypeFamily<U: Univ, T: Type<U>, Input: Domain<U, T>> {
    type Out: List::AsTrait<U = U, T = T>;
}
pub trait TypeMotiveDomain<U: Univ, T: Type<U>, M: TypeMotive>: Domain<U, T> + Sized {
    type TypeInd: TypeFamily<U, T, Self>;   // the per-point eliminator membership —
}                                           // ATB bounds are IMPLIED (law 18)
pub trait Interface {
    type U: Univ;  type T: Type<Self::U>;  type M: TypeMotive;
    type Compute<Input: TypeMotiveDomain<Self::U, Self::T, Self::M>>: List::AsTrait<..>;
}
// the body's Compute — TOTAL BY CONSTRUCTION (every obligation from bounds):
type Compute<Input: ..> = <<Input as TMD<U, T, M>>::TypeInd as TypeFamily<U, T, Input>>::Out;
```

   **Spelling 1 refuted** (the trait where-clause `where TypeInd<.., Self>: TypeFamily<..>`
   instead of the ATB): trait where-clauses are obligations on impls, never implied
   bounds — a single E0277 at exactly the Interface impl's Compute GAT value, and
   rustc's suggested fix is the unrepresentable GAT-param clause (§8a's wall,
   reproduced verbatim) — `spelling1.rs`. **Spelling 2 is CLEAN** (`pos.rs`).

   The Concat emission (`tmp/probe-16/pos.rs`): `M` (phantom impl) + `InputRec<L1, L2>`
   (Domain impl) + ctor-keyed **TMD impls** (`type TypeInd = Arm__..`) + ctor-keyed
   **decl-family impls** on the arms (the arm RHS lives here) + List-hook impls on the
   arms (some_thoughts step (b)) + `CapMotive: List::elim::TypeMotive` — the **E0046
   exhaustiveness witness**, GAT values mirrored into the TMD impls + `Body`/`Fn`/
   `Apply` via `InputRec`. Teeth: β through the recursion clause
   (`Apply<.., TCons, TCons> ↝ [3,3]`; the wrongtooth's E0277s print the fully-normalized
   computed values); passable (concrete + abstract-F, **zero extra bounds**); E0046 missing-arm
   and E0119 rogue-TMD negatives (the determinism pin). **`impl Interface for Body`
   ELABORATES — §8a is dead.**

   Two forced deviations (both rustc-suggested, both machine-captured in
   `err-pos-pass1-specform.txt`): **(a)** `+ Sized` on `TypeMotiveDomain` — an ATB bound
   whose trait args mention the trait's own `Self` needs `Self: Sized` (law 19);
   **(b)** the recursion clause `where InputRec<Tail, L2>: TypeMotiveDomain<U, T, M>` is
   needed on the Cons **TMD impl** too, not just the Cons arm's family impl — the ATB
   bound check cascades; rustc suggests exactly the clause.

### 7f. The Prop-tier subscription (p17-validated) — Forall, Exists, ConcatNil

**Toolchain note**: p17 is the FIRST probe validated under the pin (rustc **1.99.1**,
edition 2024) — its captures are **T9's golden** (the p01–p16 artifacts stay 1.91.1
history).

**Capture provenance** (audit-verified 2026-10-27): every `err-*.txt` capture was
re-authored through the write tools from fresh rustc runs (bash authorship is
banned); the dumps are byte-identical to fresh renders except each lacks the
file-final newline, and `err-pos-pass1.txt` additionally differs from the byte-exact
original render by 4 decoration-length lines (3 caret underlines, 1 suggestion `+`
run) — codes/spans/messages byte-identical. The E0782/E0404 statement-alias claims
are reported rustc behavior without an in-repo capture (the pass-1 source variant is
not preserved; only its stderr is). **F-T4-1 applies throughout**: no domain-wide `InferType` blanket (E0210 in
user crates); per-ctor implants + explicit `L: List::AsTrait<..> + InferType<Type =
List::AsType<..>>` judgement bounds at every abstract Eq::AsTrait endpoint (the p06
blanket sites re-derived — `pos.rs`'s congr).

**The Forall formation** (the Prop image of `decl zfn`, validated end-to-end as the
`ConcatNil` theorem — `tmp/probe-17/pos.rs`, CLEAN):

- `AsProp<U, T>: Prop` — **no level params** (p11); the coord scheme survives (U, T as
  ATB coords, L carried by the `Domain` record). `AsTrait: Gate + PropCheck<AsProp<Self::U,
  Self::T>>` (NOT TypeCheck) — the passability route is the Lambda carrier blanket's OWN
  `InferProp` impl (p04 carrier form) with **ZERO extra bounds** (open question 2: trivially
  yes — at Prop there are no levels to carry).
- **[the central finding] the STATEMENT cannot be carried by the ATB bounds.** The statement
  `Eq(Concat(L, Nil), L)` has a GAT-projection X endpoint (`Concat::Apply<L, Nil>`)
  whose WF demands `Concat::InputRec<L, Nil>: ListBinOp::TypeMotiveDomain` (the Concat
  Compute GAT-param bound) at EVERY site the bound elaborates: the
  `formation::AsTrait::Compute` / `intro::Interface::Compute` **declarations** (the GAT
  param `Input` is out of where-clause scope — **§8a's wall at the WF level**, E0277
  unescapable; rustc's own suggested fix is the unrepresentable GAT-param clause), and —
  via a trait where-clause on the family — the `PropMotiveDomain` declaration and the
  Body's double projection. All captured (`err-pos-pass1.txt` — 14 errors, the
  statement-typed first pass). The statement **alias** is unspellable anyway
  (`pub type Statement<..> = Eq::AsTrait<..>` is E0782 — a trait ref is not a type; the
  alias in ATB-bound position is E0404). **Working shape**: the Compute GATs and the
  family output ATB carry the **endpoint-free codomain sort** (`Eq::AsTrait<U = .., T =
  ..>` — "an Eq at the coords", endpoints existential); the statement is carried by the
  **ctor-keyed arms** (assumption clauses — the recursion clauses are assumable there)
  and the **teeth** (the PropCheck unification forces it at concrete points).
- `PropMotiveDomain` (spelling 2 at Prop): the `PropInd` ATB bounded by the Prop family
  — **law 19's `+ Sized` corner REAPPEARS** (open question 1: without it, E0277 "the
  size for values of type `Self` cannot be known at compilation time" at the ATB bound —
  `t-pmd-sized.rs`); the arms + ctor-keyed PMD impls mirror p16 (the Cons side carries
  the arm's clauses — the cascade). `CapMotive: List::elim::PropMotive` (the NEW List
  hook — a Type-sorted domain mints BOTH family images per the tiering law; the Prop
  fiber is guarded `type Prop: Prop`) is the E0046 exhaustiveness witness with constant
  `P0` fibers (p16's constant-fiber analog; unconsumed).
- **The Cons arm is assumption-heavy — the explicit ledger** (all assumed at the arm/TMD impl,
  discharged at the teeth): the ConcatNil recursion clause (the IH source); **Concat's
  own recursion clause** (the statement-X normalization — a Prop-tier proof inheriting
  a Type-tier recursion assumption); the F-T4-1 judgement bound on `Tail`; the
  stuck-`Concat::Apply<Tail, Nil>: InferType<Type = ..>` assumption (per-ctor implants cannot
  type a stuck projection — spelled in the stuck normal form, since assumptions match
  syntactically while obligations normalize); the IH's Eq-endpoint assumption (the
  family bound is endpoint-free); and the p06 congr-delegation gap
  (`congr::Ind<IH>: AuxC<..>` — Eq has one ctor). The **wrongtooth** proves it all
  non-vacuous: the flipped teeth print the FULL β cascade (`Refl<.., Nil>` ≠
  `Refl<.., Cons>` E0277; the PropCheck X≠Y **E0271** — `err-wrongtooth.txt`).

**Where Prop-tier β meets Type-tier β** (open question 3): at THREE sites — the Nil
arm's Refl COORDINATES (the unification normalizes `Concat::Apply<Nil, Nil>` through
Concat's Nil arm — Type-tier β fixing a Prop-tier ctor coordinate); the Cons arm's goal
reduction (`Concat::Apply<Cons, Nil>` ↝ `Cons<H, Concat(T, Nil)>` through Concat's Cons
arm + its recursion clause); and the teeth's full cascade (Prop Compute → the PMD ATB →
the ctor-keyed arm → the congr diagonal iota → Refl — one unification).

**The Exists formation** (`zstruct` at Prop — `exists.rs`, CLEAN): the `prop` marker
elaborates as the ATB **sort bound** `type MyProp: SomeProp::AsTrait<X = ..> + Prop`
(the macro cannot query the family's sort — the marker reifies it); `type`-marked
members stay `type X: Type<L0>` (`Type<L0>` is already the sort bound).
`intro::Data` → `intro::Exists`; the `Interface` unchanged. The **projection filter**:
only `prop`-marked members mint module projections (`MyExists::MyProp<D>` ✓ —
`exists.rs` tooth 3; `MyExists::X<D>` → **E0425** — `t-proj-filter.rs`). The hooks per
the tiering law: `PropFamily` ONLY, the **shipped-Eq shape (NO output ATB)**, `InU`
hardcoded (the p15 fixed-level precedent). **The `+ Prop` cost** (open question 4): the
VALUE class needs per-ctor `impl Prop` on the Prop-family intro ctors (`Unit<X>`);
the formations keep per-formation `impl Prop` (the Eq precedent — a blanket over
generic Self is E0210 in user crates, F-T4-1); and the sort bound must be assumed at EVERY
judgement site — drop it from the `Interface` and **two E0277s** fire, at the InferProp
and AsTrait blankets (`t-prop-bound.rs`). No E0119 risk measured (per-formation impls,
disjoint types).

**[Amendment — the author's trait-split ruling, 2026-10-27 (T8b)]** the `+ Prop`
sort bound above is a **category error**: `Prop`/`Type<U>` mark *formations* (the
`::AsType`-side type formers — `Eq::AsProp: Prop`, `eq.rs:26`);
`InferProp`/`InferType` (plus the `PropCheck`/`TypeCheck` sugar) judge *terms*, the
`::AsTrait` side (`Eq::Refl: InferProp<Prop = AsProp<..>>`, `eq.rs:57`). The tell:
the probe had to invent a per-ctor `impl Prop for Unit<X>` value class
(`exists.rs:129`) that exists nowhere in the kernel — and under `+ Prop`, Eq's own
`Refl` could never discharge a `prop` slot (`Refl: InferProp` holds; `Refl: Prop` is
false). The bound is **`+ InferProp`** — the F-T4-1 Type-side mirror (`+ InferType`,
exact `+ InferType<Type = AsType<..>>` / `+ PropCheck<AsProp<..>>`).
`tmp/probe-17b/` (T8b) re-validates the Exists §2/§5.1 material under the corrected
bound and measures the supertrait elaboration variant; its artifacts supersede
`tmp/probe-17/` as T9's golden.

**The negatives** (§5, all captured verbatim): tier mismatch — a `prop` member bound to
a Type-domain family is E0277 **at the ATB site** (`Nil<L0, TInt>: Prop` "required by a
bound in `Interface::MyList`" — `neg-tier-mismatch.rs`); no-large-elim — a Type-tier
value in the Prop fiber is E0277 **at the output ATB** (the p11 guard —
`neg-no-large-elim.rs`); missing arm — **E0046** at the Prop motive
(`neg-missing-arm.rs`); tier coherence — a `List`-typed value in the Eq-sorted Compute
renders as **E0277 + a CROSS-DOMAIN "similarly named trait" note**
(`List::formation::AsTrait` vs `Eq::formation::AsTrait` — `neg-tier-coherence.rs`).
**The ambient leak is REAL** (§5.5, non-diagnostic — `t-ambient-leak.rs`): the X ATB is
ambient-readable (`<D as MyExists::AsTrait>::X` compiles — the filter is a SURFACE
filter), and ambient Rust can hand-mint a `TypeFamily` hook on the Prop domain (the
guard is BY EMISSION — the DSL cannot reach it; the DSL-spellable Prop elim is guarded).
Open question 5: **no DSL-expressible large elim remains**. The `AsWitness` split would
close the cross-crate half of the leak (E0603); capture-don't-build stands — soundness
rests on the seals either way.

**DIAGNOSTICS.md row seeds** (1.99.1 default solver): tier mismatch → E0277 at the ATB
value ("required by a bound in `{I}::{member}`"); no-large-elim → E0277 at the fiber
value ("required by a bound in `{Family}::Prop`"); tier coherence → E0277 + the
similarly-named-trait note; the statement-in-a-GAT-bound WF cascade → E0277 ×n with
rustc's unrepresentable GAT-param-clause suggestion (the §8a render, `err-pos-pass1.txt`).

## 8. zfn with a body — `match L as List::AsTrait<...> { ... }` (induction half:
p07/p15-validated; passability half: **refuted**, §8a)

**`decl zfn` and `zfn` are one framework, two layers.** A defined zfn = the decl-form Pi
plus a macro-minted body:

1. Formation: as §7c (`Concat::AsType<U> : Type<Succ<U>>` — the `T : Type<U>` binder
   promotes; the match scrutinee's telescope is the same Domain record).
2. The match lowers to the p13 Motive machinery: scrutinee → family point; arms →
   Motive GATs (`type Nil: Family<Nil>` / `type Cons<Head, Tail, IH_Tail: Family<Tail>>:
   Family<Cons<..>>` — **exhaustiveness enforced at the Motive impl via E0046**);
   recursive surface calls `Concat::Apply<Tail, L2>` desugar to the **IH GAT param**
   (the original doc's emission law 5 — "IH = the recursive Apply at the binding; the
   macro codegens IH_{Binding}"), instantiated by conv as `Ind<.., Tail>` under the
   recursion clause; coords (L2) are carried as Motive *trait* params (p13 fix 2).
3. `Concat::Apply<...>` is the single call surface for both decl and def zfn; it
   normalizes at ctor points: Apply → Compute/Ind routing → conv (double projection!)
   → motive → handlers. The totality gap at abstract scrutinees = the recursion clause
   (assumed), same as p07/p13.
4. ~~A defined zfn is **passable** by wiring its body-Interface's `Compute` through its
   induction — "the induction IS the lambda body"~~ — **REFUTED (p15)**: see §8a.

### 8a. The subscription refutation (p15) — the GAT totality wall

The §8(4) wiring — `Compute<Input> = <Concat::Ind<Input::L2, Input::L1> as
Concat::TypeFamily<Input::L1>>::Out` — is **E0277** (`pos-concat-sub.rs`): the Interface's
`Compute` GAT value is elaborated at the ABSTRACT `Input`, where Concat's ctor-keyed
family membership cannot fire (`Ind<..>: TypeFamily<Input::L1>` unmet; rustc's suggested
fix — a where clause mentioning the GAT param — is unrepresentable Rust). Three walls,
mutually exhaustive:

1. Naive routing → E0277 — **no assumable site** for the recursion clause inside a GAT
   value (GAT where-clauses carry no obligations — law 16).
2. Total blanket over the family → **E0119** (conflicts with the ctor-keyed routing,
   `neg-catchall.rs`).
3. Total blanket alone → nothing writable at the abstract point: the codomain
   (`List::AsTrait`) is **sealed**, so no stuck/neutral inhabitant is mintable from
   `Domain` bounds — the only total `Compute` bodies are telescope **projections**
   (`<Input as Domain>::L2`, the Nil arm) or ctor-apps — and the wrong-tooth proves the
   projection body is NOT Concat (at a Cons-shaped input the Pi surface yields the Nil
   arm: `Nil<..>: Assert<Cons<..>>` E0277 — disagreement machine-checked).

**Consequence**: `Interface` impls are total-by-construction; a *partial* (match-defined)
function cannot subscribe. Passable Π (TODO 3) holds for **total bodies** (p14:
projections, ctor-apps — `I0` validated); a defined zfn cannot be one. Candidate
resolutions, for ruling:

- **(A) Witness-in-telescope**: the defined-zfn Pi's `Domain` carries the codomain point
  as a field (`type Out: List::AsTrait<..>`); `Compute<Input> = <Input as Domain>::Out`
  — total as a projection; callers at concrete points instantiate `Out` via
  `Concat::Apply`, so the two surfaces agree **by construction**. The function becomes a
  section (pointwise-supplied output) — shape-kin to Σ / the rework's NonZeroNatural
  (fields + an Eq witness).
- **(B) Neutral terms**: per-zfn stuck carriers (`Concat::Neut<..>` with an
  `InferType { Type = List::AsType<..> }` implant) + `Compute`'s codomain bound spelled
  `TypeCheck<List::AsType<..>>` instead of `List::AsTrait<..>` — `Compute` is total but
  NEVER reduces (an opaque function symbol); only the zfn's own `Apply` computes.
  Faithful to MLTT neutral terms; loses computation through the Pi surface.
- **(C) Drop defined-zfn passability**: only total bodies subscribe; defined zfns remain
  `Apply`-only. Simplest; recursion is not first-class.

p07's Concat (branch-handler regime per `dtt_design.md`) reorganized into
`{formation, intro, elim, conv}` compiles **verbatim, zero changes** — and
`Concat::Apply` normalizes as before. The refutation hits only the passability wiring.

**p16 RESOLUTION**: the wall is dead. The (A)/(B)/(C) fork was answered by a fourth
design (the user's): per-point eliminator membership is carried by the INPUT RECORD as an ATB
bound (§7e, spelling 2) — the body's `M` keys the witness family locally, and the
`Compute` value is a total-by-construction double projection. (A)/(B)/(C) all retired.

## 9. Emission laws (accumulated, all machine-checked unless noted)

1. `sealed` at the domain root; pub+sealed gates; all implants inside the module.
2. Classifier level params are marker-bound (`Univ`) — never fn-trait-gated (`LSucc`).
3. Assumption clauses are where-clause obligations that must **syntactically match** the needed
   projection (with alias expansion); obligations are normalized — emit mixed spellings
   when folds normalize (p09's minimality matrix); re-spell at every abstract Max-user.
4. Alias params must appear in alias bodies (E0091); alias bounds are decorative.
5. At most ONE domain-wide `InferType` blanket (E0119); concrete-headed blankets are safe.
6. Never redeclare an ATB across a supertrait edge (silent divergence); distinct family
   trait names per eliminator style; qualified projections (E0576 beats silent ambiguity).
7. GAT bounds are ATB mentions (`Self::Field`), never bare `Self` (E0277 ×2).
8. `TotalU` fold: type binders contribute `Succ<W>` (Lean-verified); term binders and
   codomains contribute their levels; normalize via the Agda level laws at macro time.
   When normalization KEEPS a Max node, the LSucc evidence relocates onto the
   projection: assume `Max<U,V>: LSucc` (component `LSucc`s drop out), plus one
   `LMax` bound for the node (`V: LMax<U>` — `Max<A,B> = <B as LMax<A>>::Out`),
   and the cap holds at the Max node (L2-touching instantiations refused) (p14 mixed).
9. A carrier-form blanket discharges its TypeCheck supertrait through its own InferType
   blanket (no extra bound); an `I`-form blanket needs the extra bound (p04).
10. PropCheck-supertraits demand member-wide InferProp sources; Prop families are
    parameterized by the hypothesis (E0207 otherwise).
11. Motive conv needs the double projection; domain coords are Motive trait params.
12. Values live only at iota/diagonal sites; projections everywhere else (law 8, orig).
13. UIP is the Refl implant — consumed by projection, never assumed (law 7, orig).
14. No `?Sized` with fn-pointer PhantomData carriers.
15. The cap is unprovability: no `LSucc for L2`; the T-binder's `Succ<U>` refuses
    formation at the top level by itself.
16. Assumptions over GAT params are carried as **GAT param bounds**, never GAT where-clauses — GAT
    where-clauses are NOT elaborated at the GAT-value check (p15: every concrete motive
    impl E0277 under the where-clause form, even with the clause present; the param form
    `Lambda<W: LSucc, I: Interface<U = W>>` works — and is what makes the abstract-I
    iota assumable).
17. The GAT totality wall: a GAT value in an impl is elaborated at the ABSTRACT param —
    impl-time totality. Partial (ctor-keyed) computations cannot back a GAT value; only
    projections, ctor-apps, or (if ruled in) neutrals can (p15 §8a). **Escaped (p16)**:
    per-point eliminator membership as an ATB bound on the GAT param's trait (§7e) —
    bounds carry the membership, the value is the double projection.
18. Implied bounds = supertraits + **ATB bounds** ONLY. Trait where-clauses are
    obligations on impls, never implied bounds — a membership needed by a GAT value
    must be assumed at an ATB bound on the GAT param's trait (p16 spelling test: the
    where-clause form detonates with a single E0277 at the GAT value; the ATB form is
    clean).
19. An ATB bound whose trait args mention the trait's own `Self` requires
    `Self: Sized` — spell the trait `... : Domain<U, T> + Sized` (else E0277 "size for
    values of type `Self` cannot be known at compilation time"; rustc's own first
    suggestion) (p16).

**Law-adjacent amendment (2026-10-26, author ruling)**: zstruct mod-root projections
are coord-named uniformly — every coord mints
`pub type {Coord}<D> = <D as AsTrait>::{Coord};`, same rule as members. Supersedes
probe-10:676's `Entity<D>` (hand-written anomaly, inconsistent with its own member
lines); the golden test pins the substitution.

## 10. TODO ledger

| TODO | status |
|---|---|
| 1 hiddenness, 5 seal path, 6 promotion, 11 diagonal binder, 12 Concat emission | **resolved** (p03–p07) |
| 2 zstruct open questions, 7 Data implants, 8 const GENERATOR | **resolved** (p10) |
| 4 LProp semantics / large-elim guard | **resolved** (p05 + p11: Prop decoupled; guard at the output ATB) |
| 3 passable Π | **resolved** (p16 §7e: witness-in-record — the §8a wall is dead; concrete + abstract-F application, zero extra bounds) |
| 9 ToSchema arms, 10 nested congr! naming | open (surface-level) |
| Pi emission (rework §Pi) | **resolved** (§7c p14-validated; sole amendment = the LSucc bound on the Lambda-AsTrait blanket) |

## 11. Next steps

- **p15 — DONE** (`tmp/probe-15/`): four-module Pi validated (§7d) — the open-intro iota
  at abstract `I` holds; Prop mirror works; `LSucc`/`LMax` rename behavior-neutral;
  `Eval` dropped (E0119); Concat reorganized into `{formation,intro,elim,conv}`
  verbatim. The subscription (§8(4)) is **refuted** — the GAT totality wall (§8a).
- **p16 — DONE** (`tmp/probe-16/`): idempotent kernel (reflexive LMax blanket, rows
  dropped), coord-scheme formation (raw fold, `U = L2` formable, zero `LSucc` where-clauses),
  the spelling test (trait where-clause E0277 / ATB clean — law 18), and the
  witness-in-record Concat end-to-end — **§8a dead**; E0046/E0119 negatives;
  passability concrete + abstract-F.
- **p17 (next)**: nested matches on the p16 scheme — the `match_{Var}` module tree
  (fresh `Capture` per match; outer pattern bindings enter the inner capture; the
  module-valued outer arm's `Out` needs an inner-membership where; recursive calls
  with modified args get per-call-site recursion clauses keyed by the call's
  coordinates). Also pending: the Pi's own `elim`/`conv` fate under the phantom-key
  ruling (retire §7d?), and `Forall` (the Prop-tier mirror).
- **p18** (optional): Sigma proper (closed form: Σ over a family; Prop-tier Σ = NonZeroNatural).
- Fold rulings into a corrected design doc (v3 delta against `dtt_design_rework.md`).

## 12. Artifact index

| dir | contents |
|---|---|
| `tmp/probes/p01.rs` | kernel+algebra positive (compiles) |
| `tmp/probes/p01n.rs` | cap + LSucc-classifier negatives (E0277) |
| `tmp/probes/p02.rs` | zenum List end-to-end (compiles) |
| `tmp/probe-03/` | closure negatives (E0277/E0603 + sealed-trait note) |
| `tmp/probe-04/` | promotion forms: doc-form E0277, doc-form+bound CLEAN (prediction falsified) |
| `tmp/probe-05/` | Eq Prop tier + UIP implant (clean) |
| `tmp/probe-06/` | congr delegation (pos-fixed is the kernel-revised baseline: List InferType blanket) |
| `tmp/probe-07/` | **validated Rust baseline** — double/Concat induction + totality negatives |
| `tmp/probe-08/` | absorber isolation + the syntactic-match trap |
| `tmp/probe-09/` | Pi dissected: E0207/E0091/assumption clauses; Form B (3 mixed bounds) + Form C (LSup); β via GAT |
| `tmp/probe-10/` | zstruct verbatim (no extra bound) + GAT-transport + ?Sized negatives |
| `tmp/probe-11/` | Prop decoupling + guard-by-construction + Prop-tier Pi |
| `tmp/probe-12/` | Pi Form B-prime (bound-free uniform / one-bound mixed) — **superseded by §7c** |
| `tmp/probe-13/` | Motive machinery (both valences, both fixes) + E0221/E0576/divergence |
| `tmp/probe-14/` | corrected Pi (§7c) validated: pos (clean), pos-specform (verbatim capture → the one bound), wrongtooth (non-vacuous β), neg1 cap / neg2 under-level / neg3 monomorphism (E0271), mixed + mixed-neg (two bounds: direction + relocation) |
| `tmp/probe-15/` | four-module Pi: open-intro elim/conv (pos clean), motive GAT-param fix, rename sweep (base.rs), subscription refutation (pos-concat-sub E0277 + neg-catchall E0119 + wrongtooth disagreement), Eval dropped (neg-eval E0119 + t-eval-two-ds silent half), abstract-F gap (neg-abstract E0277), hook-where requirement (neg-hook-nowhere), fold-alias normalization tooth |
| `tmp/probe-16/` | **current baseline** — idempotent kernel + coord-scheme Pi + witness-in-record Concat (pos clean, §8a dead); formation-oldkernel (E0277 `U: LMax<U>` — the motivating capture), spelling1 (E0277 at the GAT value — law 18), neg-keep-rows (E0119), neg-cap (E0277 — cap survives), neg-missing-arm (E0046), neg-rogue-tmd (E0119 — determinism pin), wrongtooth (non-vacuity, prints normalized values), t-nesting (strict levels), t-oldkernel-idem (blanket load-bearing), err-pos-pass1-specform (the two forced deviations) |
| `tmp/probe-17/` | **Prop-tier subscription (1.99.1 — T9's golden)** — Forall + Exists + ConcatNil end-to-end (pos/exists clean; the Cons-arm bounds ledger); the statement-cannot-be-carried-by-the-bounds WF cascade (err-pos-pass1, 14 errs — §8a at the WF level; E0782/E0404 the alias); wrongtooth (non-vacuity: E0277 + E0271, prints the full β cascade); t-pmd-sized (law 19 REAPPEARS at Prop — E0277 size-for-Self); t-prop-bound (the `+ Prop` blanket cost — E0277 ×2); t-proj-filter (E0425 — the filter holds); neg-tier-mismatch (E0277 at the ATB site), neg-no-large-elim (E0277 at the output ATB — the p11 guard), neg-missing-arm (E0046 at the Prop motive), neg-tier-coherence (E0277 + cross-domain note); t-ambient-leak (NON-diagnostic — the X-leak + the ambient-minted TypeFamily; AsWitness capture-don't-build) |
| `tmp/lean-verify/` | Lean 4.35.0 Pi-rule proofs: `verify.lean` (clean), `wrong.lean` (E: Type (u+1) vs Type u) |
