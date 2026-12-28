# Your First `du_t3::program!`

This walkthrough goes from a small Peano-number example to a length-indexed vector and a zero-overhead runtime buffer, checking both **passing** invariants and **compile-time rejections** along the way.

---

## Example 1: An Inductive Domain and Structural Recursion

Drop this into `src/lib.rs`:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::Value>,
    }

    /// Operations attached directly to `Nat`.
    impl zenum Nat {
        /// Add `Self` and `M` by structural recursion on `Self`.
        zfn Add<Self, M: Nat::Value>: Nat::Value {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::Value> => Succ<Add<K, M>>,
            }
        }

        /// Multiply `Self` and `M` by repeated addition.
        zfn Mul<Self, M: Nat::Value>: Nat::Value {
            use Nat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: Nat::Value> => Nat::Add<M, Mul<K, M>>,
            }
        }
    }
}

#[test]
fn peano_arithmetic_holds_at_compile_time() {
    type Two = Nat::Succ<Nat::Succ<Nat::Zero>>;
    type Three = Nat::Succ<Two>;
    type Five = Nat::Succ<Nat::Succ<Three>>;
    type Six = Nat::Succ<Five>;

    assert_defeq::<Nat::Add<Two, Three>, Five>();
    assert_defeq::<Nat::Mul<Two, Three>, Six>();
}
```

### What Just Happened?

1. **`zenum Nat`** generates `pub mod Nat` containing the type marker `Nat::AsType`, the `Nat::Value` bound, the constructors `Nat::Zero` and `Nat::Succ<N>`, and the pattern-matching traits used by `match` (see [Kernel & Trait-Solver Foundations](../05-internals/foundations.md) if you want to see the generated trait ABI).
2. **`impl zenum Nat { ... }`** places `Nat::Add` and `Nat::Mul` directly inside `pub mod Nat` (the `zenum` keyword distinguishes domain attachments from regular Rust `impl` blocks). Inside `Add` and `Mul`, `Self` stands for the receiver parameter `__Self: Nat::Value`, and sibling `zfn`s are called via their domain path (`Nat::Add<...>`).
3. **`use Nat::intro::*;`** imports just the constructors (`Zero`, `Succ`) without pulling `Nat::Value` or `Nat::AsType` into scope.
4. **`Nat::Add<Two, Three>`** is a type-level application that `HasEval` reduces on demand. **`assert_defeq`** asks `rustc`'s trait solver to evaluate both sides via `Eval` and confirm they reduce to the exact same Rust type.

For numeric literals like `TNat::lit!(3)` (or attaching a custom `lit!` macro to your own domain), see [Standard Library & Domain Macros](../02-language/std-and-macros.md).

---

## Example 2: Adding a Length-Indexed Vector & Safe `Head`

In practice, you rarely need to redefine `Nat`: `du_t3::std` already provides `TNat`, `TBool`, `TFin`, `TVec`, `TList`, `TOption`, `TResult`, `TPair`, `TOrdering`, and `TFn`. Here is a **total, panic-free `Head`** and **`Repeat`** using `TNat` and `TVec`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Extract the first element of a non-empty vector (`N = Succ<K>`).
    /// Calling `SafeHead` on `VNil` is a compile-time error.
    zfn SafeHead<
        T: Type,
        K: TNat::Value,
        V: TVec::Value<T, N = TNat::Succ<K>>,
    >: OfType<T> {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
        }
    }

    /// Build a length-`N` vector repeating element `X` `N` times.
    zfn Repeat<T: Type, N: TNat::Value, X: OfType<T>>: TVec::Value<T, N = N> {
        match N {
            TNat::Zero => TVec::VNil<T>,
            TNat::Succ<K: TNat::Value> =>
                TVec::VCons<T, X, Repeat<T, K, X>>,
        }
    }
}

#[test]
fn indexed_vectors_check_length_at_compile_time() {
    type ThreeOnes = Repeat<TNat::AsType, TNat::lit!(3), TNat::lit!(1)>;
    type Expected = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(1), TNat::lit!(1)];
    assert_defeq::<ThreeOnes, Expected>();

    type First = SafeHead<TNat::AsType, TNat::lit!(2), ThreeOnes>;
    assert_defeq::<First, TNat::lit!(1)>();
}
```

Trying to call `SafeHead` on an empty vector `TVec::VNil<TNat::AsType>` fails to compile:

```rust,does_not_compile
type Impossible = SafeHead<TNat::AsType, TNat::Zero, TVec::VNil<TNat::AsType>>;
```

`rustc` rejects it with **`E0271`**: `VNil` fixes `N = TNat::Zero`, which cannot unify with `TNat::Succ<TNat::Zero>`. The `VNil<T> => !` arm never needs a dummy value or runtime panic.

---

## Example 3: Bridging Type-Level Invariants Into Zero-Cost Runtime Rust

Now let's attach a compile-time `TList<TNat>` shape to a real runtime `Vec<f32>` buffer so reshaping `2 × 3` into `3 × 2` is a zero-cost move while reshaping `2 × 3` into `2 × 4` is rejected at compile time:

