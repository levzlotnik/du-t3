# Standard Library (`du_t3::std`) & Domain Macros

`du-t3` ships a practical, computation-focused standard library (`du_t3::std`) written entirely in `du_t3::program!`, plus module-attached `impl zenum|zstruct Dom { pub macro_rules! ... }` so your own domains can expose ergonomic, cross-crate literal syntax too.

---

## 1. Complete `du_t3::std` Domain Catalog

Enabled by default via the `std` feature on `du-t3`. Every domain uses a uniform **`T*` prefix** so `use du_t3::std::*;` **never shadows** Rust's prelude `Vec`, `Option`, `Result`, or `Ordering`.

| Domain | Constructors / Shape | Associated `zfn`s & Helpers |
|---|---|---|
| **`TBool`** | `True`, `False` | `Not`, `And`, `Or`, `If`, `IfType`; `Reify`, `to_bool` |
| **`TOrdering`** | `Less`, `Equal`, `Greater` | `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
| **`TNat`** | `Zero`, `Succ<N>` | `lit!(n)` (`0..=256`), `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
| **`TFin`** | `FZero<K>`, `FSucc<I>` (`: <N: TNat> -> Type`) | `lit!(i below n)` (compile-time check `i < n`); `Reify` (`INDEX`/`BOUND`), `to_usize`, `bound` |
| **`TOption<T>`** | `None<T>`, `Some<T, Val>` | `IsSome`, `UnwrapOr`, `Map` |
| **`TResult<T, E>`** | `Ok<T, E, Val>`, `Err<T, E, ErrVal>` | `IsOk`, `Map`, `MapErr` |
| **`TPair<A, B>`** | `zstruct` (`type Fst: OfType<A>; type Snd: OfType<B>;`) | `Swap`; `Data<A, B, I>` witness wrapper, `Fst<A, B, P>` / `Snd<A, B, P>` projections |
| **`TList<T>`** | `Nil<T>`, `Cons<T, Head, Tail>` | `lit![T; a, b, ...]`, `Append`, `Length`, `Snoc`, `Reverse`, `Map` |
| **`TVec<T>`** | `VNil<T>`, `VCons<T, Head, Tail>` (`: <N: TNat> -> Type`) | `lit![T; a, b, ...]`, `Append`, `Head`, `Tail`, `Zip`, `Snoc`, `Reverse`, `Index` (via `TFin`), `Map` |
| **`TFn`** | `decl zfn TFn { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;` | The unary function signature shared by every `Map` combinator |

All stdlib `lit!` macros are `$crate`-relative: `du_t3::std::TNat::lit!(4)`, `du_t3::std::TFin::lit!(2 below 5)`, `du_t3::std::TList::lit![...]`, and `du_t3::std::TVec::lit![...]` work from any downstream crate with zero constructor imports.

---

## 2. Leading Worked Examples Using `du_t3::std`

### Example 1 — `TNat`, `TBool` & `TOrdering` Arithmetic + Reification

```rust,compiles
du_t3::setup!();
use du_t3::std::*;

#[test]
fn nat_and_bool_operations() {
    type Three = TNat::lit!(3);
    type Five = TNat::lit!(5);

    assert_defeq::<TNat::Add<Three, Five>, TNat::lit!(8)>();
    assert_defeq::<TNat::Mul<Three, Five>, TNat::lit!(15)>();
    assert_defeq::<TNat::Sub<Five, Three>, TNat::lit!(2)>();
    assert_defeq::<TNat::Min<Three, Five>, Three>();
    assert_defeq::<TNat::Max<Three, Five>, Five>();
    assert_defeq::<TNat::Cmp<Three, Five>, TOrdering::Less>();
    assert_defeq::<TNat::Le<Three, Five>, TBool::True>();

    // Runtime `const` reification:
    assert_eq!(TNat::to_usize::<TNat::Add<Three, Five>>(), 8);
    assert!(TBool::to_bool::<TNat::Lt<Three, Five>>());
    assert_eq!(
        TOrdering::to_ordering::<TNat::Cmp<Three, Five>>(),
        core::cmp::Ordering::Less
    );
}
```

