# Typed-Hole Driven Development (`?name`)

Writing dependent type-level functions — especially recursive functions over multi-index GADTs (`TVec`, `TFin`, `Coord`, `TensorLayout`) — is dramatically easier when you let the compiler tell you **what obligation each subexpression must satisfy** and **which bindings, constructors, or functions fit**.

In `du-t3`, **named typed holes (`?name`)** are first-class expressions understood by both `du_t3::program!` and `cargo-du-t3`.

---

## 1. Where Named Typed Holes Work & Naming Rules

You can place `?name` in **all 7 type-level expression sites** inside any `zfn`:

| # | Hole Site (`site.kind`) | Example |
|---|---|---|
| 1 | **`zfn_body`** | `zfn Todo<N: TNat::Value>: TNat::Value { ?body }` |
| 2 | **`match_arm`** | `TNat::Zero => ?base,` |
| 3 | **`match_scrutinee`** | `match ?scrut as TBool::Value { ... }` |
| 4 | **`let_rhs`** | `let First: TNat::Value = ?first;` |
| 5 | **`block_tail`** | `{ let First: TNat::Value = TNat::Zero; ?tail }` |
| 6 | **`struct_field`** | `TPair::Value<TNat::AsType, TNat::AsType> { type Fst = ?fst; type Snd = TNat::Zero; }` |
| 7 | **`struct_type_arg`** | `TPair::Value<?t, TNat::AsType> { ... }` |

And holes work **nested inside constructor or function arguments** too (`TNat::Succ<?inner>`, `TNat::Add<?lhs, B>`, `TVec::VCons<T, ?head, ?tail>`), where `du-t3-driver` walks obligations backwards through the surrounding expression!

### Naming Rules (Enforced at Macro-Expansion Time)

1. **Always name your hole (`?name`)** — anonymous `?` is rejected immediately:
   ```rust,does_not_compile
   zfn Bad<N: TNat::Value>: TNat::Value { ? }
   ```
   ```text
   error: du_t3::program!: anonymous '?' holes are not supported; name the hole as '?name'
   ```
2. **Never use a Rust keyword** (`?type`, `?match`, `?fn`, `?self`, `?in`, …) — rejected immediately:
   ```rust,does_not_compile
   zfn Bad<N: TNat::Value>: TNat::Value { ?type }
   ```
   ```text
   error: du_t3::program!: hole name '?type' is a Rust keyword and cannot be used as a hole name
   ```
3. **Unique per `zfn`, reusable across `zfn`s** — within a single `zfn`, every hole name must be distinct (`?x` and `?r#x` normalize to the same name and collide). Across separate `zfn`s, `?base` or `?rhs` may be reused freely — holes are keyed globally as `FnName::hole_name`.
4. **Soundness in plain `rustc`**: even without `cargo-du-t3`, a file containing `?name` can **never** accidentally compile to a binary. The lowered `Hole<In, Enclosing>` struct implements only `Dtt::Expr` (carrying `Dtt::ExprKind::Hole<AsTerm, Enclosing>`) — deliberately no `HasEval` — so plain `rustc` rejects it with:
   ```text
   error[E0277]: `<expr>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
   = note: if `<expr>` is a named typed hole (`?name`), the program is unfinished:
           inspect it with `cargo du-t3 list-holes` and refine it with `cargo du-t3 fill-holes --fill <name>=<expr>`
   ```

---

## 2. Anatomy of a Hole Report (`HoleInfoView`)

`cargo du-t3 list-holes` paginates a compact hole index; `cargo du-t3 inspect-hole <hole>` deep-dives one hole. `--json` on `inspect-hole` returns structured sections:

- **`name` / `owner` / `span`**: the hole name, the owning `zfn`, and the exact source span.
- **`site`**: the structural role (`match_arm`, `zfn_body`, `let_rhs`, …) and the pretty-printed enclosing expression (for example `du_t3::std::TNat::Add<?lhs, B>`). Compute-block sites render their enclosing expression as the evaluation projection, e.g. `<?first as du_t3::HasEval>::__NF`.
- **`context`**: every ambient binding in scope (in declaration order) with its **maximal bounds** — redundant supertraits like `Expr`/`Term` are collapsed via `rustc`'s own trait solver, and internal compiler captures (`IH_*` inductive hypotheses, `_pi_motive` motives, and course-of-values `below` parameters) are filtered out so you only ever see *your* bindings. Match-arm and compute-block parameters appear in the **Canonical color** they are actually matched/evaluated in (`B: du_t3::std::TNat::Canonical`), and `let` bindings contribute their declared type (or a bare name when unbounded).
- **`goal.direct`**: the maximal trait and ATB index obligations directly required on `?name` (for example `["du_t3::std::TVec::Value<T, N = K>"]`).
- **`goal.indirect`**: any residual cross-argument obligations on the enclosing expression — `Callee<..., ?hole, ...>: NormalForm` clauses and `IsDefEq` preconditions (for example `["du_t3::std::TNat::Add<?lhs, B>: NormalForm"]`).
- **`suggestions`**: solver-validated candidates in three categories:
  - **`in_scope`**: local variables whose bounds satisfy every direct obligation.
  - **`constructors`**: GADT-filtered constructor templates (for example `TVec::VNil` is automatically excluded when `goal.direct` demands `N = TNat::Succ<K>`!), with fresh `?param` placeholders for their type arguments (`TVec::VCons<?t, ?head, ?tail>`).
  - **`functions`**: callable `zfn` templates whose return bound satisfies `goal.direct` (`TNat::Add<?self, ?m>`, `Step<?a, ?b>`, …).
- **`matchable_bindings`**: for each in-scope `zenum` binding, a paste-ready `match` skeleton plus the binding's domain and scrutinee ascription, so agents can split on a local GADT immediately.

---

## 3. Worked Session 1 — Step-by-Step Progressive Refinement

Suppose we are implementing a recursive function `Step` over `TNat` and leave two named holes (`?base` and `?lhs`):

```rust,typed_hole
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add as _;

    zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::Value> => TNat::Add<?lhs, B>,
        }
    }
}
```

### Step 1: Check the Crate (`cargo du-t3 check`)

Every hole is reported at its exact span with its goal, the in-scope bindings, and a paste-ready help line:

```text
error: [dtt] typed hole `?base` in `Step` expects `du_t3::std::TNat::Value`
  --> src/lib.rs:11:27
   |
