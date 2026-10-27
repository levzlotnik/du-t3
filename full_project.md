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
  p16 resolution: per-point eliminator membership rides the *input record* as an ATB bound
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
- `dtt-driver` rides `rustc_private` (unstable, version-locked internals — the Clippy/Miri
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
│   │                     #   rides computed per surviving node (incl. the mixed two-ride form)
│   ├── match.rs          #   captures per match; recursive Self::Apply detection →
│   │                     #   IH_{Binding}; direct-form vs modified-args call classification
│   │                     #   → which recursion clauses are minted where (incl. the p16
│   │                     #   cascade: the ride on the Cons TMD impl)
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

- **The plan layer makes the emitter dumb.** All decisions (coords, folds, rides, IH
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

A `rustc_driver` pass — a Clippy-shaped run over the crate, reading `TyCtxt` and querying
**the same trait solver** rustc uses.

**It is never a second kernel.** It reads solver verdicts (`evaluate_obligation` / the new
solver's structured failure explanations); it never alters acceptance. Everything rustc
*can* enforce stays rustc-enforced — the error modes are the enforcement, and they compose
for downstream users for free.

What it buys:

1. **DTT-framed diagnostics at surface spans.** The macro's span discipline maps each
   emitted item to its surface node; the driver reports "Girard cap: Pi declared at U = L2"
   instead of a raw E0277 forty lines deep in generated code. The err-*.txt corpus
   (p01–p16) — every capture already attributed in FINDINGS — *is* the specification and
   test corpus of this translation.
2. **Convention-consistency checks rustc cannot express.** Motive↔TMD mirroring; emitted
   folds vs the declared telescope grammar; recursion-clause re-spelling; ride presence on
   every abstract Max/Succ-user site.
3. **Fix suggestions naming the emission laws** — convention-aware `where`-clause and impl
   suggestions.

The governing invariant: after the driver pass, any residual rustc error in emitted code is
either a driver-detectable user error (re-reported, better) or an emitter bug (ours, "please
file"). rustc's diagnostics become the internal assertion layer.

Constraints: `rustc_private` (unstable, version-locked — pinned to the corpus-validated
rustc); a post-expansion type-checking-time pass (MIR is irrelevant; we are pure
type-level); depends on the shared convention knowledge (the `dtt-abi` extraction).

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

The iteration loop: **use case → emit → golden-compare against the probe artifact → compile
→ run teeth → fix.** The hand-written probes are the reference implementations
(`tmp/probe-07/pos.rs` for zenum, `tmp/probe-10/pos.rs` for zstruct, `tmp/probe-16/pos.rs`
for decl zfn + zfn) — the macro's emissions must be structurally identical, so no design
derivation ever re-enters the loop.

---

## Roadmap

> Delegated task specs live in `tasks/` (`tasks/README.md` is the index with the protocol
> and dependency graph; T1–T9 are self-contained dispatch documents).

### Scaffold

- [ ] Workspace `Cargo.toml` + the four crate skeletons
- [ ] `dtt` populated from `tmp/probe-16/base.rs` (the idempotent kernel) + the Eq module
- [ ] `dtt-macros` module skeleton: `syntax/`, `parse/`, `analyze/`, `plan/`, `emit/`,
      `convention.rs`, `diagnostics.rs`
- [ ] `dtt!` block parse-only: `DttBlock`, `Node`; spanned "not yet emitted" errors for all kinds
- [ ] Span discipline: every minted item carries its node's surface span
- [ ] `convention.rs` first pass: the fixed-name constants + module-shape builders

### `zstruct` emitter (first slice — most verbatim emission)

- [ ] Syntax: `ZstructDef`, `Member` types + parser productions
- [ ] Analysis: telescope → coords/members; level extraction
- [ ] Emitter: `formation` (Gate/sealed/AsType/AsTrait), `intro` (`Interface` + `Data<I>` +
      Seal/Gate implants + InferType blanket + AsTrait blanket), `elim` (TypeFamily hook),
      projections at mod root — verbatim per p10 (no rides)
- [ ] Corpus: `Schema` use case; index-recoverability tooth (`Data<MySchema>: TypeCheck<AsType<..>>`)
- [ ] Golden test vs `tmp/probe-10/pos.rs`

### `zenum` emitter

- [ ] Syntax: `ZenumDef`, `Ctor` + parser productions
- [ ] Emitter: `formation` (seal at domain root, `Gate`, `AsTrait` w/ coords, `AsType` +
      `Type<W>` + `InferUniv`), `intro` (per-ctor Seal/Gate/Intro implants + InferType,
      promotion blanket + its ride), `elim` (`{Type,Prop}Family` hooks + `{Type,Prop}Motive`
      per the rework + the p13 fixes: double projection, coords as trait params)
- [ ] InferType policy encoded: one domain-wide promotion blanket max (E0119)
- [ ] Corpus: `List`, `Nat`; the List InferType blanket
- [ ] trybuild negatives: rogue `AsTrait` impl (E0277 + sealed-trait note), seal naming (E0603)
- [ ] Golden test vs `tmp/probe-07/pos.rs`

### `decl zfn` + `zfn` emitters

- [ ] `decl zfn` syntax + emitter: `Domain` record, the raw `InU` fold (syntactic only),
      `AsType<U, T>: Type<InU<U, T>>`, `AsTrait` (`U`/`T`/`M` ATBs + `Compute`), the phantom
      `TypeMotive`, the decl `TypeFamily`, `TypeMotiveDomain` (**with `+ Sized`** — law 19),
      `Interface`, `Lambda` + blankets, `Apply` alias — per p16 (zero `LSucc` rides)
- [ ] `zfn` syntax + emitter: restated telescope; the match → `CapMotive` (the E0046
      exhaustiveness witness, GAT values = the arms), arms as ctor-keyed decl-family impls +
      domain-hook impls, ctor-keyed TMD impls (mirroring the motive), the recursion clause
      **plus the p16 cascade ride on the Cons TMD impl**, `Body`/`M`/`Fn`/`Apply` via `InputRec`
- [ ] Corpus: `decl zfn ListBinOp` + `zfn Concat` end-to-end; β teeth through the recursion
      clause; passability teeth (concrete + abstract-F)
- [ ] trybuild negatives: missing arm (E0046), rogue TMD (E0119), spelling-1 (E0277)
- [ ] Golden test vs `tmp/probe-16/pos.rs`

### `theorem` / `proof`

- [ ] Prop-tier subscription probe: the p16 witness-in-record pattern at Prop
      (`PropFamily` shape, no output ATB, `AsProp`) — *pending; probe when called*
- [ ] Syntax: `TheoremDef` (statement — the `A = B` sugar → `Eq::AsTrait<...>`),
      `ProofDef` (proof body)
- [ ] Emitter: `Forall` formation (the `AsProp`/`PropFamily` image of `decl zfn`) + proof
      bodies: `match` → Prop-tier motive, `Eq::Refl` arm values, `Eq::congr!` (the
      delegation regime), `by`-appeals (`Apply` of another theorem)
- [ ] Corpus: `AppendNil` (induction + congr step) — the flagship proof
- [ ] trybuild: no-large-elimination guard negatives (p11)

### Iterative language features (use-case driven)

- [ ] Nested matches: the `match_{Var}` module tree (fresh `Capture` per match; outer
      pattern bindings enter the inner capture; module-valued outer arms + inner-membership
      where-clauses)
- [ ] Recursive calls with modified args: per-call-site recursion clauses keyed by the
      call's coordinates (direct-form calls → motive IH GAT param)
- [ ] `zfn` tactics beyond match (`congr!` as a body form)
- [ ] TODO 9 (ToSchema arms), TODO 10 (nested `congr!` naming) from the original ledger

### `dtt-driver`

- [ ] `rustc_driver` skeleton, pinned to the corpus rustc version
- [ ] Convention recognition pass: walk the emitted modules from `TyCtxt`
- [ ] Obligation-query layer: `evaluate_obligation` / new-solver failure explanations
- [ ] DTT-framed diagnostics: the err-corpus attribution table as the classifier
- [ ] Convention-consistency checks (motive↔TMD mirror, fold grammar, ride re-spelling)
- [ ] Fix suggestions naming the emission laws
- [ ] `dtt-abi` extraction (shared convention crate for macro + driver)

### Housekeeping

- [ ] Fold FINDINGS' rulings into a v3 delta against `dtt_design_rework.md`
- [ ] Decide the fate of the Pi's own `elim`/`conv` (§7d) under the phantom-key ruling
- [ ] Keep `tmp/` read-only as the artifact archive; corpus tests supersede it per slice
