# Typed-Hole Driven Development (`?name`)

Writing type-level functions (especially recursive functions over indexed GADTs like `TVec`, `TFin`, `Coord`, or `TensorLayout`) is much easier when the compiler tells you **what type each subexpression needs** and **which variables, constructors, or functions already fit**.

In `du-t3`, **named typed holes (`?name`)** are first-class expressions understood by both `du_t3::program!` and `cargo-du-t3`.

---

## 1. Where Named Typed Holes Work & Naming Rules

You can place `?name` in **all 7 type-level expression positions** inside a `zfn`:

| # | Hole Site (`site.kind`) | Example |
|---|---|---|
| 1 | **`zfn_body`** | `zfn Todo<N: TNat::Value>: TNat::Value { ?body }` |
| 2 | **`match_arm`** | `TNat::Zero => ?base,` |
| 3 | **`match_scrutinee`** | `match ?scrut as TBool::Value { ... }` |
| 4 | **`let_rhs`** | `let First: TNat::Value = ?first;` |
| 5 | **`block_tail`** | `{ let First: TNat::Value = TNat::Zero; ?tail }` |
| 6 | **`struct_field`** | `TPair::Value<TNat::AsType, TNat::AsType> { type Fst = ?fst; type Snd = TNat::Zero; }` |
| 7 | **`struct_type_arg`** | `TPair::Value<?t, TNat::AsType> { ... }` |

Holes also work **nested inside constructor or function arguments** (`TNat::Succ<?inner>`, `TNat::Add<?lhs, B>`, `TVec::VCons<T, ?head, ?tail>`), where `cargo-du-t3` infers the hole's obligations from the surrounding expression.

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
3. **Unique per `zfn`, reusable across `zfn`s** — within a single `zfn`, every hole name must be distinct (`?x` and `?r#x` count as the same name). Across separate `zfn`s, names like `?base` or `?rhs` can be reused freely; holes are keyed globally as `FnName::hole_name`.
4. **Never compiles by accident in plain `rustc`**: even without `cargo-du-t3`, a file containing `?name` cannot build. The macro lowers each hole to a placeholder type that deliberately omits `HasEval` (see [Driver & Interactive Tooling](../05-internals/driver.md)), so plain `rustc` rejects it with:
   ```text
   error[E0277]: `<expr>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
   = note: if `<expr>` is a named typed hole (`?name`), the program is unfinished:
           inspect it with `cargo du-t3 list-holes` and refine it with `cargo du-t3 fill-holes --fill <name>=<expr>`
   ```

---

## 2. Anatomy of a Hole Report (`HoleInfoView`)

`cargo du-t3 list-holes` lists every hole in your crate; `cargo du-t3 inspect-hole <hole>` shows the full details (and accepts `--json`):

- **`name` / `owner` / `span`**: the hole name, owning `zfn`, and exact source span.
- **`site`**: the structural position (`match_arm`, `zfn_body`, `let_rhs`, …) and enclosing expression (for example `du_t3::std::TNat::Add<?lhs, B>`). Compute-block sites show the evaluation projection, e.g. `<?first as du_t3::HasEval>::__NF`.
- **`context`**: every binding in scope (in declaration order) with its strongest non-redundant bounds — redundant supertraits and compiler-generated helper parameters are filtered out so you only see your own bindings. Match-arm and block parameters appear with their evaluated `Value` bounds (`B: du_t3::std::TNat::Value`), and `let` bindings show their declared type.
- **`goal.direct`**: the trait and associated-type index obligations required directly on `?name` (for example `["du_t3::std::TVec::Value<T, N = K>"]`).
- **`goal.indirect`**: remaining cross-argument obligations on the enclosing expression, such as `Callee<..., ?hole, ...>: Normalizes` or `IsDefEq` preconditions.
- **`suggestions`**: solver-checked candidates in three groups:
  - **`in_scope`**: local variables whose bounds already satisfy every direct obligation.
  - **`constructors`**: GADT-filtered constructor templates (for example, `TVec::VNil` is dropped when `goal.direct` demands `N = TNat::Succ<K>`), with fresh `?param` placeholders (`TVec::VCons<?t, ?head, ?tail>`).
  - **`functions`**: callable `zfn` templates whose return bound matches `goal.direct` (`TNat::Add<?self, ?m>`, `Step<?a, ?b>`, …).
- **`matchable_bindings`**: for each in-scope `zenum` binding, a paste-ready `match` skeleton with its domain and scrutinee ascription so you can case-split on a local GADT immediately.

---

## 3. Worked Session 1 — Step-by-Step Progressive Refinement

Suppose we are writing a recursive function `Step` over `TNat` and leave two named holes (`?base` and `?lhs`). Toggle the middle pane to compare `cargo du-t3 inspect-hole Step::lhs` with raw `rustc`:

<div class="dtt-flow" data-preset="holes" data-titles="Unfinished|inspect-hole / Raw rustc (455 lines)|Filled" data-legend="1:?base|2:?lhs|3:In-scope B & P|4:Indirect obligation">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    zfn Step<A: TNat::Value, /*[3*/B: TNat::Value/*]*/>: TNat::Value {
        match A {
            TNat::Zero => /*[1*/?base/*]*/,
            TNat::Succ</*[3*/P: TNat::Value/*]*/> =>
                /*[4*/TNat::Add</*[2*/?lhs/*]*/, B>/*]*/,
        }
    }
}
```

