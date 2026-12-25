# Recursion Patterns & Termination Lowering

When you write a recursive `zfn` in `du_t3::program!`, you write ordinary structural pattern matching (`Add<K, M>`, `Half<K>`, `Fib<K>`, `Zip<..., T1s>`). Under the hood, however, **the macro compiler eliminates recursive self-calls before `rustc` ever sees the expanded traits.**

Instead of emitting naive self-referential trait impls — which can easily send `rustc`'s trait solver into non-terminating loops or `E0275` overflow — `du_t3::program!` analyzes every top-level parameter-`match` `zfn` (`analyze/recursion.rs`) and lowers it directly onto the inductive domain's **primitive recursor** (`Dom::Elim::Rec`), a **synthesized Pi-valued motive** (`_pi_motive`), or its **Lean 4-style course-of-values recursor** (`Dom::below::BRecOn`). Any non-structural self-call is rejected **at definition time** with `E0277` (`Dtt::BelowLookup`) and `[dtt] non-termination` — before any caller ever instantiates the function.

---

## 1. The Four Lowering Strategies at a Glance

```mermaid
flowchart TD
    fn["Top-level parameter-<code>match</code> <code>zfn</code>"]
    q0{"Any recursive<br/>self-calls?"}
    q1{"Depth &gt;= 2 OR<br/>non-structural arg?"}
    q2{"Extra (non-scrutinee)<br/>args change in<br/>recursive calls?"}

    none["<b>RecStrategy::None</b><br/>Plain <code>&lt;Scrut as Dom::Elim&gt;::Rec&lt;Matcher&gt;</code><br/>(small or large elimination)"]
    pure["<b>RecStrategy::PureIh</b><br/>1-step structural recursion<br/>Lowers via <code>Dom::Elim::Rec</code> + <code>IH_&lt;field&gt;</code>"]
    pi["<b>RecStrategy::PiMotive</b><br/>1-step recursion with changing args/indices<br/>Synthesizes <code>_pi_motive</code> + <code>_pi_motive::App</code>"]
    below["<b>RecStrategy::BelowBRec</b><br/>Depth &gt;= 2 (or non-structural trap)<br/>Lowers via <code>Dom::below::BRecOn</code> + <code>BelowPairProj</code>"]
    trap["Non-structural call → <code>Dtt::BelowLookup</code><br/><b>E0277 at definition time!</b>"]

    fn --> q0
    q0 -- "No" --> none
    q0 -- "Yes" --> q1
    q1 -- "Yes" --> below
    q1 -- "No (all depth 1)" --> q2
    q2 -- "No (fixed extra args)" --> pure
    q2 -- "Yes (changing extra args)" --> pi
    below -. "if non-structural" .-> trap
```

| Strategy | Surface Pattern | Lowered Target | Self-Calls Left in Expanded Code? | Examples |
|---|---|---|---|---|
| **`None`** | Non-recursive `match` | `Dom::Elim::Rec<Matcher>` | None | `TBool::Not`, `TVec::Head`, `TOption::UnwrapOr` |
| **`PureIh`** | 1-step structural descent, fixed non-scrutinee args | `Dom::Elim::Rec<Matcher>` + `IH_<field>` | **Zero** (on `Large`); 1-step structural `Elim` on `Small` | `TNat::Add`, `TList::Length`, `TVec::Append`, `Fam<N>: Type` |
| **`PiMotive`** | 1-step structural descent, **changing** extra args / indices | `Dom::Elim::Rec<OuterMatcher>` returning `_pi_motive` lambda | **Zero** | `TVec::Zip`, `TVec::Index`, `TList::Foldl`, `TPosBin::Add` |
| **`BelowBRec`** | Depth `>= 2` structural descent (`Succ<Succ<K>>`, nested trees) | `Dom::below::BRecOn<M, Step>` + `BelowPairProj` | **Zero** | `Half`, `Fib`, `PairUp`, deep tree walks |
| **Mutual Recursion** | Cycle across 2+ `zfn`s (`Even` ↔ `Odd`, `Add` ↔ `AddCarry`) | Direct calls verified by **Size-Change Termination (SCT)** in `du-t3-driver` | Checked by SCT | `Even`/`Odd`, `TPosBin::{Add, AddCarry}` |

Because every recursive constructor is finite and strictly smaller than the value being eliminated, `Dom::Elim::Rec` and `Dom::below::BRecOn` **always terminate by structural induction** — `rustc`'s trait solver walks strictly down the constructor tree of the scrutinee and can never enter an infinite cycle.

---

