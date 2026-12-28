# Recursion Patterns & Guaranteed Termination

Writing recursive functions in `du_t3::program!` looks like ordinary structural pattern matching in functional languages: you can write simple 1-step recursion, accumulator-passing and parallel traversals, multi-step / course-of-values recurrences (`Half`, `Fib`, pairwise list folding, nested tree walks), and mutually recursive functions.

What makes `du-t3` different from raw Rust trait-level recursion is **guaranteed termination by construction**:

- **Every structural recursion pattern terminates automatically** without risking runaway trait-solver loops.
- **If you accidentally write a non-terminating or non-structural recursive call**, **`rustc`'s type checker itself rejects the function immediately at its definition site (`E0277`)**. No caller is required, it never hits `E0275` recursion-limit overflow, and it catches the bug even without running `cargo-du-t3` (which additionally surfaces a dedicated `[dtt] non-termination` diagnostic).

*(Curious how `du_t3::program!` lowers these recursion patterns onto Rust traits and how `cargo-du-t3` checks mutual cycles? Part V covers the internals in [Kernel Foundations](../05-internals/foundations.md#7-course-of-values-primitives-dttbelow), [Macro & Builtins Compiler](../05-internals/macro-compiler.md#5-recursor-first-recursion-analyzerecursionrs), and [Driver](../05-internals/driver.md#terminationrs--recursor-first--sct).)*

---

## 1. Simple 1-Step Structural Recursion

The most common pattern matches on an inductive parameter and recurses directly on an immediate constructor field (`K` from `Succ<K>`, `Tail` from `Cons<Head, Tail>`), passing any other parameters unchanged:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TList, TNat, TVec};

du_t3::program! {
    use TNat::Add is zfn;

    /// Value-level 1-step recursion: `V1` shrinks by one `VCons` each step while `V2` stays fixed.
    zfn VecAppend<T: Type, V1: TVec::Value<T>, V2: TVec::Value<T>>:
        TVec::Value<T, N = Add<V1::N, V2::N>>
    {
        match V1 as TVec::Value<T, N: TNat::Value = V1::N> {
            TVec::VNil<T> => V2,
            TVec::VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                TVec::VCons<T, Head, VecAppend<T, Tail, V2>>,
        }
    }

    /// Type-level 1-step recursion (large elimination `-> Type`): builds nested `TList` types.
    zfn Fam<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Unit::AsType,
            TNat::Succ<K: TNat::Value> => TList::AsType<Fam<K>>,
        }
    }
}

#[test]
fn one_step_recursion_evaluates() {
    type V1 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
    type V2 = TVec::lit![TNat::AsType; TNat::lit!(3)];
    assert_defeq::<
        VecAppend<TNat::AsType, V1, V2>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
    >();
    assert_defeq::<Fam<TNat::Zero>, Unit::AsType>();
    assert_defeq::<Fam<TNat::lit!(1)>, TList::AsType<Unit::AsType>>();
}
```

Under the hood, `du_t3::program!` lowers 1-step structural recursion onto the domain's structural eliminator, which walks strictly down the finite constructor tree of the scrutinee and leaves no self-referential loop for `rustc` to chase.

---

## 2. Recursion with Changing Accumulators & Parallel Structures

You are not restricted to keeping non-scrutinee arguments constant. As long as the matched scrutinee shrinks by one constructor per call, **any other arguments and indices may change freely** on every recursive step:

- **Accumulators** (`TList::Foldl` updating `Init` as it walks a list),
- **Parallel traversal of two indexed structures** (`TVec::Zip` peeling `V2` via `TVec::Tail` alongside `V1`),
- **Dependent indexing** (`TVec::Index` shrinking `V` via `TVec::Tail` as `I: TFin` shrinks via `FSucc`),
- **Carry / continuation threads** (`TPosBin::CmpCont`).

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TFin, TNat, TPair, TVec};

du_t3::program! {
    extern TVec::{Head, Tail} is zfn;

    /// Parallel recursion: `V1` shrinks structurally while `V2` changes to `TVec::Tail<...>`.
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

    /// Dependent indexing: `I` shrinks structurally while `V` peels via `TVec::Tail`.
    zfn At<T: Type, I: TFin::Value, V: TVec::Value<T, N = I::N>>: OfType<T> {
        match I as TFin::Value<N: TNat::Value = I::N> {
            TFin::FZero<K: TNat::Value> => TVec::Head<T, K, V>,
            TFin::FSucc<Prev: TFin::Value> => At<T, Prev, TVec::Tail<T, Prev::N, V>>,
        }
    }
}

#[test]
fn parallel_recursion_and_indexing_evaluate() {
    type Nats = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
    type Bools = TVec::lit![TBool::AsType; TBool::True, TBool::False];
    type Zipped = ZipVec<TNat::AsType, TBool::AsType, Nats, Bools>;

    type FirstPair = At<TPair::AsType<TNat::AsType, TBool::AsType>, TFin::lit!(0 below 2), Zipped>;
    assert_defeq::<TPair::Fst<TNat::AsType, TBool::AsType, FirstPair>, TNat::lit!(1)>();
    assert_defeq::<TPair::Snd<TNat::AsType, TBool::AsType, FirstPair>, TBool::True>();
    assert_defeq::<At<TNat::AsType, TFin::lit!(1 below 2), Nats>, TNat::lit!(2)>();
}
```

