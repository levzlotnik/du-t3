# Typed-Hole Driven Development (`?name`)

Writing dependent type-level functions — especially recursive functions over multi-index GADTs (`TVec`, `TFin`, `Coord`, `TensorLayout`) — is dramatically easier when you let the compiler tell you **what obligation each subexpression must satisfy** and **which bindings, constructors, or functions fit**.

In `du-t3`, **named typed holes (`?name`)** are first-class expressions understood by both `du_t3::program!` and `cargo-du-t3`.

---

## 1. Where Named Typed Holes Work & Naming Rules

You can place `?name` in **all 7 type-level expression sites** inside any `zfn`:

| # | Hole Site (`site.kind`) | Example |
|---|---|---|
| 1 | **`zfn_body`** | `zfn Todo<N: TNat::AsTrait>: TNat::AsTrait { ?body }` |
| 2 | **`match_arm`** | `TNat::Zero => ?base,` |
| 3 | **`match_scrutinee`** | `match ?scrut as TBool::AsTrait { ... }` |
| 4 | **`let_rhs`** | `let Twice: TNat::AsTrait = ?twice;` |
| 5 | **`block_tail`** | `{ let Twice: TNat::AsTrait = TNat::Add::Call<N, N>; ?result }` |
| 6 | **`struct_field`** | `Config::AsTrait { type Tag = ?tag; const MAX_RETRIES: usize = 3; }` |
| 7 | **`struct_type_arg`** | `TensorLayout::AsTrait<?rank> { ... }` |

And holes work **nested inside constructor or function arguments** too (`TNat::Succ<?inner>`, `TNat::Add::Call<?lhs, B>`, `TVec::VCons<T, ?head, ?tail>`), where `du-t3-driver` walks obligations backwards through the surrounding expression!

### Naming Rules (Enforced at Macro-Expansion Time)

1. **Always name your hole (`?name`)** — anonymous `?` is rejected immediately:
   ```rust,does_not_compile
   zfn Bad<N: TNat::AsTrait>: TNat::AsTrait { ? }
   ```
   ```text
   error: du_t3::program!: anonymous '?' holes are not supported; name the hole as '?name'
   ```
2. **Never use a Rust keyword** (`?type`, `?match`, `?fn`, `?self`, `?in`, …) — rejected immediately:
   ```rust,does_not_compile
   zfn Bad<N: TNat::AsTrait>: TNat::AsTrait { ?type }
   ```
   ```text
   error: du_t3::program!: hole name '?type' is a Rust keyword and cannot be used as a hole name
   ```
3. **Unique per `zfn`, reusable across `zfn`s** — within a single `zfn`, every hole name must be distinct (`?x` and `?r#x` normalize to the same name and collide). Across separate `zfn`s, `?base` or `?rest` may be reused freely — holes are keyed globally as `FnName::hole_name`.
4. **Soundness in plain `rustc`**: Even without `cargo-du-t3`, a file containing `?name` can **never** accidentally compile to a binary — `Hole<Caps...>` intentionally omits `Eval` and `InferType`, so plain `rustc` rejects it with `E0277`.

---

## 2. Anatomy of a Hole Report (`HoleInfoView`)

When you run `cargo du-t3 holes --json` (or `cargo du-t3 holes --hole Fn::name --json`), each hole returns five structured sections:

- **`site`**: the structural role (`match_arm`, `zfn_body`, `let_rhs`, …) and the pretty-printed enclosing expression (for example `TNat::Add::Call<?lhs, B>`).
- **`context`**: every ambient lifetime and type parameter in scope (in declaration order) with its **maximal bounds** (`P: TNat::AsTrait`, `B: TNat::AsTrait`, `'a`, …) — redundant supertraits like `Expr`/`Eval`/`InferType` are automatically collapsed via `rustc`'s own trait solver.
- **`goal.direct`**: the maximal trait and ATB index obligations directly required on `?name` (for example `["TVec::AsTrait<T, N = K>"]`).
- **`goal.indirect`**: any residual cross-argument obligations on the enclosing expression (for example `["(): TNat::Add::CanCall<?lhs, B>"]` or `IsDefEq` preconditions).
- **`suggestions`**: solver-validated candidates in three categories:
  - **`in_scope`**: local variables whose bounds satisfy every direct obligation.
  - **`constructors`**: GADT-filtered constructors (for example, `TVec::VNil` is automatically excluded when `goal.direct` demands `N = TNat::Succ<K>`!), inline `zstruct` skeletons, or compatible attached `decl zfn` lambdas.
  - **`functions`**: callable `zfn` templates whose return bound satisfies `goal.direct`.

