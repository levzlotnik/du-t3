# Rust DTT Project Design

The complete system design: the emulations, the crate structure, and the build roadmap.
Companion documents: `dtt_design.md` (the original surface/emission spec), `dtt_design_rework.md`
(the kernel + Motive rework), `some_thoughts.md` (the coord-scheme Pi), `FINDINGS.md` (the
experimental record — every claim below marked *validated* is machine-checked there), and
`tmp/` (the probe artifact archive — validated on rustc 1.91.1, kept as
read-only history; the corpus itself is pinned to 1.99.1 via `rust-toolchain.toml`,
migrated 2026-10-26).

---

## Background

### The emulations

| Rust | DTT |
|---|---|
| a trait | a type |
| a trait with generic params | a type family (points ↦ types) |
| a trait's ATBs | the type's coordinates |
| a struct | a term |
| an impl | an introduction rule |
| impl selection + projection normalization | the computation rules (β, iota) |
| a where-clause | an assumption |
| a trait bound | a typing judgement |
| a module | a local emission structure |

**Traits → types.** `trait List::AsTrait { type U: Univ; type T: Type<Self::U>; }` *is* the
type `List` with coordinates `U, T`. A parametric trait is a family:
`trait Concat::TypeFamily<L1: List::AsTrait> { type Out: ...; }` maps a point `L1` to a type.
Projections `<L as List::AsTrait>::T` recover coordinates of terms.

**Structs → terms.** Constructors (`List::Nil<U, T>`, `List::Cons<..>`) are structs; so are
eliminators, carriers, and function values (`Concat::Fn<U, T>`). Terms are never runtime
values — everything here is type-level.

**Impls → intro + computation.** Ctor implants and promotion blankets are the introduction
rules; β-reduction and iota are just the trait solver normalizing projections through impls.
We never write a checker: **rustc is the kernel**, and the design arranges Rust so that
rustc's rejections are exactly DTT's rejections:

| rustc error mode | DTT meaning |
|---|---|
| E0277 (unmet supertrait) | closure (sealed membership), the Girard cap, unmet obligations |
| E0046 (missing item) | match exhaustiveness (at the motive impl) |
| E0119 (conflicting impls) | coherence = determinism of emitted families |
| E0271 (type mismatch) | level/monomorphism mismatch (`AsType<L0, T> ≠ AsType<L1, T>`) |
| E0603 (private seal) | seal naming |

**Modules → local emission structures.** Rust macros are *local*: a proc macro sees only its
token stream. Every emitted node therefore lowers into a fixed module shape —
`pub mod Name { formation, intro, elim, conv }` — and this **convention is the only
cross-item linking layer**: a downstream `zfn` in a different file/crate links to a `decl zfn`
purely through the convention's fixed names. The convention is the ABI (and later, the
`dtt-driver`'s recognition target).

### The spellings

- **`AsTrait`** — the type in *bound position* (the RHS of `:`): `L: List::AsTrait<U = U, T = T>`.
  Coordinates are ATBs. Membership is either **sealed** (zenums: closed ctor sets — closure
  by seal-in-supertrait-position) or **open** (zstructs and Pi types: downstream bodies
  subscribe via an `Interface`).
- **`AsType<coords>`** — the type in *term position* (the LHS of `:`): passable as an
  argument to type constructors (`List::AsType<U, List::AsType<U, T>>` = `List (List T)`).
- **`AsProp<...>`** — the Prop-tier `AsType`. Checked by `PropCheck`.
- **`Type<W: Univ>`** — the Type-tier classifier; level params are marker-bound only.
- **`Prop`** — a decoupled marker: no level, never enters `LMax`/`LSucc`, impredicative
  (p11). No-large-elimination is enforced *by construction*: the Prop elim hook's output ATB
  is `type Prop: Prop` — producing a Type-tier value there is E0277.
- **`Univ`** — the level ladder: sealed `L0/L1/L2` (pure Type-side: L0 = Type 0, …),
  `LSucc` with **no impl for `L2`** (the Girard cap — prevention by unprovability), `LMax`
  with the 6 concrete cross rows **plus the reflexive blanket** `impl<U: Univ> LMax<U> for U`
  (idempotence; load-bearing — raw emitted folds reduce at abstract points to the reflexive
  row, which only the blanket discharges). `Max`/`Succ` are aliases over the fn-traits;
  `OfTerm<T>`/`OfType<Ty>` project a term's/type's level.