```text,pane-term
$ cargo du-t3 inspect-hole Step::lhs
/*[2*/?lhs (Step::lhs)/*]*/ at src/lib.rs:10
  site (match_arm): /*[4*/du_t3::std::TNat::Add<?lhs, B>/*]*/
  direct:   du_t3::std::TNat::Value
  indirect:
    - /*[4*/du_t3::std::TNat::Add<?lhs, B>: Normalizes/*]*/
  context:
    - /*[3*/B: du_t3::std::TNat::Value/*]*/
    - /*[3*/P: du_t3::std::TNat::Value/*]*/
  in scope: /*[3*/B, P/*]*/
  ctors:    du_t3::std::TNat::Zero, du_t3::std::TNat::Succ<?n>
  zfns:     Step<?a, ?b>, du_t3::std::TNat::Add<?self, ?m>, ...
```

```text,pane-rustc,alt
error[E0277]: `base::Hole<B>` cannot implement the `Sealed` trait of the `TNat` domain: DTT domains are closed to external implementors
   --> src/lib.rs:4:1
    |
  4 | / du_t3::program! {
  5 | |     extern TNat::Add is zfn;
  6 | |
  7 | |     zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
...   |
 13 | | }
    | |_^ `Sealed` is closed to types outside the `TNat` domain
    |
help: the trait `du_t3::std::TNat::formation::seal::Sealed` is not implemented for `base::Hole<B>`
   --> src/lib.rs:9:28
    |
  9 |             TNat::Zero => /*[1*/?base/*]*/,
    |                            ^^^^
    = note: only this domain's constructors are `Sealed`, preserving the DTT closed-world invariant
help: the following other types implement trait `du_t3::std::TNat::formation::seal::Sealed`
   --> crates/du-t3/src/std/t_nat.rs:7:1
    |
  7 | // du_t3_macros::program! {
 12 | ||     zenum TNat {
 13 | ||         Zero,
    | ||____________^ `du_t3::std::TNat::Zero`
144 | |  }
    | |__^ `Succ<N>`
    = note: required for `<Evaluator as ArmZero__CanCall<B>>::__Dtt_Arm_Out` to implement `du_t3::std::TNat::formation::Gate`
    = note: required for `<Evaluator as ArmZero__CanCall<B>>::__Dtt_Arm_Out` to implement `du_t3::std::TNat::Value`
note: required by a bound in `ArmZero__CanCall::__Dtt_Arm_Out`
   --> src/lib.rs:7:47
    |
  7 |       zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
    |  _______________________________________________^
  8 | |         match A {
  9 | |             TNat::Zero => ?base,
    | |___________________________^ required by this bound in `ArmZero__CanCall::__Dtt_Arm_Out`
    = note: this error originates in the macro `du_t3::program`
(... 12 more errors in the full 455-line rustc output ...)
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    zfn Step<A: TNat::Value, /*[3*/B: TNat::Value/*]*/>: TNat::Value {
        match A {
            TNat::Zero => /*[1*/B/*]*/,
            TNat::Succ</*[3*/P: TNat::Value/*]*/> =>
                /*[4*/TNat::Add</*[2*/Step<P, B>/*]*/, B>/*]*/,
        }
    }
}
```

