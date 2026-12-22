# Your First `du_t3::program!`

This walkthrough takes you from a tiny Peano-number example to an indexed vector GADT and a zero-overhead runtime record — testing both **passing** invariants and **compile-time rejections** along the way.

---

## Example 1 — An Inductive Domain, a Literal Macro, and Structural Recursion

Drop this into `src/lib.rs`:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::Value>,
    }

    /// Operations and a custom literal macro attached directly to `Nat`.
    impl Nat {
        /// Expands `Nat::lit!(3)` into `Nat::Succ<Nat::Succ<Nat::Succ<Nat::Zero>>>`.
        pub macro_rules! lit {
            ($n:literal) => {
                ::du_t3::builtin_nat_lit!($n, $crate::Nat::Zero, $crate::Nat::Succ)
            };
        }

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

/// Compile-time definitional equality check (erases to 0 instructions at runtime).
pub fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

#[test]
fn peano_arithmetic_holds_at_compile_time() {
    type Two = Nat::lit!(2);
    type Three = Nat::lit!(3);
    type Five = Nat::lit!(5);
    type Six = Nat::lit!(6);

    assert_defeq::<Nat::Add<Two, Three>, Five>();
    assert_defeq::<Nat::Mul<Two, Three>, Six>();
}
```

### What Just Happened?

1. **`zenum Nat`** emitted `pub mod Nat` containing the reflected type former `Nat::AsType`, the three colour judgements `Nat::Term` / `Nat::Value` / `Nat::Canonical`, the constructors `Nat::Zero` and `Nat::Succ<N>`, and the structural eliminator lowered by `match`.
2. **`impl Nat { ... }`** attached `Nat::lit!`, `Nat::Add`, and `Nat::Mul` directly inside `pub mod Nat`. Inside `Add` and `Mul`, `Self` is sugar for the receiver parameter `__Self: Nat::Value`; sibling clause-functions are called through their domain path (`Nat::Add<...>`).
3. **`Nat::Add<Two, Three>`** is the direct call: an unevaluated expression that `HasEval` normalizes on demand. **`assert_defeq`** asked `rustc`'s trait solver to normalize both sides via `Eval` and verify they reduce to the exact same Rust type.

---

## Example 2 — Adding a Length-Indexed Vector & Safe `Head`

In practice, you rarely need to redefine `Nat` — `du_t3::std` already provides `TNat`, `TBool`, `TFin`, `TVec`, `TList`, `TOption`, `TResult`, `TPair`, `TOrdering`, and `TFn`. Let's use `TNat` and `TVec` to write a **total, panic-free `Head`** and **`Repeat`** function:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Extract the first element of a non-empty vector (`N = Succ<K>`).
    /// Calling `SafeHead` on `VNil` is a compile-time error!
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

pub fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

#[test]
fn indexed_vectors_check_length_at_compile_time() {
    type ThreeOnes = Repeat<TNat::AsType, TNat::lit!(3), TNat::lit!(1)>;
    type Expected = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(1), TNat::lit!(1)];
    assert_defeq::<ThreeOnes, Expected>();

    type First = SafeHead<TNat::AsType, TNat::lit!(2), ThreeOnes>;
    assert_defeq::<First, TNat::lit!(1)>();
}
```

Watch what happens if you try to call `SafeHead` on an empty vector `TVec::VNil<TNat::AsType>`:

```rust,does_not_compile
type Impossible = SafeHead<TNat::AsType, TNat::Zero, TVec::VNil<TNat::AsType>>;
```

`rustc` rejects it immediately with **`E0271`**: `VNil` fixes `N = TNat::Zero`, which cannot unify with `TNat::Succ<TNat::Zero>`. The `VNil<T> => !` arm never needs a dummy value or runtime panic!

---

## Example 3 — Bridging Type-Level Invariants Into Zero-Cost Runtime Rust

Now let's connect a compile-time `TList<TNat>` tensor shape to a real runtime `Vec<f32>` buffer so reshaping `2 × 3` into `3 × 2` is a zero-cost move while reshaping `2 × 3` into `2 × 4` fails to compile:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TList, TNat};
use core::marker::PhantomData;

du_t3::program! {
    use zfn TNat::Mul;

    /// Product of every dimension in a type-level shape list.
    zfn Numel<S: TList::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TList::intro::*;
        match S {
            Nil<TNat::AsType> => TNat::lit!(1),
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                TNat::Mul<Head, Numel<Tail>>,
        }
    }
}