### The judgement machinery: `InferType`/`InferProp` vs `TypeCheck`/`PropCheck`

Two sides, elaboration and checking:

- **`InferType { type Univ: Univ; type Type: Type<Self::Univ>; }`** — the *elaboration*
  interface: a term carries its universe and its type as ATBs. This is what the trait solver
  reads; a term is single-valued (it inhabits exactly one type).
- **`TypeCheck<Ty>: InferType<Type = Ty>`** — the *checking* interface: the judgement
  `X : T` as a usable bound, discharged by unification against the sole `InferType` impl
  (which is why level mismatches surface as E0271 — projection unification failure, not a
  missing impl).
- Kernel blanket: `impl<T: InferType> TypeCheck<<T as InferType>::Type> for T` — every
  term with a known type is checkable against it, for free.
- **Mirrors at the Prop tier**: `InferProp { type Prop: Prop }` / `PropCheck<P>` + blanket —
  same split, no levels.

The distinction matters for the surface grammar: `X: T` in `dtt!` syntax desugars to a
`TypeCheck`/`PropCheck` bound (or an `AsTrait` bound for our own types); `InferType`/
`InferProp` are the machinery those bounds elaborate into.

### The principles underneath (all machine-checked, see FINDINGS)

- **Bounds carry assumptions valid for all inputs; ctor-keyed impls hold only per shape.**
  A GAT value in an impl is elaborated at the abstract param — impl-time totality. The
  p16 resolution: per-point eliminator membership is carried by the *input record* as an ATB bound
  (the witness-in-record design), so a match-defined function's `Compute` value is a
  total-by-construction double projection. Implied bounds = supertraits + ATB bounds only —
  trait where-clauses are obligations, never implications.
- **Levels are computed, never declared.** The macro emits the fold *syntactically*
  (parse → dedup → `Max`/`Succ` tree over level params and `OfType` nodes) and **rustc
  reduces it**. Type binders in `decl zfn` are coordinates (contributing their own level),
  so the Pi formation carries no `LSucc` node at all; the Girard-dangerous ∀T object does
  not exist in the object language.
- **Exhaustiveness is E0046 at the scrutinee's motive impl.** A `match` lowers to a motive
  impl of the matched domain's `TypeMotive`; missing arms detonate at that impl.
- **`decl zfn` vs `zfn`** — the computational layer: `decl zfn` declares and names a Pi
  type; `zfn` defines a body by restating its telescope and subscribing to the decl's
  `Interface`. **`theorem` vs `proof`** — the reasoning layer: the Prop-tier image of the
  same pair (a statement is a telescope ending in a Prop; a proof inhabits it). Proofs
  compose from validated pieces: direct witnesses (`Refl`), induction (Prop-tier motives),
  congruence (the delegation regime), and appeals (`Apply` of another theorem).
- **No large elimination, except subsingleton-qualified** (ruled 2026-10-27). Type-sorted
  domains mint both family hooks; Prop-sorted formations mint the Prop image only —
  `PropFamily`, no output ATB, **never a `TypeFamily` hook**; proof elimination is
  `Apply`. The one sanctioned exception — a subsingleton Prop formation eliminating
  into Type (Lean's rule: ≤1 ctor, every ctor arg Prop-sorted or index-pinned; `Eq`
  qualifies, `Exists` does not) — is **not minted in v0.1**; the `Eq` macro family +
  transport is a TODO (2026-10-27). Law text: `tasks/T8-prop-subscription-probe.md`.
- **Sort markers vs inference traits** (ruled 2026-10-27): `Prop`/`Type<U>` mark
  *formations* — the `::AsType`-side type formers (`List::AsType: Type<U>`,
  `Eq::AsProp: Prop`, `crates/dtt/src/eq.rs:26`); `InferProp`/`InferType` — with the
  `PropCheck`/`TypeCheck` exact-judgement sugar — judge *terms*, the `::AsTrait`
  side (`Eq::Refl: InferProp<Prop = AsProp<..>>`, `eq.rs:57`). A term slot never
  takes a formation-side marker: a `prop` member's ATB sort bound is
  **`+ InferProp`** (the F-T4-1 Type-side mirror: `+ InferType`, exact
  `+ InferType<Type = AsType<..>>` / `+ PropCheck<AsProp<..>>`). T8b
  (`tasks/T8b-prop-sort-bound-probe.md`) validates.