Note the **direct call syntax**: `TNat::Add<Three, Five>` — an unevaluated `Expr` that `HasEval` normalizes on demand; there is no separate call wrapper trait anymore.

### Example 2 — Length-Indexed `TVec` & Bounded `TFin` Indexing

```rust,compiles
du_t3::setup!();
use du_t3::std::*;

#[test]
fn tvec_and_tfin_operations() {
    type Two = TNat::lit!(2);
    type Three = TNat::lit!(3);
    type Four = TNat::lit!(4);
    type Five = TNat::lit!(5);

    type Left = TVec::lit![TNat::AsType; Two, Three];
    type Right = TVec::lit![TNat::AsType; Four, Five];

    // Append tracks lengths: 2 + 2 == 4!
    type Joined = TVec::Append<TNat::AsType, Left, Right>;
    assert_defeq::<Joined, TVec::lit![TNat::AsType; Two, Three, Four, Five]>();

    // Safe compile-time lookup by bounded `TFin` index (`2 below 4` -> `Four`):
    type Ix2 = TFin::lit!(2 below 4);
    assert_defeq::<TVec::Index<TNat::AsType, Joined, Ix2>, Four>();
    assert_eq!(TFin::to_usize::<Ix2>(), 2);
    assert_eq!(TFin::bound::<Ix2>(), 4);

    // Reverse preserves length:
    type Rev = TVec::Reverse<TNat::AsType, Left>;
    assert_defeq::<Rev, TVec::lit![TNat::AsType; Three, Two]>();
}
```

### Example 3 — `TOption`, `TResult`, `TPair` & the `Map` Combinators

Every `Map` combinator accepts a `du_t3::std::TFn` function handle. Attach a plain `zfn` once (see [Pi Signatures & Attachments](pi-and-attachments.md)) and reuse it across all five containers:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat, TOption, TResult, TPair, TBool, TVec};

du_t3::program! {
    use decl zfn TFn;
    use zfn TNat::Add;
    use zfn TBool::Not;

    zfn Double<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }

    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;

    /// Local wrapper around cross-crate `TBool::Not` (used by `MapErr` below).
    zfn FlipBool<B: TBool::Value>: TBool::Value {
        TBool::Not<B>
    }
    impl zfn TFn { A = TBool::AsType, B = TBool::AsType } for FlipBool<B>;
}

/// A plain-Rust witness for the pair `(1, True)`:
pub struct PairWitness;

impl TPair::Interface<TNat::AsType, TBool::AsType> for PairWitness {
    type Fst = TNat::lit!(1);
    type Snd = TBool::True;
}