11 |             TNat::Zero => ?base,
   |                           ^^^^^
   |
   = note: in scope: `B: du_t3::std::TNat::Canonical`
   = note: matching in scope: B
   = help: replace `?base` with a DTT term satisfying `du_t3::std::TNat::Value`

error: [dtt] typed hole `?lhs` in `Step` expects `du_t3::std::TNat::Value`
  --> src/lib.rs:12:53
   |
12 |             TNat::Succ<P: TNat::Value> => TNat::Add<?lhs, B>,
   |                                                     ^^^^
   |
   = note: additional obligation: `du_t3::std::TNat::Add<?lhs, B>: NormalForm`
   = note: in scope: `B: du_t3::std::TNat::Canonical`
   = note: in scope: `P: du_t3::std::TNat::Canonical`
   = note: matching in scope: B, P
   = help: replace `?lhs` with a DTT term satisfying `du_t3::std::TNat::Value`

error: aborting due to 2 previous errors
```

Note the `additional obligation` note: `?lhs` sits inside the call `TNat::Add<?lhs, B>`, so besides the direct `TNat::Value` goal the solver also demands that the *whole call* reduce to a normal form.

### Step 2: Inspect One Hole in Detail (`cargo du-t3 inspect-hole Step::lhs`)

```bash
$ cargo du-t3 inspect-hole Step::lhs
?lhs (Step::lhs) at /path/to/src/lib.rs:12:53
  site (match_arm): du_t3::std::TNat::Add<?lhs, B>
  direct:   du_t3::std::TNat::Value
  indirect:
    - du_t3::std::TNat::Add<?lhs, B>: NormalForm
  context:
    - B: du_t3::std::TNat::Canonical
    - P: du_t3::std::TNat::Canonical
  in scope: B, P
  ctors:    du_t3::std::TNat::Zero, du_t3::std::TNat::Succ<?n>
  zfns:     Step<?a, ?b>, du_t3::std::TList::Length<?t, ?self>, du_t3::std::TNat::Add<?self, ?m>, ...
```

`--json` returns the full `InspectHoleResult` (`key`, `name`, `owner`, `file`/`line`, `site`, `context`, `goal.{direct,indirect}`, `suggestions.{in_scope,constructors,functions}`, and `matchable_bindings`) — the same payload the MCP `inspect_hole` tool returns.

### Step 3: Explore Sub-Holes in Dry-Run Mode

Not ready to write the whole expression? Fill a hole with a term containing a **new sub-hole** and test it without touching disk (omitting `--apply`):

```bash
$ cargo du-t3 fill-holes --fill Step::base="TNat::Succ<?rest>"
dry-run ok: 1 fill(s) typecheck (crate_ok=false)
  - Step::base -> `TNat::Succ<?rest>`