```rust,compiles
du_t3::setup!();
use core::marker::PhantomData;
use du_t3::std::{TList, TNat};

/// Runtime buffer carrying its shape `S` solely in the type system.
pub struct ShapedBuf<S: TList::Value<TNat::AsType>> {
    data: Vec<f32>,
    _shape: PhantomData<S>,
}

du_t3::program! {
    extern TNat::Mul is zfn;

    /// Product of every dimension in a type-level shape list.
    zfn Numel<S: TList::Value<TNat::AsType>>: TNat::Value {
        use TList::intro::*;
        match S {
            Nil<TNat::AsType> => TNat::lit!(1),
            Cons<TNat::AsType, Head: TNat::Value,
                 Tail: TList::Value<TNat::AsType>> =>
                TNat::Mul<Head, Numel<Tail>>,
        }
    }

    impl<S: TList::Value<TNat::AsType>> ShapedBuf<S> {
        /// Allocate a zero-filled buffer of exact length `Numel<S>`.
        pub fn zeros() -> Self
        where
            Numel<S>: TNat::Value,
            Eval<Numel<S>>: TNat::Reify,
        {
            Self {
                data: vec![0.0; TNat::to_usize::<Numel<S>>()],
                _shape: PhantomData,
            }
        }

        pub fn len(&self) -> usize {
            self.data.len()
        }
    }
}
```

Compare how `reshape` is written **inside `program!`** versus in **plain Rust**, and how callers use it:

<div class="dtt-flow" data-preset="interop" data-titles="Inside program!|Plain Rust|Call site" data-legend="1:Value vs Expr bound|2:Equality (:= vs IsDefEq)|3:Synthesized __CanCall|4:Call site">

```rust,pane-surface
du_t3::program! {
    impl<S: TList::Value<TNat::AsType>> ShapedBuf<S> {
        pub fn reshape<S2>(self) -> ShapedBuf<S2>
        where
            S2: TList::Value<TNat::AsType>,
            /*[1*/Numel<S>: TNat::Value,
            Numel<S2>: TNat::Value,/*]*/
            /*[2*/Numel<S> := Numel<S2>,/*]*/
        {
            ShapedBuf {
                data: self.data,
                _shape: PhantomData,
            }
        }
    }
}
```

```rust,pane-rust
impl<S: TList::Value<TNat::AsType>> ShapedBuf<S> {
    pub fn reshape_plain<S2>(self) -> ShapedBuf<S2>
    where
        S2: TList::Value<TNat::AsType>,
        /*[1*/Numel<S>: TNat::Expr,
        Numel<S2>: TNat::Expr,/*]*/
        /*[2*/Numel<S>: IsDefEq<Numel<S2>>,/*]*/
        /*[3*/Dtt::Evaluator:
            Numel__CanCall<S> + Numel__CanCall<S2>,/*]*/
    {
        ShapedBuf {
            data: self.data,
            _shape: PhantomData,
        }
    }
}
```

```rust,pane-rust
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Four = TNat::lit!(4);
type S2x3 = TList::lit![TNat::AsType; Two, Three];
type S3x2 = TList::lit![TNat::AsType; Three, Two];
type S2x4 = TList::lit![TNat::AsType; Two, Four];

let buf = ShapedBuf::<S2x3>::zeros();
assert_eq!(buf.len(), 6);

// Zero-cost move: no runtime shape checks.
/*[4*/let reshaped: ShapedBuf<S3x2> =
    buf.reshape::<S3x2>();/*]*/
assert_eq!(reshaped.len(), 6);

// Rejected (E0271: 6 != 8):
// reshaped.reshape::<S2x4>();
```

</div>

Putting `impl` inside `du_t3::program!` lets you write plain `::Value` and `:=` bounds, which the macro lowers automatically to `::Expr`, `IsDefEq`, and `Dtt::Evaluator: Numel__CanCall<...>`.

---

## 4. Iterating with `cargo du-t3`

Run checks, tests, and ad-hoc type-level evaluation from your terminal:

```bash
$ cargo du-t3 check
$ cargo du-t3 test
$ cargo du-t3 eval "Numel<TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)]>"
du_t3::std::TNat::lit!(6) : du_t3::std::TNat::AsType
```

`eval` also accepts full `{ let ...; ... }` blocks:

```bash
$ cargo du-t3 eval "{ let A: TNat::Value = TNat::lit!(2); TNat::Add<A, TNat::lit!(3)> }"
du_t3::std::TNat::lit!(5) : du_t3::std::TNat::AsType
```

### What a `[dtt]` Error Looks Like

When you assert a false definitional equality (`2 + 3 == 4`), `cargo du-t3 check` normalizes both sides and folds `TNat` chains back into readable literals:

<div class="dtt-flow" data-preset="check" data-titles="Code|cargo du-t3 check" data-legend="1:LHS expression|2:RHS expected|3:Error location">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

/// Two plus three is not four, and `rustc` knows it.
pub fn arithmetic() {
    /*[3*/assert_defeq::<
        /*[1*/TNat::Add<TNat::lit!(2), TNat::lit!(3)>/*]*/,
        /*[2*/TNat::lit!(4)/*]*/,
    >()/*]*/;
}
```

```text,pane-dtt
error: [dtt] definitional equality failed: expected `/*[2*/du_t3::std::TNat::lit!(4)/*]*/`, found `/*[1*/du_t3::std::TNat::lit!(5)/*]*/`
 --> src/lib.rs:6:5
  |
6 |     /*[3*/assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>()/*]*/;
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = note: the normalized LHS and RHS are not equal

error: aborting due to 1 previous error
```

</div>

---

## Where to Go Next

- **[Mental Model: Traits as Dependent Types](mental-model.md)**: five concrete rules that prevent 95% of beginner mistakes.
- **[Part II — The `du_t3::program!` Language](../02-language/zenum.md)**: complete guide to `zenum`, `zstruct`, `zfn`, `decl zfn`, runtime interop, and `du_t3::std`.
- **[Part III — Patterns & Examples](../03-patterns-and-examples/patterns.md)**: see how `examples/tensor` and `examples/registry` scale these techniques to multi-file crates.