#[test]
fn option_result_pair_operations() {
    type SomeTwo = TOption::Some<TNat::AsType, TNat::lit!(2)>;
    type NoNat = TOption::None<TNat::AsType>;

    assert_defeq::<TOption::IsSome<TNat::AsType, SomeTwo>, TBool::True>();
    assert_defeq::<
        TOption::UnwrapOr<TNat::AsType, SomeTwo, TNat::lit!(9)>,
        TNat::lit!(2),
    >();
    assert_defeq::<
        TOption::UnwrapOr<TNat::AsType, NoNat, TNat::lit!(9)>,
        TNat::lit!(9),
    >();

    type OkVal = TResult::Ok<TNat::AsType, TBool::AsType, TNat::lit!(7)>;
    assert_defeq::<
        TResult::IsOk<TNat::AsType, TBool::AsType, OkVal>,
        TBool::True,
    >();

    // Pairs: `Data` witness + projection + Swap (domain params come first):
    type P = TPair::Data<TNat::AsType, TBool::AsType, PairWitness>;
    assert_defeq::<TPair::Fst<TNat::AsType, TBool::AsType, P>, TNat::lit!(1)>();
    assert_defeq::<TPair::Snd<TNat::AsType, TBool::AsType, P>, TBool::True>();
    type Q = TPair::Swap<TNat::AsType, TBool::AsType, P>;
    assert_defeq::<TPair::Fst<TBool::AsType, TNat::AsType, Q>, TBool::True>();
    assert_defeq::<TPair::Snd<TBool::AsType, TNat::AsType, Q>, TNat::lit!(1)>();

    // The five Map combinators over the attached Double handle:
    type Dbl = TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>;

    assert_defeq::<
        TList::Map<
            TNat::AsType,
            TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
            TNat::AsType,
            Dbl,
        >,
        TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4)],
    >();
    assert_defeq::<
        TVec::Map<
            TNat::AsType,
            TVec::lit![TNat::AsType; TNat::lit!(3)],
            TNat::AsType,
            Dbl,
        >,
        TVec::lit![TNat::AsType; TNat::lit!(6)],
    >();
    assert_defeq::<
        TOption::Map<TNat::AsType, SomeTwo, TNat::AsType, Dbl>,
        TOption::Some<TNat::AsType, TNat::lit!(4)>,
    >();
    assert_defeq::<
        TResult::Map<TNat::AsType, TBool::AsType, OkVal, TNat::AsType, Dbl>,
        TResult::Ok<TNat::AsType, TBool::AsType, TNat::lit!(14)>,
    >();
    assert_defeq::<
        TResult::MapErr<
            TNat::AsType,
            TBool::AsType,
            TResult::Err<TNat::AsType, TBool::AsType, TBool::True>,
            TBool::AsType,
            TFn::Lambda<TBool::AsType, TBool::AsType, FlipBool__Lambda>,
        >,
        TResult::Err<TNat::AsType, TBool::AsType, TBool::False>,
    >();
}
```

(`FlipBool` is the local `TBool::Not` wrapper `zfn` from the attachment chapter.)

### Telescope-Order Cheatsheet

Associated `zfn` arguments follow a predictable order: **domain lifetimes → domain `: Type` parameters → operation `: Type` parameters → term parameters (`Self` in its declared position)**:

| Call | Meaning |
|---|---|
| `TNat::Add<A, B>` · `TNat::Cmp<A, B>` | receiver first |
| `TBool::Not<B>` · `TBool::And<A, B>` · `TBool::If<T, B, Then, Else>` · `TBool::IfType<B, Then, Else>` | |
| `TOrdering::IsLess<O>` · `TOrdering::Reverse<O>` | |
| `TList::Append<T, L1, L2>` · `TList::Length<T, L>` · `TList::Snoc<T, L, X>` · `TList::Reverse<T, L>` · `TList::Map<T, L, U, F>` | domain `T`, then `Self = L`, then op params |
| `TVec::Append<T, V1, V2>` · `TVec::Head<T, K, V>` · `TVec::Tail<T, K, V>` · `TVec::Zip<T, U, V2, V>` · `TVec::Index<T, V, I>` · `TVec::Snoc<T, V, X>` · `TVec::Reverse<T, V>` · `TVec::Map<T, V, U, F>` | `Self` sits where declared (`Zip` declares it last) |
| `TOption::IsSome<T, O>` · `TOption::UnwrapOr<T, O, D>` · `TOption::Map<T, O, U, F>` | |
| `TResult::IsOk<T, E, R>` · `TResult::Map<T, E, R, U, F>` · `TResult::MapErr<T, E, R, E2, F>` | |
| `TPair::Swap<A, B, P>` · `TPair::Fst<A, B, P>` · `TPair::Snd<A, B, P>` | `Data<A, B, I>` wraps a witness |

> **Gating a partial trait `impl` with `TOption`:** In Rust trait `impl`s (like `impl<A, B> Mul<Qty<B>> for Qty<A>`), adding an extra `Out` generic for `Eval<MulUnit<A, B>> = TOption::Some<Measure::AsType, Out>` triggers `E0207` (unconstrained parameter). Instead, gate with `TOption::IsSome<Measure::AsType, MulUnit<A, B>> := TBool::True` and project `type Output = Qty<Eval<TOption::UnwrapOr<Measure::AsType, MulUnit<A, B>, Measure::Meter>>>;` (bounding both `TOption::UnwrapOr<...>: OfType<Measure::AsType>` and `Eval<TOption::UnwrapOr<...>>: Measure::Value`).

> **Bind `lit!` macros to `type` aliases before nesting at the end of `<...>`**: writing `type Two = TNat::lit!(2);` and passing `Two` avoids Rust macro-token boundary quirks before a closing `>`.

---

## 3. Authoring Custom Domain Macros (`impl zenum|zstruct Dom { pub macro_rules! ... }`)

Any `zenum` or `zstruct` can attach custom `macro_rules!` helpers inside `impl zenum Dom { ... }` / `impl zstruct Dom { ... }` in the same `du_t3::program!` block. Always use **`$crate::...` paths** so downstream crates can invoke `your_crate::Dom::lit!(...)` with zero imports!

### Example 4 — Custom Peano `lit!` Using `du_t3::builtin_nat_lit!`

```rust,compiles
pub mod fuel {
    du_t3::setup!();