---

## Project Structure

Four crates in a Cargo workspace:

```
rust-as-theorem-prover/
├── Cargo.toml                # [workspace] members = ["crates/*"]
├── crates/
│   ├── dtt/                  # foundation — hand-written kernel, never emitted
│   ├── dtt-macros/           # the dtt! proc-macro crate (all macros, one crate)
│   ├── dtt-driver/           # the rustc_driver pass (later)
│   └── dtt-corpus/           # the corpus: use cases + teeth + negative suite
├── dtt_design.md · dtt_design_rework.md · some_thoughts.md · full_project.md · FINDINGS.md
└── tmp/                      # the probe archive (historical, read-only)
```

Dependency graph:

```
dtt  ←──  dtt-corpus  ──(uses)──  dtt-macros
                (builds on)         
dtt-driver ──(reads via rustc internals; shares the convention/ABI knowledge)── dtt-macros
```

- `dtt` has no dependencies. Pinned to the corpus-validated rustc (1.99.1 via
  `rust-toolchain.toml`; 1.91.1 before the 2026-10-26 migration) behavior.
- `dtt-macros` emits code *referencing* `dtt::…` paths but needs no hard dependency on it
  (it mints tokens, not values); `dtt` is a dev-dependency for its unit tests.
- `dtt-corpus` depends on both, and is both the user-facing library of validated definitions
  and the macro's acceptance suite.
- `dtt-driver` builds against `rustc_private` (unstable, version-locked internals — the Clippy/Miri
  situation) and depends on the same convention knowledge as the macro; when it arrives, a
  tiny shared `dtt-abi` crate is extracted from `dtt-macros`' convention module so both read
  one source of truth.

---

## `dtt`

The foundation crate: the kernel, hand-written, never macro-emitted.

```rust
// crates/dtt/src/
├── lib.rs                    # prelude re-exports (Univ, Type, Prop, InferType, TypeCheck, …)
├── univ/
│   ├── mod.rs                # Univ (sealed), L0/L1/L2, Type<W: Univ>, Prop,
│   │                         # InferUniv, InferType/TypeCheck, InferProp/PropCheck (+blankets),
│   │                         # TypeFamily { InU, OutU }, PropFamily { InU }  (no output ATB —
│   │                         #   the no-large-elimination guard), Assert
│   └── algebra.rs            # LSucc (L0→L1, L1→L2, NO L2 — the Girard cap),
│                             # LMax (6 cross rows + the reflexive blanket), seals,
│                             # Max/Succ aliases, OfTerm/OfType
└── eq.rs                      # the foundational zenum: Prop-tier Eq, Refl with the UIP
                              # implant (type Y = X), AsProp formation, the elim hook
```

Design invariants:

- **Minimal.** Everything else in the system is emitted against these names; nothing here
  exists that the emitter doesn't target.
- **The cap and the blanket are load-bearing** (p16): no `LSucc` for `L2`; the reflexive
  `LMax` row must exist or raw folds fail at abstract points (`U: LMax<U>` E0277).
- **Eq stays hand-written** per `dtt_design.md` ("foundational zenum"): its UIP implant and
  Prop-tier formation are kernel-level facts, not emissions. (If it ever becomes
  macro-emitted, it is a special-cased emission, not a general `zenum`.)

---

## `dtt-macros`

The `dtt!` proc-macro crate — structured as a compiler in three phases, with a type for
every syntax node and one top-level type per `dtt!` block.

### Phases

```
TokenStream ──parse──▶ syntax (surface AST) ──analyze──▶ plan (the emission IR)
             ──emit──▶ TokenStream (the convention modules)
```

### Module layout