/// Runtime buffer carrying its shape `S` solely in the type system.
pub struct ShapedBuf<S: TList::Value<TNat::AsType>> {
    data: Vec<f32>,
    _shape: PhantomData<S>,
}

impl<S: TList::Value<TNat::AsType>> ShapedBuf<S> {
    /// Allocate a zero-filled buffer of exact length `Numel<S>`.
    pub fn zeros() -> Self
    where
        Dtt::Evaluator: Numel__CanCall<Eval<S>>,
        Eval<Numel<S>>: TNat::Reify,
    {
        Self {
            data: vec![0.0; TNat::to_usize::<Numel<S>>()],
            _shape: PhantomData,
        }
    }

    /// Zero-copy reshape: compiles ONLY when `Numel<S> == Numel<S2>` definitionally!
    pub fn reshape<S2>(self) -> ShapedBuf<S2>
    where
        S2: TList::Value<TNat::AsType>,
        Dtt::Evaluator: Numel__CanCall<Eval<S>> + Numel__CanCall<Eval<S2>>,
        Numel<S>: IsDefEq<Numel<S2>>,
    {
        ShapedBuf {
            data: self.data,
            _shape: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }
}

#[test]
fn zero_copy_reshape_checked_at_compile_time() {
    type Two = TNat::lit!(2);
    type Three = TNat::lit!(3);
    type S2x3 = TList::lit![TNat::AsType; Two, Three];
    type S3x2 = TList::lit![TNat::AsType; Three, Two];

    let buf = ShapedBuf::<S2x3>::zeros();
    assert_eq!(buf.len(), 6);

    // Compiles to a zero-cost move — zero runtime shape checks!
    let reshaped: ShapedBuf<S3x2> = buf.reshape::<S3x2>();
    assert_eq!(reshaped.len(), 6);
}
```

And trying to reshape `2 × 3` into `2 × 4` never compiles:

```rust,does_not_compile
type Four = TNat::lit!(4);
type S2x4 = TList::lit![TNat::AsType; Two, Four];

let bad = ShapedBuf::<S2x3>::zeros().reshape::<S2x4>(); // E0271: 6 != 8!
```

Plain Rust generic functions reach clause-functions through the sealed computation singleton: `Dtt::Evaluator: Numel__CanCall<Eval<S>>` is the callability precondition, and `Eval<Numel<S>>` is the evaluated normal form.

---

## 4. Iterating with `cargo du-t3`

Run verification, tests, and ad-hoc expression evaluation from your terminal:

```bash
$ cargo du-t3 check
$ cargo du-t3 test
$ cargo du-t3 eval "Numel<TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)]>"
du_t3::std::TNat::lit!(6) : du_t3::std::TNat::AsType
```

You can even evaluate full `{ let ...; ... }` surface blocks on the fly:

```bash
$ cargo du-t3 eval "{ let A: TNat::Value = TNat::lit!(2); TNat::Add<A, TNat::lit!(3)> }"
du_t3::std::TNat::lit!(5) : du_t3::std::TNat::AsType
```

### What a `[dtt]` Error Looks Like

Assert a false definitional equality (`2 + 3 == 4`):

```rust,does_not_compile
pub fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>();
```

Under `cargo du-t3 check`, Phase 2B normalizes both sides and folds `TNat` chains into readable literals:

```text
error: [dtt] definitional equality failed: expected `du_t3::std::TNat::lit!(4)`, found `du_t3::std::TNat::lit!(5)`
  --> src/lib.rs:42:5
   |
42 |     assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>();
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: the normalized LHS and RHS under `HasEval::__NF` are not equal

error: aborting due to 1 previous error
```

---

## Where to Go Next

- **[Mental Model: Traits as Dependent Types](mental-model.md)** — five concrete rules that prevent 95% of beginner mistakes.
- **[Part II — The `du_t3::program!` Language](../02-language/zenum.md)** — complete guide to `zenum`, `zstruct`, `zfn`, `decl zfn`, runtime interop, and `du_t3::std`.
- **[Part III — Practical Patterns & Flagship Showcases](../03-patterns-and-examples/patterns.md)** — see how `examples/tensor` and `examples/registry` scale these exact techniques to multi-file crates.