Under the hood, the compiler automatically abstracts the eliminator over the changing arguments (returning a function over the extra parameters), so termination still follows directly from structural descent on `V1` or `I`.

---

## 3. Multi-Step & Course-of-Values Recursion (`Half`, `Fib`, Pairwise & Deep Tree Walks)

You can also destructure **two or more constructors deep** and recurse on *any* structurally smaller sub-term, including calling the function on **both** a child (`M = Succ<K>`) and a grandchild (`K`) in the same arm:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use TNat::Add is zfn;

    /// Depth-2 structural recursion: peels two `Succ` layers at a time (`N / 2`).
    zfn Half<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<M: TNat::Value> => match M {
                TNat::Zero => TNat::Zero,
                TNat::Succ<K: TNat::Value> => TNat::Succ<Half<K>>,
            },
        }
    }

    /// Course-of-values Fibonacci: recurses on both depth-1 (`M`) and depth-2 (`K`)
    /// sub-terms in the same branch.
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

#[test]
fn multi_step_recurrences_evaluate() {
    assert_eq!(TNat::to_usize::<Half<TNat::lit!(7)>>(), 3);
    assert_eq!(TNat::to_usize::<Fib<TNat::lit!(6)>>(), 8);
    assert_defeq::<Fib<TNat::lit!(6)>, TNat::lit!(8)>();
}
```

<div class="dtt-flow" data-preset="compute"
  data-titles="Definition|How it reduces|Runtime"
  data-legend="1:Base cases (0, 1)|2:Depth-2 arm (M, K)|3:Input|4:Result">

```rust,pane-surface
zfn Fib<N: TNat::Value>: TNat::Value {
    match N {
        /*[1*/TNat::Zero => TNat::Zero,/*]*/
        TNat::Succ<M: TNat::Value> => match M {
            /*[1*/TNat::Zero => TNat::Succ<TNat::Zero>,/*]*/
            /*[2*/TNat::Succ<K: TNat::Value> =>
                Add<Fib<M>, Fib<K>>,/*]*/
        },
    }
}

/*[3*/type In = TNat::lit!(4);/*]*/
fn main() {
    assert_defeq::<Fib<In>, TNat::lit!(3)>();
    /*[4*/println!("Fib<4> = {}", TNat::to_usize::<Fib<In>>());/*]*/
}
```

```text,pane-eval
Fib</*[3*/4/*]*/>
  ⟶ /*[2*/⟦Add<Fib<3>, Fib<2>>⟧/*]*/  -- M=3, K=2
  ⟶ Add<⟦Add<Fib<2>, Fib<1>>⟧, Fib<2>>  -- Fib<3>
  ⟶ Add<Add<⟦Add<Fib<1>, Fib<0>>⟧, 1>, Fib<2>>
  ⟶ /*[1*/Add<Add<Add<⟦1⟧, ⟦0⟧>, 1>, Fib<2>>/*]*/  -- base cases
  ⟶ Add<Add<⟦1⟧, 1>, Fib<2>>  -- 1 + 0 = 1
  ⟶ Add<⟦2⟧, ⟦Add<1, 0>⟧>  -- Fib<2>
  ⟶ Add<2, ⟦1⟧>  -- 1 + 0 = 1
  ⟶ /*[4*/lit!(3)/*]*/  -- 2 + 1 = 3