```
crates/dtt-macros/src/
├── lib.rs                # THIN: #[proc_macro] dtt = parse → analyze → emit;
│                         # errors → compile_error! tokens. No other exports
│                         # (proc-macro crates cannot export ordinary items).
├── syntax/               # PHASE 1 — the surface AST: a type per syntax node
│   ├── mod.rs            #   DttBlock (the entire dtt! block), Node (the node enum)
│   ├── telescope.rs      #   Telescope, Bound, BoundRhs (Universe | Type | TypeCheck |
│   │                     #   AsTrait | EqSugar), PatBinding
│   ├── expr.rs           #   Expr (Ident | SelfPath | Qualified | Apply), Path, Coord,
│   │                     #   AsTraitRef, Level (L0 | L1 | L2 | LProp)
│   ├── zenum.rs          #   ZenumDef, Ctor
│   ├── zstruct.rs        #   ZstructDef, Member (TypeField | ConstField | FnMember | GatMember)
│   ├── decl_zfn.rs       #   DeclZfnDef, Codomain (AsTrait | EqSugar)
│   ├── zfn.rs            #   ZfnDef, ZfnBody, Match, Arm, CtorPattern
│   └── proof.rs          #   TheoremDef, ProofDef — reserved from day one (parsed, emitter later)
├── parse/                # PHASE 1b — TokenStream → syntax
│   ├── cursor.rs         #   Cursor over proc-macro2 tokens; spans captured per node
│   └── <per node kind>   #   textbook recursive descent, one fn per production
├── analyze/              # PHASE 2 — syntax → plan; THE EMISSION LAWS LIVE HERE
│   ├── telescope.rs      #   coord classification: (U: Univ | T: Type<W>) → coords/ATBs;
│   │                     #   everything else → record fields / GAT args
│   ├── level_fold.rs     #   the parse rules → the raw Max/Succ tree (NEVER normalized);
│   │                     #   bounds computed per surviving node (incl. the mixed two-bound form)
│   ├── match.rs          #   captures per match; recursive Self::Apply detection →
│   │                     #   IH_{Binding}; direct-form vs modified-args call classification
│   │                     #   → which recursion clauses are minted where (incl. the p16
│   │                     #   cascade: the bound on the Cons TMD impl)
│   └── checks.rs         #   E0091 hazards, ident clashes, unsupported-form diagnostics
├── plan/                 # the IR — one plan type per node kind; all decisions made here
├── emit/                 # PHASE 3 — plan → TokenStream (proc-macro2 + quote)
│   ├── shared.rs         #   the convention staples as fns: sealed mod, Gate, AsType +
│   │                     #   InferUniv, AsTrait + TypeCheck supertrait, Interface, Lambda
│   │                     #   blankets, the witness-in-record pieces (TypeMotive phantom,
│   │                     #   TypeFamily, TypeMotiveDomain, InputRec, arms, TMD impls)
│   ├── <per node kind>
│   └── spans.rs          #   every minted item carries the node's surface span — day one
├── convention.rs         # the ABI: every fixed name and module-shape constant + builders.
│                         # Emitters never inline a name; single source of truth (the future
│                         # dtt-abi extraction site)
└── diagnostics.rs        # Spanned<Error>, per-phase error kinds, to_compile_errors()
```

Principles:

- **The plan layer makes the emitter dumb.** All decisions (coords, folds, bounds, IH
  minting, mirrors) happen in `analyze`; `emit` is a pure `plan → TokenStream` function.
- **The convention is the contract.** `convention.rs` holds every fixed string
  (`formation`, `Compute`, `TypeMotiveDomain`, `Arm__`, …) — and encodes the emission laws
  as builders.
- **The level fold is syntactic.** Parse → dedup → tree; *rustc reduces it* (the user's
  rule — the macro has no idea that `OfType<List::AsType<U, T>>` is `U`, and must not).
- **`theorem`/`proof` are reserved**: parsed into `TheoremDef`/`ProofDef` from day one,
  rejected with a clean spanned "not yet implemented" until slice D.
- **Deps**: `proc-macro2`, `quote`; **not** `syn` — the grammar is ours.
- **All macros in one crate** — `dtt!` is the single entry point; node kinds are
  productions inside it.

### Surface grammar (sketch)

```
dtt_block  ::= "dtt!" "{" node* "}"
node       ::= zstruct | zenum | decl_zfn | zfn | theorem | proof
bound      ::= ident ":" ( "Universe" | "Type" "<" expr ">" | "TypeCheck" "<" expr ">"
                          | ident "::" "AsTrait" "<" as_args ">" | expr "=" expr )
telescope  ::= bound ("," bound)*
match      ::= "match" ident "as" ident "::" "AsTrait" "<" as_args ">" "{" arm* "}"
arm        ::= ctor_pattern "=>" ( expr | match | tactic ) ","
```

`zfn` restates its full telescope inline (the local-macro ruling): the decl is referenced
only by name → path, and the convention derives every shape the subscription needs.

---

## `dtt-driver`

