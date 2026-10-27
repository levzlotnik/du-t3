# T3 — The `zstruct` slice (first emitter)

**Depends on:** T2. **Writes:** `crates/dtt-macros/src/{syntax/zstruct.rs (extend),
parse/zstruct.rs, analyze/telescope.rs, plan/zstruct.rs, emit/zstruct.rs,
emit/shared.rs (first pieces), emit/spans.rs}`; `crates/dtt-corpus/` (Schema use case).

## Canon (read first)

- `full_project.md` §`dtt-macros` (the phase discipline: plan makes emit dumb).
- `tmp/probe-10/pos.rs` — **the golden**: the validated zstruct emission (Schema, with
  Data implants, InferType blanket, const forwarding, GAT transport, ?Sized negatives).
- `dtt_design_rework.md` §zstruct — the emission template.
- `FINDINGS.md` §5 (zstruct rulings) and §9 laws 1, 4, 5, 7.

## Spec

### Surface

Parse `zstruct {Name}<{telescope}>: Type<{level}> { members }` where members are
`type F: Bound;` / `type G<{gat_args}>: Bound<Self-mentions>;` / `const C: TypeOfConst;` /
`fn f(...) -> ...;` (per `dtt_design.md` zstruct BNF). Worked surface fixture — the Schema
from `dtt_design.md`.

### Analysis (`analyze/telescope.rs` + `plan/zstruct.rs`)

- Classify the telescope into **coords** (the AsType params / AsTrait ATBs) vs
  **bounds** (carried into AsTrait/Interface ATB bounds).
- Extract the declared `Type<{level}>`.
- The plan type decides the entire emission: module tree, every item name, every bound,
  every ATB — `emit` must be a pure function `plan -> TokenStream`.

### Emission (`emit/zstruct.rs` + `emit/shared.rs`)

Port the probe-10 emission **verbatim in shape** (it compiled with zero extra bounds):

- `formation`: `sealed` mod (at the domain root — law 1), `Gate`, `AsType<{coords}>` +
  `Type<{level}>`, `AsTrait: Gate + TypeCheck<AsType<{Self coords}>>` carrying the member
  ATBs/consts/fns/GATs.
- `intro`: `Interface` (the downstream impl target — ATB set mirroring AsTrait),
  `Data<I: Interface>` with **Seal + Gate implants**, `Data`'s own `InferType` blanket
  (`Univ = <level>; Type = AsType<I::coords>`), the `AsTrait` blanket (projections =
  forwarding to `Interface`), the inherent `impl Data<I>` forwarders (consts, fns).
- `elim`: `TypeFamily<P: AsTrait>` hook (`InU = <level>`).
- Mod-root projection aliases (`pub type Field<D> = <D as AsTrait>::Field;` etc.).
- **p10 laws to encode**: GAT bounds must be ATB **mentions** (`RetType<Self::V>`), never
  bare `Self`; **no `?Sized`** anywhere (drop it from the surface bound if present);
  consts typed by `Self` ATBs forwarded in both the blanket and an inherent impl.
- Spans: every emitted item carries the surface node's span (`emit/spans.rs`).

### Corpus

`crates/dtt-corpus`: the Schema use case + the probe-10 fixture deps (the minimal
support traits `Entity`, `Sense`, etc., ported from probe-10), plus the
**index-recoverability tooth**:
`Schema::Data<MySchema>: TypeCheck<Schema::AsType<{coords}>>` as a `const _:` assertion.

### Golden check

Structural comparison against `tmp/probe-10/pos.rs`'s emission: the emitted TokenStream,
pretty-printed, must contain the **same item inventory** — every module, trait, struct,
impl head, ATB, and alias name, in the same nesting. NOT byte-equality (spans and
formatting differ). Implement as a unit test: emit for the Schema surface, walk both
inventories, assert set equality.

## Acceptance

- `cargo build` + `cargo test` green at the workspace root.
- The corpus Schema compiles; the index-recoverability tooth passes.
- The golden structural test passes.
- `tmp/` untouched; no files outside the Writes list.

## Report

Emitted-item inventory vs probe-10 (a diff-style table); the analysis decisions encoded;
deviations from the p10 shape (there should be none structural).