---

## 3. Worked Session 1 — Step-by-Step Progressive Refinement

Suppose we are implementing a function `Step` over `TNat` and leave two named holes (`?base` and `?lhs`):

```rust,typed_hole
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum Mode { Fast, Safe }

    zfn Step<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::AsTrait> => TNat::Add::Call<?lhs, B>,
        }
    }
}
```

### Step 1: Check the Crate (`cargo du-t3 check`)

```text
error: [dtt] typed hole `?base` in `Step` expects `TNat::AsTrait`
 --> src/lib.rs:9:27
  |
9 |             TNat::Zero => ?base,
  |                           ^^^^^
  |
  = note: in scope: `B: TNat::AsTrait`
  = note: matching in scope: B
  = help: replace `?base` with a DTT term satisfying `TNat::AsTrait`

error: [dtt] typed hole `?lhs` in `Step` expects `TNat::AsTrait`
  --> src/lib.rs:10:62
   |
10 |             TNat::Succ<P: TNat::AsTrait> => TNat::Add::Call<?lhs, B>,
   |                                                             ^^^^
   |
   = note: enclosing expression: `TNat::Add::Call<?lhs, B>`
   = note: in scope: `B: TNat::AsTrait`, `P: TNat::AsTrait`
   = note: matching in scope: B, P
```

### Step 2: Inspect One Hole in Detail (`cargo du-t3 holes --hole Step::lhs --json`)

```json
{
  "Step::lhs": {
    "site": {
      "kind": "match_arm",
      "enclosing_expr": "TNat::Add::Call<?lhs, B>"
    },
    "context": [
      { "name": "B", "bounds": ["TNat::AsTrait"] },
      { "name": "P", "bounds": ["TNat::AsTrait"] }
    ],
    "goal": {
      "direct": ["TNat::AsTrait"],
      "indirect": ["(): TNat::Add::CanCall<?lhs, B>"]
    },
    "suggestions": {
      "in_scope": ["B", "P"],
      "constructors": ["TNat::Zero", "TNat::Succ<?n>"],
      "functions": ["TNat::Add::Call<?a, ?b>", "Step::Call<?a, ?b>"]
    }
  }
}
```

### Step 3: Try an Ill-Typed Fill Safely (Dry-Run AND `--apply` Guard)

Even if you pass `--apply`, `fill-hole` **never** writes an ill-typed fill to disk — it tests the splice in an in-memory overlay first:

```bash
$ cargo du-t3 fill-hole Step::base "Mode::Fast" --apply
[dtt] fill `Step::base` -> `Mode::Fast` failed typechecking (1 error(s)):
  - [dtt] return type mismatch in `Step`: expected `TNat::AsTrait`, found `Mode::AsType`
# exit code 1; src/lib.rs is completely untouched!
```

### Step 4: Progressive Top-Down Refinement With Sub-Holes

Not ready to write the whole expression? Fill `?lhs` with a constructor or recursive call containing a **new sub-hole** (`?rest`), and test it in dry-run mode (omitting `--apply`):

```bash
$ cargo du-t3 fill-hole Step::lhs "Step::Call<?rec, B>"
dry-run ok: filled `Step::lhs` with `Step::Call<?rec, B>` (2 remaining hole(s))
  - ?base (Step::base): TNat::AsTrait
  - ?rec  (Step::rec):  TNat::AsTrait
```