The **diagnostics engine** of the system: a `rustc_driver` pass that reads the trait system
itself as a logic engine, infers the type-theoretic failure modes, and emits high-level,
actionable diagnostics — **before rustc rejects the program with its own errors about
traits/types the DSL hides**.

**The trait system is the logic engine; rustc's rejection is the enforcement backstop.**
Every DTT obligation lives as a real trait bound / GAT bound / impl on emitted items, so a
user who ignores or bypasses the driver still cannot compile an unproven program: plain
`cargo build` enforces the same clauses. The driver never replaces that check — it
enumerates the clause set, queries it, and explains it in type-theoretic terms.

### Where it sits (T10/T11-proven)

Inside the **normal build**, not a separate executable: `cargo build` / `cargo check` with
the driver as the `rustc` wrapper (`RUSTC_WORKSPACE_WRAPPER`-style; a `cargo-dtt` subcommand
may set it). Per crate:

```
parse ──▶ expand (dtt! emits) ──▶ resolve ──▶ [DRIVER at after_expansion] ──▶ analysis ──▶ after_analysis
                                        │            │                       (WF: E0046 · coherence: E0119
                                   E0603 fires      │ Continue on clean       · typeck: E0277/E0271)
                                   HERE (pre-       Stop on driver-found
                                   window)          failures
```

- `after_crate_root_parsing` — pre-expansion: the convention modules do not exist yet.
- **`after_expansion` — the driver's home**: HIR + resolution done, `TyCtxt` in hand,
  analysis not started. The driver sees the full clause set with **zero rejections emitted
  yet** (T10-proven: E0277/E0046/E0119/E0271 are all analysis-time; errors are buffered
  item-by-item and the abort is a later gate panic).
- `after_analysis` — never reached on erroring crates (T10/T11-proven): dead as a
  diagnostic site.
- E0603 (seal naming) fires inside **resolution** — before `after_expansion`; it cannot be
  pre-empted, only covered by the emitter-side wrapper.