new holes:
  - Step::rest
remaining holes in touched files (2):
  - ?lhs (Step::lhs): du_t3::std::TNat::Value
  - ?rest (Step::rest): du_t3::std::TNat::Value
```

`cargo-du-t3` infers the sub-hole's goal immediately — and while `?rest` remains, the termination checker **skips recursive edges through it** (SCT only sees holes as leaves). One caveat: a sub-hole in a *recursive call argument* (`TNat::Add<Step<?rec, B>, B>`) is rejected — structural recursion cannot prove a hole structurally smaller:

```bash
$ cargo du-t3 fill-holes --fill Step::lhs="TNat::Add<Step<?rec, B>, B>"
[dtt] fill-holes failed typechecking (1 error(s)):
  - [dtt] DTT call/signature mismatch: check argument domain bounds and signature types
```

### Step 4: The Ill-Typed Fill Guard

`fill-holes` tests every splice in an in-memory overlay first (batch several fills in one pass with repeated `--fill <hole>=<expr>` flags) and **never writes a DTT-ill-typed fill to disk** (and once the final hole in the crate is filled, `after_analysis` catches plain Rust errors as well). With `?lhs` already resolved, an obviously wrong fill is rejected with the real bound error:

```bash
$ cargo du-t3 fill-holes --fill Step::lhs="TNat::Add<Step<P, B>, B>" --apply
applied: 1 fill(s) typecheck (crate_ok=false)
  - Step::lhs -> `TNat::Add<Step<P, B>, B>`
remaining holes in touched files (1):
  - ?base (Step::base): du_t3::std::TNat::Value

$ cargo du-t3 fill-holes --fill Step::base="du_t3::std::TBool::True"
[dtt] fill-holes failed typechecking (1 error(s)):
  - [dtt] return expression `du_t3::std::TBool::True` in `Step` does not satisfy `du_t3::std::TNat::Value` (found `du_t3::std::TBool::AsType`)
# exit code 1; src/lib.rs is completely untouched!
```

> **Hole-taint scoping**: Phase 2B (`solver` + `IsDefEq`) skips only obligations that touch a `zfn` containing a hole (or transitively call one), so an unfinished hole in `Step` never hides a real error in an unrelated `zfn`. Within `Step` itself, other bound checks are still suppressed while `?base` remains; fill the remaining holes and re-verify with `cargo du-t3 check`.

### Step 5: Apply Verified Fills to Disk

```bash
$ cargo du-t3 fill-holes --fill Step::base=B --apply
applied: 1 fill(s) typecheck (crate_ok=true)
  - Step::base -> `B`

$ cargo du-t3 check --json
{
  "ok": true,
  "crate_name": "my_app",
  "diagnostics": [],
  "holes_summary": { "total": 0, "by_file": {} },
  "rustc_errors": []
}
```

The completed `Step` is a structurally recursive function (`TNat::Zero => B`, `TNat::Succ<P> => TNat::Add<TNat::Add<Step<P, B>, B>, B}`) that compiles with zero diagnostics.

---

## 4. Worked Session 2 — GADT-Filtered Suggestions on `TVec`

When a hole's direct goal carries a GADT index equality (like `TVec::Value<T, N = TNat::Succ<K>>`), `du-t3`'s hole engine uses `rustc`'s trait solver to filter out impossible constructors automatically!

```rust,typed_hole
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Prepend an element `X` onto a vector `V` of length `K`, producing length `Succ<K>`.
    zfn Prepend<
        T: Type,
        K: TNat::Value,
        X: OfType<T>,
        V: TVec::Value<T, N = K>,
    >: TVec::Value<T, N = TNat::Succ<K>> {
        ?out
    }
}
```

Inspecting `Prepend::out` shows:
- **`goal.direct`**: `["du_t3::std::TVec::Value<T, N = du_t3::std::TNat::Succ<K>>"]`
- **`suggestions.constructors`**: **only `TVec::VCons<?t, ?head, ?tail>`** — `TVec::VNil<T>` is automatically excluded because its `N = TNat::Zero` cannot unify with `TNat::Succ<K>`!

```bash
$ cargo du-t3 inspect-hole Prepend::out
?out (Prepend::out) at /path/to/src/lib.rs:14:9
  site (zfn_body): ?out
  direct:   du_t3::std::TVec::Value<T, N = du_t3::std::TNat::Succ<K>>
  context:
    - T: du_t3::Type
    - K: du_t3::std::TNat::Value
    - X: du_t3::OfType<T>
    - V: du_t3::std::TVec::Value<T, N = K>
  ctors:    du_t3::std::TVec::VCons<?t, ?head, ?tail>
  zfns:     Prepend<?t, ?k, ?x, ?v>, du_t3::std::TVec::Append<?t, ?self, ?v2>, ...