    du_t3::program! {
        zenum Fuel {
            Empty,
            Tick<F: Fuel::Value>,
        }

        impl zenum Fuel {
            /// Cross-crate public macro attached to `Fuel::lit!(n)`.
            pub macro_rules! lit {
                ($n:literal) => {
                    ::du_t3::builtin_nat_lit!(
                        $n,
                        $crate::fuel::Fuel::Empty,
                        $crate::fuel::Fuel::Tick
                    )
                };
            }

            /// Pass-through Rust `Reify` trait emitted directly inside `pub mod Fuel`.
            pub trait Reify {
                const VALUE: usize;
            }
            impl Reify for Empty {
                const VALUE: usize = 0;
            }
            impl<F: Fuel::Value + Reify> Reify for Tick<F> {
                const VALUE: usize = 1 + F::VALUE;
            }
            pub const fn to_usize<F: Fuel::Value + Reify>() -> usize {
                F::VALUE
            }
        }
    }

    #[test]
    fn custom_domain_macro_and_passthrough() {
        assert_eq!(Fuel::to_usize::<Fuel::lit!(4)>(), 4);
    }
}
```

(The `$crate::fuel::Fuel::...` path points at wherever `Fuel` is emitted in your crate — the registry's `row![]` builder uses `$crate::storage::Row::...` the same way.)

### Example 5 — Custom Bounded-Index Macro With Domain-Specific Validation

You can also validate invariants directly inside `pub macro_rules!` — for instance rejecting `Size::lit!(0)` at macro-expansion time (from `examples/tensor/src/size.rs`):

```rust,compiles
impl zenum Size {
    pub macro_rules! lit {
        (0) => {
            compile_error!(
                "tensor dimension Size must be >= 1; zero-sized dimensions are unrepresentable"
            )
        };
        (1) => { $crate::size::Size::One };
        (2) => { $crate::size::Size::Succ<$crate::size::Size::lit!(1)> };
        /* ... */
    }
}
```

### How `pub macro_rules!` Works Cross-Crate

Because Rust forbids `#[macro_export]` inside nested modules without polluting crate-root names, `du_t3::program!` emits a `#[doc(hidden)] #[macro_export]` macro with a collision-free hashed name `__du_t3_<Dom>_<name>_<hash>` defined inside `pub mod Dom` and re-exported from the crate root. Two domains in the same crate can both define `pub macro_rules! lit` with zero name collisions.

---

## 4. The Expansion-Order Contract: Where Domain Macros Work

`du_t3::program!` is itself a proc-macro: it receives **raw, unexpanded tokens**, and `macro_rules!` invocations inside it are **never expanded by `program!`** — they are forwarded opaquely into the emitted Rust, where `rustc`'s macro expander runs before type checking. This yields a precise two-zone contract:

### Zone A — Outside `du_t3::program!`: macros work everywhere

Attached macros are ordinary `macro_rules!` re-exports: they expand in **any** type or term position — constructor paths, `zfn` calls, generic arguments, and bounds:

```rust,compiles
pub mod exprdemo {
    du_t3::setup!();
    use du_t3::std::{TBool, TNat};

    /// Single-bit literal helper (`1` = `True`, `0` = `False`).
    macro_rules! tbit {
        (0) => { TBool::False };
        (1) => { TBool::True };
    }

    /// 2-bit LSB-first pair literal.
    macro_rules! tpair2 {
        ($b0:tt, $b1:tt) => {
            $crate::exprdemo::Bits::Pair<tbit!($b0), tbit!($b1)>
        };
    }

    du_t3::program! {
        use zfn TNat::Add;

        zenum Bits {
            Zero,
            Pair<B0: TBool::Value, B1: TBool::Value>,
        }

        /// A `zfn` whose body uses the macro in a `let` RHS:
        zfn CountBits<B: Bits::Value>: TNat::Value {
            let _Pair: Bits::Value = tpair2!(1, 0);
            Add<TNat::Zero, TNat::Succ<TNat::Zero>>
        }
    }

    #[test]
    fn macros_work_inside_and_outside_program() {
        // Zone B (inside `program!`-emitted code): closed constructor/literal
        // terms in `let` RHS, call arguments, ATB index positions, and type
        // aliases all work — rustc expands them after `program!` forwarded them:
        type InAlias = tpair2!(1, 0);
        assert_defeq::<InAlias, Bits::Pair<TBool::True, TBool::False>>();
        assert_defeq::<CountBits<Bits::Zero>, TNat::Succ<TNat::Zero>>();

        // Zone A (outside `program!`): macros wrap constructors AND ordinary
        // Rust contexts alike:
        assert_defeq::<tpair2!(1, 1), Bits::Pair<TBool::True, TBool::True>>();
        fn needs_true<X: IsDefEq<TBool::True>>() {}
        needs_true::<tbit!(1)>();
    }
}
```

### Zone B — Inside `du_t3::program!`: closed constructor/literal terms only

Inside a `program!` block, a macro invocation works wherever `program!` forwards tokens opaquely into the emitted Rust **and** the expansion is a closed constructor/literal term the trait system can check: call arguments (`TNat::Add<TNat::lit!(1), N>`), `let` right-hand sides, ATB index equations (`N = TNat::lit!(3)`), `type` aliases, and inline `zstruct` literal fields.

Positions where `program!`'s own parser must interpret the tokens are **rejected at expansion time** — most notably match-arm patterns:

```rust,does_not_compile
du_t3::program! {
    zenum P { Zero, One }

    zfn Flip<M: P::Value>: P::Value {
        match M {
            pat!() => One,  // rejected: `program!` parses patterns itself
            One => Zero,
        }
    }
}
```

```text
error: du_t3::program!: expected `=` in `=>` of match arm
```

**Fix**: write constructor patterns explicitly (`P::Zero => One`); reserve macros for term/type positions.

---

## 5. Builtin Literal Proc-Macros (`du_t3::builtin_*`)

`du-t3` re-exports **ten** builtin literal proc-macros directly under `du_t3::*` (from `du-t3-builtins`). All are purely syntactic: they expand an integer literal into the nesting of constructor paths passed in as arguments, so they work for **any** domain — Peano, binary, octal, decimal, or hex — with no `du-t3` dependency of their own.

### Peano literals (2 macros)

- **`du_t3::builtin_nat_lit!(n, ZeroPath, SuccPath)`** — expands an unsuffixed non-negative literal `n` (`0..=256`) into `SuccPath<...<ZeroPath>>` (one `Succ` per unit). Negative, fractional, suffixed, non-literal, or larger values are rejected with a spanned `compile_error!`.
- **`du_t3::builtin_fin_lit!(i below n, FZeroPath, FSuccPath, ZeroPath, SuccPath)`** — expands `i below n` into `i` layers of `FSuccPath` around `FZeroPath<<n - i - 1> layers of SuccPath around ZeroPath>`, rejecting `i >= n` with a spanned `compile_error!`.

### Arbitrary-precision radix literals (8 macros)

All eight parse arbitrary-length unsuffixed integer literals in decimal, `0x`/`0X`, `0o`/`0O`, or `0b`/`0B` (with `_` separators) **up to 4096 bits using pure-Rust arbitrary-precision arithmetic (no `u128` cap)**, converting into the target base in **LSB-first constructor order**. The signed variants accept an optional leading `-` and normalize `-0` canonically to `<Zero>`.