</div>

### Step 1: Check the Crate (`cargo du-t3 check`)

Each hole is reported at its exact span with its goal, in-scope bindings, and a help hint:

```text
error: [dtt] typed hole `?base` in `Step` expects `du_t3::std::TNat::Value`
 --> src/lib.rs:9:27
  |
9 |             TNat::Zero => ?base,
  |                           ^^^^^
  |
  = note: in scope: `B: du_t3::std::TNat::Value`
  = note: matching in scope: B
  = help: replace `?base` with a DTT term satisfying `du_t3::std::TNat::Value`

error: [dtt] typed hole `?lhs` in `Step` expects `du_t3::std::TNat::Value`
  --> src/lib.rs:10:53
   |
10 |             TNat::Succ<P: TNat::Value> => TNat::Add<?lhs, B>,
   |                                                     ^^^^
   |
   = note: additional obligation: `du_t3::std::TNat::Add<?lhs, B>: Normalizes`
   = note: in scope: `B: du_t3::std::TNat::Value`
   = note: in scope: `P: du_t3::std::TNat::Value`
   = note: matching in scope: B, P
   = help: replace `?lhs` with a DTT term satisfying `du_t3::std::TNat::Value`

error: aborting due to 2 previous errors
```

The `additional obligation` note appears because `?lhs` sits inside `TNat::Add<?lhs, B>`, so the solver also checks that the surrounding call normalizes.

### Step 2: Inspect One Hole in Detail (`cargo du-t3 inspect-hole Step::lhs`)

The middle pane above shows the output of `cargo du-t3 inspect-hole Step::lhs` (pass `--json` for the structured version with `site`, `context`, `goal`, `suggestions`, and `matchable_bindings`).

### Step 3: Explore Sub-Holes in Dry-Run Mode

Not ready to write the whole expression? Fill a hole with a term containing a **new sub-hole** and test it without editing disk (just omit `--apply`):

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

`cargo-du-t3` infers the sub-hole's goal right away, and termination checking ignores edges through remaining holes. One catch: a sub-hole inside a *recursive call argument* (`TNat::Add<Step<?rec, B>, B>`) is rejected because structural recursion cannot verify that an unknown hole is smaller than the input:

```bash
$ cargo du-t3 fill-holes --fill Step::lhs="TNat::Add<Step<?rec, B>, B>"
[dtt] fill-holes failed typechecking (1 error(s)):
  - [dtt] DTT call/signature mismatch: check argument domain bounds and signature types
```

### Step 4: The Ill-Typed Fill Guard

`fill-holes` checks every replacement in memory first (you can test multiple `--fill <hole>=<expr>` edits in one pass) and **never writes an ill-typed fill to disk**. Once the final hole in the crate is filled, full `rustc` checking catches any plain Rust errors as well. With `?lhs` already filled, a wrong fill for `?base` is rejected with the real bound error:

```bash
$ cargo du-t3 fill-holes --fill Step::lhs="TNat::Add<Step<P, B>, B>" --apply
applied: 1 fill(s) typecheck (crate_ok=false)
  - Step::lhs -> `TNat::Add<Step<P, B>, B>`
remaining holes in touched files (1):
  - ?base (Step::base): du_t3::std::TNat::Value

$ cargo du-t3 fill-holes --fill Step::base="du_t3::std::TBool::True"
[dtt] fill-holes failed typechecking (1 error(s)):
  - [dtt] return expression `du_t3::std::TBool::True` in `Step` does not satisfy `du_t3::std::TNat::Value` (found `du_t3::std::TBool::AsType`)
# exit code 1; src/lib.rs is untouched
```

> **Hole-taint scoping**: `cargo-du-t3` skips solver and `IsDefEq` checks only for obligations that touch a `zfn` containing (or calling) a hole, so an unfinished hole in `Step` never hides a real error in an unrelated `zfn`. Within `Step` itself, other bound errors stay quiet while `?base` remains. Finish all holes and run `cargo du-t3 check` to confirm everything is clean.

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