## 2. Case 1 — `PureIh`: 1-Step Structural Recursion via `Dom::Elim::Rec`

When every recursive call descends **exactly one constructor** on the outer scrutinee and passes the exact same extra arguments unchanged, `du_t3::program!` lowers the function straight onto `Dom::Elim::Rec`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    use zfn TNat::Add;

    /// 1-step structural recursion on `Self` with fixed extra argument `V2`.
    zfn VecAppend<T: Type, V1: TVec::Value<T>, V2: TVec::Value<T>>:
        TVec::Value<T, N = Add<V1::N, V2::N>>
    {
        match V1 as TVec::Value<T, N: TNat::Value = V1::N> {
            TVec::VNil<T> => V2,
            TVec::VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                TVec::VCons<T, Head, VecAppend<T, Tail, V2>>,
        }
    }

    /// 1-step large elimination (`-> Type`) — lowered to `Dom::elim::large::Elim::Rec`
    /// with `IH_K` replacing `Fam<K>` directly.
    zfn Fam<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Unit::AsType,
            TNat::Succ<K: TNat::Value> => TVec::AsType<Fam<K>>,
        }
    }
}
```

### How `Dom::Elim::Rec` Guarantees Termination

Every `zenum Dom` emits an eliminator trait `Dom::elim::{small, large}::Elim` whose associated type `Rec<Mat>` is implemented **once per constructor**:

- On a base constructor (`Zero`, `VNil`): `Rec` simply selects the base arm of `Matcher` — zero recursion.
- On a recursive constructor (`Succ<K>`, `VCons<T, Head, Tail>`): `Elim::Rec` recursively computes the inductive hypothesis `IH_K = <K as Dom::Elim>::Rec<Mat>` on the **strictly smaller field `K`**, then passes `IH_K` into the step arm of `Matcher`.

Notice why `rustc` cannot loop here: the trait bound `<Succ<K> as Elim>::Rec<Mat>` depends strictly on `<K as Elim>::Rec<Mat>`, whose type AST is strictly smaller by one constructor layer. Once `K` reaches `Zero`, evaluation stops deterministically.

---

## 3. Case 2 — `PiMotive`: Changing Accumulators & Parallel Structural Descent

What if a 1-step recursive function **changes** its extra arguments on each step? Common examples include:
- **Accumulators** (`TList::Foldl` updating `Init` on every element),
- **Parallel traversal of two structures** (`TVec::Zip` peeling `V2` with `TVec::Tail` as `Self` peels `VCons`),
- **Dependent indexing** (`TVec::Index` peeling `Self` with `TVec::Tail` as `I: TFin` peels `FSucc`),
- **Bitwise carry/continuation threads** (`TPosBin::CmpCont` updating `Cont`).

A plain `PureIh` inductive hypothesis has a fixed return type for fixed extra arguments, so it cannot be applied to a *different* `V2'` or `Init'`. Just like Lean 4 and Agda generalize the induction motive into a function type `∀ (extra...), Ret(n, extra...)`, `du_t3::program!` automatically classifies these functions as **`RecStrategy::PiMotive`**:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TFin, TNat, TPair, TVec};

du_t3::program! {
    /// Parallel recursion: `Self` descends 1 step (`T1s`), while `V2` changes
    /// to `TVec::Tail<U, T1s::N, V2>` — lowered automatically via `PiMotive`.
    zfn ZipVec<
        T: Type,
        U: Type,
        V1: TVec::Value<T>,
        V2: TVec::Value<U, N = V1::N>,
    >: TVec::Value<TPair::AsType<T, U>, N = V1::N> {
        match V1 as TVec::Value<T, N: TNat::Value = V1::N> {
            TVec::VNil<T> => TVec::VNil<TPair::AsType<T, U>>,
            TVec::VCons<T, H1: OfType<T>, T1s: TVec::Value<T>> => TVec::VCons<
                TPair::AsType<T, U>,
                TPair::Value<T, U> {
                    type Fst = H1;
                    type Snd = TVec::Head<U, T1s::N, V2>;
                },
                ZipVec<T, U, T1s, TVec::Tail<U, T1s::N, V2>>,
            >,
        }
    }

    /// Dependent indexing: `I` descends 1 step (`Prev`), while `V` shrinks via `Tail`.
    zfn At<T: Type, I: TFin::Value, V: TVec::Value<T, N = I::N>>: OfType<T> {
        match I as TFin::Value<N: TNat::Value = I::N> {
            TFin::FZero<K: TNat::Value> => TVec::Head<T, K, V>,
            TFin::FSucc<Prev: TFin::Value> => At<T, Prev, TVec::Tail<T, Prev::N, V>>,
        }
    }
}
```