```

Now refine `?out` into the GADT-filtered constructor:

```bash
$ cargo du-t3 fill-holes --fill Prepend::out="TVec::VCons<T, X, V>" --apply
applied: 1 fill(s) typecheck (crate_ok=true)
  - Prepend::out -> `TVec::VCons<T, X, V>`
```

The `X: OfType<T>` and `V: TVec::Value<T, N = K>` bounds discharge the `VCons` field obligations in one step — zero guesswork!

---

## 5. Worked Session 3 — Holes Inside Compute Blocks & Inline `zstruct` Literals

Named holes work inside `let` RHSs, block tails, and `zstruct` `type` fields just as smoothly:

```rust,typed_hole
du_t3::setup!();
use du_t3::std::{TNat, TPair};

du_t3::program! {
    zfn BlockHoles<N: TNat::Value>: TNat::Value {
        {
            let First: TNat::Value = ?first;
            ?tail
        }
    }

    zfn PairHole: TPair::Value<TNat::AsType, TNat::AsType> {
        TPair::Value<TNat::AsType, TNat::AsType> {
            type Fst = ?fst;
            type Snd = TNat::Zero;
        }
    }
}
```

The three holes report three distinct sites:

```bash
$ cargo du-t3 list-holes
?first (BlockHoles::first) at /path/to/src/lib.rs:11:38
...
$ cargo du-t3 inspect-hole BlockHoles::first
?first (BlockHoles::first) at /path/to/src/lib.rs:11:38
  site (let_rhs): <?first as du_t3::HasEval>::__NF
  direct:   du_t3::std::TNat::Value
  context:
    - N: du_t3::std::TNat::Canonical
  in scope: N
  ctors:    du_t3::std::TNat::Zero, du_t3::std::TNat::Succ<?n>
  ...

?tail (BlockHoles::tail) at /path/to/src/lib.rs:12:13
  site (block_tail): <?tail as du_t3::HasEval>::__NF
  direct:   du_t3::std::TNat::Value
  context:
    - N: du_t3::std::TNat::Canonical
    - First
  in scope: N
  ...

?fst (PairHole::fst) at /path/to/src/lib.rs:18:24
  site (struct_field): ?fst
  direct:   du_t3::OfType<du_t3::std::TNat::AsType>
  ...
```

Notice how `?tail`'s context lists the `let` binding `First` (a bare name — unbounded until filled), and how the struct-field goal is the `OfType<TNat::AsType>` element bound of `TPair::Value`. Filling all three (`TNat::Zero`, `N`, `TNat::Zero`) leaves the crate with `ok: true` and zero diagnostics.

> **Indexed-`zstruct` tip**: when the literal's index is a projection of a `TVec`-bounded parameter (`S::N`), bind the index as an explicit parameter instead (`MakeSummary<NDims: TNat::Value, S: TVec::Value<TNat::AsType, N = NDims>>`) — bare `S::N` inside a literal's type argument can fail with `E0220: associated type N not found`, while the fully-qualified `<S as TVec::Intro<TNat::AsType>>::N` form (used by `Contiguous<S>` and `SchemaLen<S>`) always resolves.

---

## 6. Tips for Fast Hole-Driven Authoring

1. **Start every complex `match` from `suggest-arms` or `inspect-hole`'s `matchable_bindings`**: they emit every arm with the exact index bindings and scrutinee ascription — then drop `?name` holes into the `...` bodies yourself and refine with `list-holes` / `inspect-hole` / `fill-holes`.
2. **Use `fill-holes` without `--apply` to explore**: dry-run refinement lets you test different recursive decompositions and batch multiple holes in one compiler pass without dirtying your file; sub-holes (`TNat::Succ<?rest>`) get their goals inferred immediately (except in recursive call arguments, where structural termination cannot see through them).
3. **Watch `goal.indirect` on generic calls**: if `goal.direct` looks satisfied but a fill still fails, `goal.indirect` tells you which `NormalForm` / `IsDefEq` side condition on the enclosing expression still needs a `where` bound or ATB narrowing.
4. **Understand hole taint**: Phase 2B skips only obligations touching a `zfn` that contains (or transitively calls) a hole, so unrelated functions keep getting full solver/`IsDefEq` checking. A `zfn` with holes still hides its own other bound errors — always finish with `cargo du-t3 check` after the last hole.