| Macro | Signature | Digit constructors |
|---|---|---|
| `builtin_nn_bin_lit!` | `(n, Zero, Pos, One, X0, X1)` | Coq-style positives: `One`, `X0<P>`, `X1<P>` |
| `builtin_bin_lit!` | `(n, Zero, Pos, Neg, One, X0, X1)` | + `Neg<P>` for negative literals |
| `builtin_nn_hex_lit!` | `(n, Zero, Pos, Lead, Step, NzMod, DigitMod)` | `NzMod::X{1..F}`, `DigitMod::X{0..F}` |
| `builtin_hex_lit!` | `(n, Zero, Pos, Neg, Lead, Step, NzMod, DigitMod)` | + `Neg` |
| `builtin_nn_oct_lit!` | `(n, Zero, Pos, Lead, Step, NzMod, DigitMod)` | `NzMod::O{1..7}`, `DigitMod::O{0..7}` |
| `builtin_oct_lit!` | `(n, Zero, Pos, Neg, Lead, Step, NzMod, DigitMod)` | + `Neg` |
| `builtin_nn_dec_lit!` | `(n, Zero, Pos, Lead, Step, NzMod, DigitMod)` | `NzMod::D{1..9}`, `DigitMod::D{0..9}` |
| `builtin_dec_lit!` | `(n, Zero, Pos, Neg, Lead, Step, NzMod, DigitMod)` | + `Neg` |

For the positional radices, `Lead<D>` wraps the most-significant digit and `Step<D, H>` each following (less-significant) digit; the `NzMod` module supplies non-zero digits (`X1`..`XF` / `O1`..`O7` / `D1`..`D9`) and the `DigitMod` module all digits.

```rust,compiles
du_t3::setup!();

struct Zero;
struct Pos<P>(core::marker::PhantomData<P>);
struct Neg<P>(core::marker::PhantomData<P>);
struct One;
struct X0<P>(core::marker::PhantomData<P>);
struct X1<P>(core::marker::PhantomData<P>);
struct Lead<D>(core::marker::PhantomData<D>);
struct Step<D, H>(core::marker::PhantomData<(D, H)>);
mod HNz { pub struct X1; pub struct XF; }
mod HD { pub struct X0; pub struct X2; pub struct XA; pub struct XF; }

trait Same<T> {}
impl<T> Same<T> for T {}
fn check<A: Same<B>, B>() {}

#[test]
fn radix_macros_expand_arbitrary_precision() {
    type Ten = du_t3::builtin_nn_bin_lit!(10, Zero, Pos, One, X0, X1);
    type NegTen = du_t3::builtin_bin_lit!(-0b1010, Zero, Pos, Neg, One, X0, X1);
    type NegZero = du_t3::builtin_bin_lit!(-0, Zero, Pos, Neg, One, X0, X1);
    check::<Ten, Pos<X0<X1<X0<One>>>>>();
    check::<NegTen, Neg<X0<X1<X0<One>>>>>();
    check::<NegZero, Zero>();

    type Hex1A2 = du_t3::builtin_nn_hex_lit!(0x1A2, Zero, Pos, Lead, Step, HNz, HD);
    type NegFF = du_t3::builtin_hex_lit!(-255, Zero, Pos, Neg, Lead, Step, HNz, HD);
    check::<Hex1A2, Pos<Step<HD::X2, Step<HD::XA, Lead<HNz::X1>>>>>();
    check::<NegFF, Neg<Step<HD::XF, Lead<HNz::XF>>>>();
}
```

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Out-of-Bounds `TFin::lit!`

```rust,does_not_compile
type Bad = TFin::lit!(5 below 5);
```

```text
error: du_t3::builtin_fin_lit!: Fin literal index 5 must be strictly below bound 5
```

### Mistake 2 — `TNat::lit!` Above the Maximum Depth (`256`)

```rust,does_not_compile
type TooBig = TNat::lit!(257);
```

```text
error: du_t3::builtin_nat_lit!: the literal `257` is too large; the supported maximum is `256`
```

For values above 256, use the arbitrary-precision `du_t3::builtin_dec_lit!` / `builtin_nn_dec_lit!` family with your own digit constructors (section 5), or compose `TNat::lit!(256)` with `TNat::Add`.

### Mistake 3 — Using `Self` Outside `impl zenum|zstruct Dom`

```rust,does_not_compile
zfn Identity<Self>: TNat::Value { Self }
```

`du_t3::program!` rejects this at macro-expansion time (`Self` is only valid inside `impl zenum|zstruct Dom { ... }`, where it expands to `__Self: Dom::Value<...>`).