**Ruling (2026-10-27):** the driver returns `Continue` on a clean pass (analysis runs
normally underneath), `Stop` when it found failures (its high-level diagnostics are then the
build's output). Consequently a driver-clean `cargo build` proceeds to full analysis and
`after_analysis` fires as normal — and any rustc error surviving a driver-clean pass is
either **(1) an error outside the eDSL surface** (plain Rust — rustc's diagnostic is correct
and passes through untouched) or **(2) a mismatch between the obligations our framework sets
up and the obligations rustc derives** — case (2) is an emitter/driver bug (ours), reported to
FINDINGS, never blessed.

### The pipeline

1. **Enumerate** the clause set from `TyCtxt`: the foundation vocabulary (`Type`, `Prop`,
   `TypeFamily`, `PropFamily`, the Motive traits, `TypeCheck`/`InferType`, `Univ`/`LMax`/
   `LSucc`, `Eq`) → by supertrait closure every derived trait in the crate (every
   convention shape — Gate, AsTrait, Intro, TypeFamily, TypeMotiveDomain, CapMotive…) →
   every impl → every obligation (`predicates_of`: ATB bounds, where-clauses, GAT value
   bounds).
2. **Classify** via the convention (`convention.rs`): which trait plays which role (domain
   / motive / arm handler / Interface / TMD…), which impl is which surface node, which spans
   point into the `dtt!` text (the macro's span discipline stamps them).
3. **Build the data structures** — the obligation graph: points, intro rules, obligations
   with spans, ctor telescopes (`generics_of`/`predicates_of` per ctor DefId — the source
   of "the missing case's pattern, with its generic args").
4. **Query** the solver — pure verdict APIs (`evaluate_obligation`; dummy causes;
   proof trees for the "why") — **answered by the same solver configuration that decides
   the user's final plain-build acceptance** (the default mix; no forcing — forcing was
   observed live to turn E0271 into E0277, which would break driver-green ⇒ cargo-green
   prediction; see `DIAGNOSTICS.md`).
5. **Infer the failure mode** over our graph — non-exhaustive match / rogue membership /
   cap violation / determinism conflict / level monomorphism / missing ATB / … — never
   parsed out of rustc's strings. The mode↔code correspondence is tracked by humans in
   `DIAGNOSTICS.md` (rows = failure modes, columns = rustc versions).
6. **Emit high-level diagnostics** in type-theorist language, at the `dtt!` surface spans,
   actionable — *the missing arm with its telescope; the unprovable level; the rogue ctor* —
   so a type theorist needs no Rust expertise to act on them. Optional trailing note:
   `note: rustc would reject this on E00XX at <emitted item hidden by the DSL>`.

### The emitter wrapper (demoted)

`Callbacks::psess_created` installs a wrapping `Emitter` (T10-proven shape — records and
delegates, never drops). In this architecture it is **noise management**, not the primary
diagnostic channel: (a) it covers resolution-time rejections (E0603) that pre-date the
driver window; (b) during a driver `Stop` run it demotes rustc's raw analysis errors at
already-diagnosed sites to compact notes, so the user sees one story. Acceptance is rustc's
alone; the wrapper never adds or drops a rejection.

### Constraints

`rustc_private` (unstable, version-locked — pinned to 1.99.1 via `rust-toolchain.toml` with
the `rustc-dev` + `rust-src` components); a post-expansion, pre-analysis pass (MIR is
irrelevant — pure type-level); the productized crate lands in `crates/dtt-driver` behind a
non-default feature so plain `cargo build` stays green where `rustc-dev` is absent; the
convention knowledge stays in `dtt-macros/src/convention.rs` until the `dtt-abi` extraction
is warranted.

### Proven (T10/T11, machine-checked)

Hook order `config → psess_created → after_crate_root_parsing → after_expansion →
[analysis] → after_analysis` (last only on success); E0603 at the wrapper **before**
`after_expansion` fires; errors buffered with the abort at the gate; pure verdict queries
(zero diagnostics emitted, exit parity); solver-mode flip readable and coherence-safe
(E0119 emitted by next-solver coherence under the forced config); driver-rendered stderr
byte-identical to plain rustc; the 1.91.1→1.99.1 API deltas recorded in
`tmp/driver-explore/PROTO.md`. Canon: `tmp/driver-explore/` (`EXPLORE.md`, `PROTO.md`,
`runs/`) and `DIAGNOSTICS.md`.

### Deferred (2026-10-27 ruling)

LSP-like applet / proof-state panel — postponed: foundation first (traits/types behaving,
macro stabilization, high-level diagnostics + the shell loop). The acceptance north star:
an agent can be tasked to translate Lean4 theorems into the eDSL, run the loop, and receive
exactly which case is missing (with its telescope) / which obligation is not discharged —
actionable feedback, no Rust expertise required.

---

## `dtt-corpus`

The corpus crate: the use cases, the teeth, and the negative suite — the iteration engine
for the macro ("throw use cases at it").

```rust
// crates/dtt-corpus/src/
├── lib.rs        # the validated definitions as dtt! use cases:
│                 #   zstruct Schema · zenum List, Nat · decl zfn ListBinOp ·
│                 #   zfn Concat · theorem/proof (later)
├── teeth/        # compile-time assertions (the Assert pattern): β-normalization checks,
│                 # passability checks, recursion-clause discharge — as `const _:` items
└── tests/
    └── ui/       # trybuild: the negative suite — every err-*.txt capture from the probes
                  # becomes a fixture (E0277 closure, E0046 exhaustiveness, E0119 coherence,
                  # the cap, spelling-1, missing-arm, rogue-TMD, …)
```

The iteration loop: **use case → emit → compile → run teeth → fix.** The design
canon (`dtt_design.md`, `dtt_design_rework.md`, `FINDINGS.md`) is the reference —
the macro's emissions must match it, so no design derivation ever re-enters the
loop. (The historical golden-vs-probe comparison layer was removed 2026-10-28 —
see §Roadmap.)

---

## Roadmap

> Delegated task specs live in `tasks/` (`tasks/README.md` is the index with the protocol
> and dependency graph; T1–T9 are self-contained dispatch documents).

### Scaffold

- [x] Workspace `Cargo.toml` + the four crate skeletons *(T1)*
- [x] `dtt` populated from `tmp/probe-16/base.rs` (the idempotent kernel) + the Eq module *(T1)*
- [x] `dtt-macros` module skeleton: `syntax/`, `parse/`, `analyze/`, `plan/`, `emit/`,
      `convention.rs`, `diagnostics.rs` *(T2)*
- [x] `dtt!` block parse-only: `DttBlock`, `Node`; spanned "not yet emitted" errors for all kinds *(T2)*
- [x] Span discipline: every minted item carries its node's surface span *(T2+, `emit/spans.rs`)*
- [x] `convention.rs` first pass: the fixed-name constants + module-shape builders *(T2;
      every constant grep-verified against a probe artifact)*
- [x] Toolchain migration 1.91.1 → **1.99.1** + `rust-toolchain.toml` pin *(T11)*

### `zstruct` emitter (first slice — most verbatim emission)

- [x] Syntax: `ZstructDef`, `Member` types + parser productions *(T3)*
- [x] Analysis: telescope → coords/members; level extraction *(T3)*
- [x] Emitter: `formation` (Gate/sealed/AsType/AsTrait), `intro` (`Interface` + `Data<I>` +
      Seal/Gate implants + InferType blanket + AsTrait blanket), `elim` (TypeFamily hook),
      projections at mod root — verbatim per p10 (no extra bounds) *(T3)*
- [x] Corpus: `Schema` use case; index-recoverability tooth (`Data<MySchema>: TypeCheck<AsType<..>>`) *(T3)*
- [x] Golden test vs `tmp/probe-10/pos.rs` *(T3; +T3b pinned substitution)*
- [x] **Coord aliases mint uniformly** (2026-10-26 author ruling; `role_alias` deleted,
      golden substitution pinned, `dtt_design.md` template line + FINDINGS amendment) *(T3b)*

### `zenum` emitter

- [x] Syntax: `ZenumDef`, `Ctor` + parser productions *(T4)*
- [x] Emitter: formation (seal at domain root), intro (per-ctor Seal/Gate/Intro implants +
      InferType), elim (`{Type,Prop}Family` hooks + `{Type,Prop}Motive` per the rework +
      the p13 fixes: double projection, coords as trait params) *(T4)*
- [x] InferType policy encoded *(T4 + **F-T4-1**: the domain-wide blanket is E0210
      orphan-blocked in user crates — per-ctor implants everywhere + explicit judgement
      bounds at abstract points; canon amendment ratified 2026-10-26)*
- [x] Corpus: `List`, `Nat` *(T4)*
- [x] trybuild negatives: rogue `AsTrait` impl (E0277 + sealed-trait note), seal naming (E0603),
      missing motive arm (E0046) *(T4)*
- [x] Golden test vs the probe-07 baseline *(T4, pinned E0210 substitution)* — **removed
      2026-10-28** (author ruling: no test modules in the macro crate; the baseline
      artifact deleted with it)

### `decl zfn` + `zfn` emitters

- [x] `decl zfn` syntax + emitter: `Domain` record, the raw `InU` fold (syntactic only),
      `AsType<U, T>: Type<InU<U, T>>`, `AsTrait` (`U`/`T`/`M` ATBs + `Compute`), the phantom
      `TypeMotive`, the decl `TypeFamily`, `TypeMotiveDomain` (**with `+ Sized`** — law 19),
      `Interface`, `Lambda` + blankets, `Apply` alias — per p16 (zero `LSucc` where-clauses) *(T5)*
- [x] `zfn` syntax + emitter: restated telescope; the match → `CapMotive` (the E0046
      exhaustiveness witness, GAT values = the arms), arms as ctor-keyed decl-family impls +
      domain-hook impls, ctor-keyed TMD impls (mirroring the motive), the recursion clause
      **plus the p16 cascade bound on the Cons TMD impl**, `Body`/`M`/`Fn`/`Apply` via `InputRec` *(T6)*
- [x] Corpus: `decl zfn ListBinOp` + `zfn Concat` end-to-end; β teeth through the recursion
      clause; passability teeth (concrete + abstract-F) *(T5/T6)*
- [x] trybuild negatives: missing arm (E0046), rogue TMD (E0119), spelling-1 (E0277) *(T6)*
- [x] Golden test vs `tmp/probe-16/pos.rs` *(T5/T6; where-clause string pins)*

### `theorem` / `proof`

- [ ] Prop-tier subscription probe: the p16 witness-in-record pattern at Prop
      (`PropFamily` shape, no output ATB, `AsProp`) — **T8, user-called; the gate for T9**
- [x] Syntax: `TheoremDef` (statement — the `A = B` sugar → `Eq::AsTrait<...>`),
      `ProofDef` (proof body) *(T7: parse + desugar, emission deferred)*
- [ ] Emitter: `Forall` formation (the `AsProp`/`PropFamily` image of `decl zfn`) + proof
      bodies: `match` → Prop-tier motive, `Eq::Refl` arm values, `Eq::congr!` (the
      delegation regime), `by`-appeals (`Apply` of another theorem) — **T9, gated on T8**
- [ ] Prop-tier `zstruct` emitter (scope broadened 2026-10-27): the `prop` member marker →
      `+ Prop` sort bound on the ATB, `intro::Data` → `intro::Exists`, per-tier projection
      filter (Prop mints `prop`-marked only), family hooks per the tiering law — **T9;
      golden = T8**
- [ ] Corpus: `ConcatNil` (induction + congr step) — the flagship proof *(T9)*
- [ ] trybuild: no-large-elimination guard negatives (p11) *(T9)*

### Iterative language features (use-case driven)

- [ ] Nested matches: the `match_{Var}` module tree (fresh `Capture` per match; outer
      pattern bindings enter the inner capture; module-valued outer arms + inner-membership
      where-clauses)
- [ ] Recursive calls with modified args: per-call-site recursion clauses keyed by the
      call's coordinates (direct-form calls → motive IH GAT param)
- [ ] `zfn` tactics beyond match (`congr!` as a body form)
- [ ] TODO 9 (ToSchema arms), TODO 10 (nested `congr!` naming) from the original ledger
- [ ] `Eq` macro family: `Eq::{refl,symm,trans,ap,transport}!(...)` + Eq's subsingleton
      large-elim exception (= `transport`, `Eq.rec` at a Type-valued motive; Lean 4's
      recursor shape is the hint) — TODO (author 2026-10-27), own design pass

### `dtt-driver` (the diagnostics engine — §`dtt-driver` for the architecture)

- [x] `rustc_driver` skeleton, pinned to the corpus rustc — **prototype proven** *(T10/T11:
      `tmp/driver-explore/proto/`; hook order, the E0603 pre-window, buffered errors, pure
      verdict queries — all proven, re-proven on 1.99.1; `PROTO.md §0`)*
- [ ] **Driver-A — productize**: `crates/dtt-driver` behind a non-default `driver` feature
      (plain `cargo build` stays green without `rustc-dev`); the emitter replica (~25 lines
      on 1.99.1); README recipe; the recognition walk becomes the **ConventionMap** (span →
      surface node, ctor telescopes via `generics_of`/`predicates_of`)
- [ ] **Driver-B — the diagnostics engine**: enumerate the clause set from `TyCtxt` →
      classify via `convention.rs` → the obligation graph → pure solver queries (same
      solver as final acceptance — drop the prototype's forcing) → infer the failure mode →
      high-level diagnostics at `dtt!` spans, actionable (missing arm **with telescope**,
      optional `note: rustc would reject this on E00XX`); `DIAGNOSTICS.md` is the acceptance
      spec, its unmeasured cells filled by fixtures
- [ ] **Driver-C — cargo integration**: the shell loop (`RUSTC_WORKSPACE_WRAPPER`-style /
      `cargo-dtt check`), **Continue on clean / Stop on failures** (2026-10-27 ruling) —
      driver-clean `cargo build` proceeds to full analysis; surviving rustc errors are
      non-DSL errors or our bug
- [ ] Convention-consistency checks (motive↔TMD mirror, fold grammar, bound re-spelling)
- [ ] Fix suggestions (`span_suggestion` — the missing arm + its telescope,
      rustfix-compatible)
- [ ] `dtt-abi` extraction (shared convention crate for macro + driver)

### Housekeeping

- [ ] Fold FINDINGS' rulings into a v3 delta against `dtt_design_rework.md`
- [x] Decide the fate of the Pi's own `elim`/`conv` (§7d) under the phantom-key ruling —
      **resolved by §7e/T5**: the `zfn` subscription's match carries the elimination; the
      decl emits no `elim`/`conv` of its own
- [ ] Keep `tmp/` read-only as the artifact archive; corpus tests supersede it per slice
      (the golden `include_str!`s still bind the build to `tmp/` — fixtures move into the
      crates before any publish; see the crates.io notes in FINDINGS/chat 2026-10-26)
- [ ] Kill the `Lambda`-blanket bounds defect (T5-latent): multi-universe telescopes emit
      E0412 — refuse at analysis until probed, or re-spell per law 3
- [ ] `type_alias_bounds` allow → move onto the minted alias (D3; travels with the emission)
- [ ] Kernel crate name for crates.io (`dtt` is taken) + LICENSE + fixtures-in-crate