Notice that `cargo-du-t3` immediately infers the goal of the brand-new sub-hole `?rec` **without touching disk** — and SCT skips recursive edges through `?rec` until you fill it!

### Step 5: Apply Verified Fills to Disk

```bash
$ cargo du-t3 fill-hole Step::base "B" --apply
applied: filled `Step::base` with `B` (1 remaining hole(s))

$ cargo du-t3 fill-hole Step::lhs "Step::Call<P, B>" --apply
applied: filled `Step::lhs` with `Step::Call<P, B>` (0 remaining hole(s))

$ cargo du-t3 check
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.34s
```

---

## 4. Worked Session 2 — GADT-Filtered Suggestions on `TVec`

When a hole's direct goal carries a GADT index equality (like `TVec::AsTrait<T, N = TNat::Succ<K>>`), `du-t3`'s hole engine uses `rustc`'s trait solver to filter out impossible constructors automatically!

```rust,typed_hole
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Prepend an element `X` onto a vector `V` of length `K`, producing length `Succ<K>`.
    zfn Prepend<
        T: Type,
        K: TNat::AsTrait,
        X: TypeCheck<T>,
        V: TVec::AsTrait<T, N = K>,
    >: TVec::AsTrait<T, N = TNat::Succ<K>> {
        ?out
    }
}
```

Inspecting `Prepend::out` shows:
- **`goal.direct`**: `["TVec::AsTrait<T, N = TNat::Succ<K>>"]`
- **`suggestions.constructors`**: **only `TVec::VCons<T, ?head, ?tail>`** (`TVec::VNil<T>` is automatically excluded because its `N = TNat::Zero` cannot unify with `TNat::Succ<K>`!)

Now refine `?out` into `TVec::VCons<T, ?head, ?tail>`:
- `?head` immediately receives `goal.direct = ["TypeCheck<T>"]` and suggests `in_scope: ["X"]`.
- `?tail` immediately receives `goal.direct = ["TVec::AsTrait<T, N = K>"]` and suggests `in_scope: ["V"]`.

Applying `TVec::VCons<T, X, V>` completes the function in two zero-guesswork steps!

---

## 5. Worked Session 3 — Holes Inside Inline `zstruct` Literals & Compute Blocks

Named holes work inside `let` RHSs and `zstruct` `type` fields just as smoothly:

```rust,typed_hole
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zstruct LayoutSummary<NDims: TNat::AsTrait> {
        type Shape: TVec::AsTrait<TNat::AsType, N = NDims>;
        type Strides: TVec::AsTrait<TNat::AsType, N = NDims>;
    }

    zfn MakeSummary<S: TVec::AsTrait<TNat::AsType>>: LayoutSummary::AsTrait<S::N> {
        let ComputedStrides: TVec::AsTrait<TNat::AsType, N = S::N> = ?strides;
        LayoutSummary::AsTrait<S::N> {
            type Shape = ?shape;
            type Strides = ComputedStrides;
        }
    }
}
```

- `MakeSummary::strides` reports `site.kind = "let_rhs"` and `goal.direct = ["TVec::AsTrait<TNat::AsType, N = S::N>"]`.
- `MakeSummary::shape` reports `site.kind = "struct_field"`, lists `ComputedStrides` in `context` alongside `S`, and suggests both `S` and `ComputedStrides` as `in_scope` candidates.

---

## 6. Tips for Fast Hole-Driven Authoring

1. **Start every complex `match` from `suggest-arms`**: it emits every arm and ATB index binding with placeholder `?holes` already in place.
2. **Use `fill-hole` without `--apply` to explore**: dry-run refinement lets you test 3 different recursive decompositions in seconds without dirtying your file.
3. **Watch `goal.indirect` on generic calls**: if `goal.direct` looks satisfied but a fill still fails, `goal.indirect` tells you which `CanCall` or `IsDefEq` side condition still needs a `where` bound or ATB narrowing on an enclosing `match` arm.