The completed `Step` is a structurally recursive function (`TNat::Zero => B`, `TNat::Succ<P> => TNat::Add<TNat::Add<Step<P, B>, B>, B>`) that compiles cleanly.

---

## 4. Worked Session 2 — GADT-Filtered Suggestions on `TVec`

When a hole's direct goal includes a GADT index equality (like `TVec::Value<T, N = TNat::Succ<K>>`), `cargo-du-t3` asks `rustc`'s trait solver to filter out impossible constructors automatically:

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

Inspecting `Prepend::out` gives:
- **`goal.direct`**: `["du_t3::std::TVec::Value<T, N = du_t3::std::TNat::Succ<K>>"]`
- **`suggestions.constructors`**: **only `TVec::VCons<?t, ?head, ?tail>`** — `TVec::VNil<T>` is filtered out because `N = TNat::Zero` cannot unify with `TNat::Succ<K>`.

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

Fill `?out` with that constructor:

```bash
$ cargo du-t3 fill-holes --fill Prepend::out="TVec::VCons<T, X, V>" --apply
applied: 1 fill(s) typecheck (crate_ok=true)
  - Prepend::out -> `TVec::VCons<T, X, V>`
```

`X: OfType<T>` and `V: TVec::Value<T, N = K>` satisfy all of `VCons`'s bounds in one shot.

---

## 5. Worked Session 3 — Holes Inside Compute Blocks & Inline `zstruct` Literals

Named holes also work in `let` bindings, block tails, and `zstruct` `type` fields:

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
    - N: du_t3::std::TNat::Value
  in scope: N
  ctors:    du_t3::std::TNat::Zero, du_t3::std::TNat::Succ<?n>
  ...

?tail (BlockHoles::tail) at /path/to/src/lib.rs:12:13
  site (block_tail): <?tail as du_t3::HasEval>::__NF
  direct:   du_t3::std::TNat::Value
  context:
    - N: du_t3::std::TNat::Value
    - First
  in scope: N
  ...

?fst (PairHole::fst) at /path/to/src/lib.rs:18:24
  site (struct_field): ?fst
  direct:   du_t3::OfType<du_t3::std::TNat::AsType>
  ...
```

Here, `?tail`'s context includes `First` (unbounded until `?first` is filled), and `?fst` expects `OfType<TNat::AsType>`. Filling all three (`TNat::Zero`, `N`, `TNat::Zero`) leaves the crate clean.

> **Indexed-`zstruct` tip**: when a literal's index comes from a `TVec`-bounded parameter (`S::N`), bind the index as an explicit parameter instead (`MakeSummary<NDims: TNat::Value, S: TVec::Value<TNat::AsType, N = NDims>>`). Bare `S::N` inside a literal's type argument can hit `E0220: associated type N not found`, while the fully-qualified `<S as TVec::Intro<TNat::AsType>>::N` form (used by `Contiguous<S>` and `SchemaLen<S>`) always resolves.

---

## 6. Tips for Fast Hole-Driven Authoring

1. **Start complex `match`es from `suggest-arms` or `inspect-hole`'s `matchable_bindings`**: they emit every arm with the right index bindings and scrutinee ascription — drop `?name` holes into the bodies and refine with `list-holes` / `inspect-hole` / `fill-holes`.
2. **Use `fill-holes` without `--apply` to try ideas**: dry runs let you test recursive decompositions and check several fills in one pass without modifying files on disk; sub-holes (`TNat::Succ<?rest>`) get their goals inferred immediately (except inside recursive call arguments, where structural termination cannot look through them).
3. **Check `goal.indirect` on generic calls**: if `goal.direct` looks satisfied but a fill still fails, `goal.indirect` points to the `Normalizes` or `IsDefEq` side condition on the enclosing expression that needs a `where` bound or index narrowing.
4. **Watch out for hole taint**: `cargo-du-t3` suppresses solver/`IsDefEq` errors only on functions that contain (or transitively call) a hole, so unrelated functions still get full checking. Always finish with `cargo du-t3 check` once the last hole is filled.