```

```text,pane-run
$ cargo run -q
/*[4*/Fib<4> = 3/*]*/
```

</div>

The same multi-step support applies to lists/vectors (`VCons<A, VCons<B, Rest>> => ... PairUp<Rest>`) and arbitrarily nested binary trees (`Node<Node<LL, LR>, R> => ...`). Conceptually, `du_t3::program!` lowers multi-step recursion onto a **course-of-values table** (modeled after Lean 4's `below` / `brecOn`) that pre-computes results for every strictly smaller sub-term in one structural pass. `rustc` only projects from a finite table and can never loop.

---

## 4. What Happens When Recursion Does Not Terminate

If a recursive call passes an argument that is **not** a structurally smaller sub-term (for example calling `BadLoop<TNat::Succ<K>>`, `BadLoop<N>`, or recursing on an arbitrary computed expression), **`rustc` rejects the definition immediately on the spot with `E0277`**:

```rust,does_not_compile
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Non-structural recursion: `TNat::Succ<K>` is not strictly smaller than `N`.
    /// Rejected immediately by `rustc` at definition time (no caller needed,
    /// and without ever triggering `E0275` recursion-limit overflow).
    zfn BadLoop<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => BadLoop<TNat::Succ<K>>,
        }
    }
}
```

- **Plain stable `rustc`:** rejects `BadLoop` at its definition site with **`E0277`** (the course-of-values lookup has no proof that `TNat::Succ<K>` is strictly smaller than `N`). `rustc` never tries to expand an infinite call chain and never triggers `E0275` solver overflow.
- **`cargo-du-t3`:** surfaces the exact same failure as a **`[dtt] non-termination`** diagnostic pointing straight at the offending recursive call.

---

## 5. Mutual Recursion

When two or more functions recurse through each other (for example `Even<N>` calling `Odd<K>` and `Odd<N>` calling `Even<K>`, or `TPosBin::Add` calling `TPosBin::AddCarry`):

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zfn Even<N: TNat::Value>: TBool::Value {
        match N {
            TNat::Zero => TBool::True,
            TNat::Succ<K: TNat::Value> => Odd<K>,
        }
    }

    zfn Odd<N: TNat::Value>: TBool::Value {
        match N {
            TNat::Zero => TBool::False,
            TNat::Succ<K: TNat::Value> => Even<K>,
        }
    }
}

#[test]
fn mutual_even_odd_evaluates() {
    assert_defeq::<Even<TNat::lit!(4)>, TBool::True>();
    assert_defeq::<Odd<TNat::lit!(4)>, TBool::False>();
    assert_defeq::<Odd<TNat::lit!(5)>, TBool::True>();
}
```

`cargo-du-t3` verifies mutual call cycles automatically using **Size-Change Termination (SCT)**: every cycle through the call graph must strictly decrease at least one parameter. Any non-terminating mutual cycle is caught proactively with a cycle trace before `rustc` evaluates it:

```rust,driver_error
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Non-terminating mutual cycle: `N` never decreases across `Ping -> Pong -> Ping`.
    zfn Ping<N: TNat::Value>: TNat::Value { Pong<N> }
    zfn Pong<N: TNat::Value>: TNat::Value { Ping<N> }
}
```

---

## 6. Choosing Representations Under Default `recursion_limit = 128`

Even when a function provably terminates, `rustc` enforces a default trait-solver depth limit of **`#![recursion_limit = "128"]`**. Pick the representation whose depth matches your problem size:

| Representation | Solver Depth | Practical Range at Default `recursion_limit = 128` | Best Fit |
|---|---|---|---|
| **Peano `TNat` / `TFin`** | Linear in value `O(V)` | `0 .. ~30–60` (literals up to `256`) | Ranks, vector lengths, protocol credits, small bounded indices |
| **Cons-list `TList` / `TVec` / `TStr`** | Linear in length `O(L)` | `0 .. ~30–60` elements / bytes | Table schemas, field lists, compile-time identifiers & short strings |
| **Positional binary `TBin` / `TNNBin`** | Linear in bit-width `O(W)` | Arithmetic up to ~24–32 bits; literals up to `u128`+ | Variable-width signed/unsigned integers |
| **Balanced `zstruct` tree `TUint8`..`TUint4096`** | **Logarithmic `O(log W)`** | **Up to 2048×2048 → 4096-bit widening multiplication** | Cryptography, wide fixed-width integers, checksums |

Whenever you need compile-time computation over **wide data** (hundreds or thousands of bits), a balanced **`zstruct` tree** compresses recursion depth from `O(W)` to `O(log W)`. See [Standard Library (`du_t3::std`) & Domain Macros](std-and-macros.md#3-zstruct-based-computation--large-arithmetic-du_t3stdt_uint) for the design and benchmark numbers.
