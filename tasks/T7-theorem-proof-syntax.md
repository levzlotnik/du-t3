# T7 — `theorem`/`proof` syntax (parse + desugar; emission deferred)

**Depends on:** T6 (parallelizable with T8). **Writes:**
`crates/dtt-macros/src/{syntax/proof.rs (extend), parse/proof.rs, analyze/statement.rs}`
(+ plan/emit stubs untouched).

## Canon (read first)

- `full_project.md` §Background (the theorem/proof distinction) and §Roadmap.
- `dtt_design.md` — the `A = B` sugar rule (ret_type desugar) and the congr! BNF.
- `FINDINGS.md` §3 (the delegation regime — what `congr!` lowers to), §2 Eq rulings.
- `dtt_design_rework.md` — the `Forall` note (AsProp/PropFamily image of Pi).

## Spec

### Surface

```
theorem {Name}<{telescope}>: {statement};                 // statement: AsTrait path | Expr = Expr
proof {Name} { {proof body} };                            // body: match | witness | congr! | by-appeal
```

Proof body forms to parse (analysis defers all emission):
- a `match` (induction — same productions as zfn's),
- a direct witness expression (`Eq::Refl<..>`, ctor applications),
- `Eq::congr!(H: A = B, Z => F<.., Z>: T)` — the delegation tactic,
- `by {Theorem}<{args}>` — an appeal.

### Desugar (`analyze/statement.rs`)

The `A = B` statement sugar → `Eq::AsTrait` coordinates, per `dtt_design.md`:
- `U = OfTerm<A>` (the level of the equated terms' type),
- `T = TypeOf<A>` (`<A as InferType>::Type`),
- `X = A`, `Y = B`.
A statement that is already an `AsTrait` path passes through. The desugared form lands
in the plan layer (typed), so T9's emitter consumes it directly.

### Emission

None — `theorem`/`proof` nodes continue to produce the spanned "not yet emitted" error
(T8's probe + T9's emitters own the rest). The ONLY deliverable is pinned grammar +
desugar.

### Unit tests

- Round-trip: the AppendNil surface (from `full_project.md` §Background) parses into
  `TheoremDef`/`ProofDef` with the right shapes.
- The desugar on a worked example: `Concat::Apply<U, T, L, Nil<U, T>> = L` produces
  exactly the four coordinates above.
- Malformed statement/congr! error with spans.

## Acceptance

`cargo build`/`cargo test` green; the three unit-test groups pass; `dtt!` with a theorem
still compiles to the clean not-yet error; `tmp/` untouched.

## Report

The grammar as pinned (a BNF block); the desugar coordinate table; test coverage; deviations.