### High-Level Lowering of `PiMotive`

Instead of returning `Ret` directly from `Dom::Elim::Rec`, the compiler (`lower/pi_motive.rs`) synthesizes a private Pi signature `_pi_motive` abstracted over the **changing parameters** (`V2` in `ZipVec`, `V` in `At`, `Init` in `Foldl`):

1. `Dom::Elim::Rec<OuterMatcher>` walks strictly down the scrutinee (`V1` or `I`) and returns a **first-class function** (`_pi_motive::Value<...>`).
2. Each recursive call `ZipVec<T, U, T1s, NewV2>` inside the step arm is rewritten to **`_pi_motive::App<..., IH_T1s, NewV2>`** — calling the inductive hypothesis lambda produced for the strictly smaller sub-term `T1s` at the new argument `NewV2`!
3. At the outer entry point, `ZipVec<T, U, V1, V2>` evaluates `Elim::Rec` on `V1` and applies the resulting lambda to the initial `V2`.

**Zero self-calls remain in the expanded code**, and termination is still guaranteed purely by structural descent on the scrutinee!

---

## 4. Case 3 — `BelowBRec`: Course-of-Values Recursion (`Dom::below::BRecOn`)

Sometimes a structurally terminating function needs to inspect **more than one constructor deep** — for example:
- **Stride-2 arithmetic** (`Half`: `Succ<Succ<K>> => Succ<Half<K>>`),
- **Two-step recurrence** (`Fib`: `Succ<Succ<K>> => Add<Fib<Succ<K>>, Fib<K>>`),
- **Pairwise list/vector folding** (`PairUp`: `VCons<A, VCons<B, Rest>> => ... PairUp<Rest>`),
- **Deep tree rotations / grandchildren** (`Node<Node<LL, LR>, R>`).

Here `IH` for the immediate child (`Succ<K>`) is not enough because the arm also calls the function on the *grandchild* (`K`)! Following **Lean 4's `Nat.below` / `Nat.brecOn`** construction 1-to-1, every recursive `zenum Dom` automatically emits a **`pub mod below`** module (`emit/domain/zenum/below.rs`):

- **`Dom::below::Below<M, X>`** (built via `elim::large::Elim`) constructs a nested right-associated tuple (`Dtt::BelowPairType` / `Dtt::BelowPair`, terminated by `Unit::Tt`) storing **the motive applied to every structurally smaller sub-term** of `X`!
  - For `Zero`: `Below<M, Zero> = Unit::AsType` (inhabited by `Unit::Tt`).
  - For `Succ<K>`: `Below<M, Succ<K>> = (M(K), Below<M, K>)` — so `Fst` gives `M(K)`, `Snd::Fst` gives `M(K-1)`, `Snd::Snd::Fst` gives `M(K-2)`, and so on!
  - For binary trees `Node<L, R>`: `Below<M, Node<L, R>> = ((M(L), Below<M, L>), (M(R), Below<M, R>))`.
- **`Dom::below::BRecOn<M, Step, X>`** builds the entire course-of-values table bottom-up using `Dom::Elim` and hands each arm its pre-computed `__Below` table (`BRecMatcher` / `BRecStep`).
- **`du_t3::program!`** rewrites every depth-`k` structural self-call (`Half<K>`, `Fib<Succ<K>>`, `Fib<K>`, `PairUp<Rest>`) directly into a **`Dtt::BelowPairProj` projection** out of `__Below`!

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add;

    /// Depth-2 structural descent (`Succ<Succ<K>>`): lowered via `TNat::below::BRecOn`.
    /// `Half<K>` becomes a `Dtt::BelowPairProj` lookup into `__Below` (zero self-calls).
    zfn Half<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<M: TNat::Value> => match M {
                TNat::Zero => TNat::Zero,
                TNat::Succ<K: TNat::Value> => TNat::Succ<Half<K>>,
            },
        }
    }

    /// Course-of-values Fibonacci: accesses BOTH depth-1 (`M = Succ<K>`) and
    /// depth-2 (`K`) results from `__Below` in a single `BRecOn` pass!
    zfn Fib<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<M: TNat::Value> => match M {
                TNat::Zero => TNat::Succ<TNat::Zero>,
                TNat::Succ<K: TNat::Value> => Add<Fib<M>, Fib<K>>,
            },
        }
    }
}
```

### How Non-Structural Recursion Is Rejected at Definition Time (`Dtt::BelowLookup` Trap)

What if someone writes a **non-terminating** recursive function — calling `Loop<N>` on `N` itself, or on `Succ<N>`, or on an arbitrary un-destructured expression?

```rust,does_not_compile
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Non-structural recursion: `N` did NOT shrink!
    zfn BadLoop<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => BadLoop<TNat::Succ<K>>,
        }
    }
}
```

Here is how `du-t3` catches this **even without a caller and even on plain stable `rustc`**:

1. `analyze/recursion.rs` sees a self-call whose scrutinee argument (`TNat::Succ<K>`) is **not** in the tracked structural-descent environment (`entries` only contains `K`, which is strictly smaller than `N`).
2. It routes the function through `RecStrategy::BelowBRec`, lowering the unjustified call into **`<__Below as Dtt::BelowLookup<TNat::Succ<K>>>::Out`**.
3. `Dtt::BelowLookup` has **no blanket impl** for non-sub-terms, so `rustc` rejects the `zfn` **at its definition site** with **`E0277`** (and `cargo-du-t3` translates `E0277 + BelowLookup` into a clean **`[dtt] non-termination`** diagnostic)!

Notice the consequence: **malformed recursive definitions fail immediately when defined**, rather than compiling vacuously and later hanging `rustc` with `E0275` when a downstream user tries to call them.

---

## 5. Mutual Recursion & Size-Change Termination (SCT)

Single-function recursion is handled 100% by the recursor-first lowering above (`PureIh`, `PiMotive`, `BelowBRec`). What about **mutually recursive** functions — such as `Even<N>` calling `Odd<K>` and `Odd<N>` calling `Even<K>`, or `TPosBin::Add` calling `TPosBin::AddCarry`?

- Because mutual calls cross between separate `zfn` modules, they remain explicit calls between `Even__CanCall` and `Odd__CanCall`.
- **`du-t3-driver` Phase 2A (`checks/termination.rs`)** extracts the unified call graph across all local `zfn`, `_match_k`, `_block_k`, and `_struct_k` modules and runs **Lee–Jones–Ben-Amram Size-Change Termination (SCT)**:
  - Every call edge records how each callee parameter relates to each caller parameter (`StrictlySmaller` when passing a pattern-bound sub-term like `K` from `Succ<K>`, `Equal` when passing a parameter unchanged, or `Unknown`).
  - SCT computes the transitive closure of size-change graphs; every idempotent cycle (`G ; G = G`) must contain at least one parameter that **strictly decreases** (`x -> x` with `<`).
  - Non-terminating mutual cycles are rejected proactively in Phase 2A with **`[dtt] non-termination`** and a full cycle trace (skipping unfinished `?hole` edges so work-in-progress functions don't trigger false alarms).

---

## 6. Linear Inductive Depth vs. Logarithmic `zstruct` Towers (`recursion_limit = 128`)

Every `rustc` crate compiles with a default **`#![recursion_limit = "128"]`**. Understanding how recursion strategies interact with `recursion_limit` helps you pick the right data representation:

| Representation | Recursive Depth for Value `V` / Width `W` | Practical Range at Default `recursion_limit = 128` | Best Use Cases |
|---|---|---|---|
| **Peano `TNat` / `TFin`** (`Zero`, `Succ<N>`) | **Linear in value `O(V)`** | `0 .. ~30–60` (literals up to `256`) | Tensor ranks, vector lengths, protocol credit counts, small bounded indices |
| **Cons-list `TList` / `TVec` / `TStr`** | **Linear in length `O(L)`** | `0 .. ~30–60` elements / bytes | Schemas, column lists, compile-time identifiers & short strings |
| **Positional binary `TBin` / `TNNBin`** (`One`, `X0`, `X1`) | **Linear in bit-width `O(W)`** (`PiMotive`) | Arithmetic up to ~24–32 bits; literals up to `u128`+ | Small signed/unsigned integers where exact bit-length varies dynamically |
| **`zstruct` doubling tower `TUint8`..`TUint4096`** | **Logarithmic in bit-width `O(log W)`** | **Up to 2048×2048 → 4096-bit Karatsuba multiplication** (zero warnings!) | Cryptography, fixed-width bigints, checksums, wide arithmetic |

When your compile-time computation operates on **wide data** (hundreds or thousands of bits), switching from a linear recursive `zenum` to a balanced **`zstruct` doubling tower** compresses the trait-solver stack from `O(W)` to `O(log W)` — turning a 2048-bit multiplication into only **8 doubling frames** instead of 2048! See [Standard Library (`du_t3::std`) & Domain Macros](std-and-macros.md#3-zstruct-based-computation--large-arithmetic-du_t3stdt_uint) for the full design and benchmark numbers.
