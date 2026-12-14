# Standard Library (`du_t3::std`) & Domain Macros

`du-t3` ships a practical, computation-focused standard library (`du_t3::std`) written entirely in `du_t3::program!`, plus module-attached `impl Dom { pub macro_rules! ... }` so your own domains can expose ergonomic, cross-crate literal syntax too.

---

## 1. Complete `du_t3::std` Domain Catalog

Enabled by default via the `std` feature on `du-t3`. Every domain uses a uniform **`T*` prefix** so `use du_t3::std::*;` **never shadows** Rust's prelude `Vec`, `Option`, `Result`, or `Ordering`.

| Domain | Constructors / Shape | Associated `zfn`s & Helpers |
|---|---|---|
| **`TBool`** | `True`, `False` | `Not`, `And`, `Or`, `If`, `IfType`; `Reify`, `to_bool` |
| **`TOrdering`** | `Less`, `Equal`, `Greater` | `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
| **`TNat`** | `Zero`, `Succ<N>` | `lit!(n)` (`0..=256`), `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
| **`TFin`** | `FZero<K>`, `FSucc<K, Prev>` (`: <N: TNat> -> Type`) | `lit!(i below n)` (compile-time check `i < n`); `Reify`, `to_usize`, `bound` |
| **`TOption<T>`** | `None<T>`, `Some<T, V>` | `IsSome`, `Map`, `UnwrapOr` |
| **`TResult<T, E>`** | `Ok<T, E, V>`, `Err<T, E, ErrV>` | `IsOk`, `Map`, `MapErr` |
| **`TPair<A, B>`** | `zstruct` (`type Fst: TypeCheck<A>; type Snd: TypeCheck<B>;`) | `Fst<P>`, `Snd<P>`, `Swap` |
| **`TList<T>`** | `Nil<T>`, `Cons<T, Head, Tail>` | `lit![T; a, b, ...]`, `Append`, `Length`, `Map`, `Snoc`, `Reverse` |
| **`TVec<T>`** | `VNil<T>`, `VCons<T, K, Head, Tail>` (`: <N: TNat> -> Type`) | `lit![T; a, b, ...]`, `Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`, `Index` (via `TFin`) |
| **`TFn<A, B>`** | `decl zfn TFn<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;` | Shared signature accepted by `TOption::Map`, `TResult::Map`, `TList::Map`, `TVec::Map` |

---

## 2. Leading Worked Examples Using `du_t3::std`

### Example 1 — `TNat`, `TBool` & `TOrdering` Arithmetic + Reification

```rust,compiles
du_t3::setup!();
use du_t3::std::*;

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

#[test]
fn nat_and_bool_operations() {
    type Three = TNat::lit!(3);
    type Five = TNat::lit!(5);

    assert_defeq::<TNat::Add::Call<Three, Five>, TNat::lit!(8)>();
    assert_defeq::<TNat::Mul::Call<Three, Five>, TNat::lit!(15)>();
    assert_defeq::<TNat::Sub::Call<Five, Three>, TNat::lit!(2)>();
    assert_defeq::<TNat::Min::Call<Three, Five>, Three>();
    assert_defeq::<TNat::Max::Call<Three, Five>, Five>();
    assert_defeq::<TNat::Cmp::Call<Three, Five>, TOrdering::Less>();
    assert_defeq::<TNat::Le::Call<Three, Five>, TBool::True>();

    // Runtime `const` reification:
    assert_eq!(TNat::to_usize::<TNat::Add::Call<Three, Five>>(), 8);
    assert!(TBool::to_bool::<TNat::Lt::Call<Three, Five>>());
    assert_eq!(TOrdering::to_ordering::<TNat::Cmp::Call<Three, Five>>(), core::cmp::Ordering::Less);
}
```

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

    type Left  = TVec::lit![TNat::AsType; Two, Three];
    type Right = TVec::lit![TNat::AsType; Four, Five];

    // Append tracks lengths: 2 + 2 == 4!
    type Joined = TVec::Append::Call<TNat::AsType, Left, Right>;
    assert_defeq::<Joined, TVec::lit![TNat::AsType; Two, Three, Four, Five]>();

    // Safe compile-time lookup by bounded `TFin` index (`2 below 4` -> `Four`):
    type Ix2 = TFin::lit!(2 below 4);
    assert_defeq::<TVec::Index::Call<TNat::AsType, Joined, Ix2>, Four>();
    assert_eq!(TFin::to_usize::<Ix2>(), 2);
    assert_eq!(TFin::bound::<Ix2>(), 4);

    // Reverse preserves length:
    type Rev = TVec::Reverse::Call<TNat::AsType, Left>;
    assert_defeq::<Rev, TVec::lit![TNat::AsType; Three, Two]>();
}
```

### Example 3 — `TOption`, `TResult` & `TPair`

```rust,compiles
du_t3::setup!();
use du_t3::std::*;

#[test]
fn option_result_pair_operations() {
    type SomeTwo = TOption::Some<TNat::AsType, TNat::lit!(2)>;
    type NoNat   = TOption::None<TNat::AsType>;

    assert_defeq::<TOption::IsSome::Call<TNat::AsType, SomeTwo>, TBool::True>();
    assert_defeq::<TOption::UnwrapOr::Call<TNat::AsType, SomeTwo, TNat::lit!(9)>, TNat::lit!(2)>();
    assert_defeq::<TOption::UnwrapOr::Call<TNat::AsType, NoNat, TNat::lit!(9)>, TNat::lit!(9)>();

    type P = TPair::AsTrait<TNat::AsType, TBool::AsType>;
    type OkVal = TResult::Ok<TNat::AsType, TBool::AsType, TNat::lit!(7)>;
    assert_defeq::<TResult::IsOk::Call<TNat::AsType, TBool::AsType, OkVal>, TBool::True>();
}
```

### Practical Call Notes

1. **Bind `lit!` macros to `type` aliases before nesting at the end of `<...>`**: Writing `type Two = TNat::lit!(2);` and passing `Two` avoids Rust macro-token boundary quirks before a closing `>`.
2. **All stdlib `lit!` macros are `$crate`-relative**: `du_t3::std::TNat::lit!(4)`, `du_t3::std::TFin::lit!(2 below 5)`, `du_t3::std::TList::lit![...]`, and `du_t3::std::TVec::lit![...]` work from any downstream crate with zero constructor imports.
3. **Telescope-order cheatsheet**:
   - `TNat::Add::Call<A, B>`
   - `TList::Append::Call<T, L1, L2>` · `TList::Map::Call<T, U, F, L>`
   - `TVec::Append::Call<T, V1, V2>` · `TVec::Index::Call<T, V, I>` · `TVec::Zip::Call<T, U, V2, V1>` · `TVec::Map::Call<T, U, F, V>`

---

## 3. Authoring Custom Domain Macros (`impl Dom { pub macro_rules! ... }`)

Any `zenum` or `zstruct` can attach custom `macro_rules!` helpers inside `impl Dom { ... }` in the same `du_t3::program!` block. Always use **`$crate::...` paths** so downstream crates can invoke `your_crate::Dom::lit!(...)` with zero imports!

### Example 4 — Custom Peano `lit!` Using `du_t3::builtin_nat_lit!`

```rust,compiles
du_t3::setup!();

du_t3::program! {
    zenum Fuel {
        Empty,
        Tick<F: Fuel::AsTrait>,
    }

    impl Fuel {
        /// Cross-crate public macro attached to `Fuel::lit!(n)`.
        pub macro_rules! lit {
            ($n:literal) => {
                ::du_t3::builtin_nat_lit!($n, $crate::Fuel::Empty, $crate::Fuel::Tick)
            };
        }

        /// Pass-through Rust `Reify` trait emitted directly inside `pub mod Fuel`.
        pub trait Reify {
            const VALUE: usize;
        }
        impl Reify for Empty {
            const VALUE: usize = 0;
        }
        impl<F: Fuel::AsTrait + Reify> Reify for Tick<F> {
            const VALUE: usize = 1 + F::VALUE;
        }
        pub const fn to_usize<F: Fuel::AsTrait + Reify>() -> usize {
            F::VALUE
        }
    }
}
```

### Example 5 — Custom Bounded-Index Macro With Domain-Specific Validation

You can also validate invariants directly inside `pub macro_rules!` — for instance rejecting `Size::lit!(0)` at macro-expansion time (from `examples/tensor/src/size.rs`):

```rust,compiles
impl Size {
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

Because Rust forbids `#[macro_export]` inside nested modules without polluting crate-root names, `du_t3::program!` emits a `#[doc(hidden)] #[macro_export]` macro with a collision-free hashed name `__du_t3_<Dom>_<name>_<hash>` and re-exports it inside `pub mod Dom` as `pub use $crate::__du_t3_<Dom>_<name>_<hash> as name;`. Two domains in the same crate can both define `pub macro_rules! lit` with zero name collisions!

### Builtin Literal Proc-Macros (`du_t3::builtin_*`)

- **`::du_t3::builtin_nat_lit!(n, ZeroPath, SuccPath)`** — expands decimal/hex/octal/binary `n` (`0..=256`) into nested `SuccPath<...ZeroPath>`.
- **`::du_t3::builtin_fin_lit!(i below n, FZeroPath, FSuccPath, ZeroPath, SuccPath)`** — expands `i below n` into a `Fin` term of bound `n`, rejecting `i >= n` with a spanned `compile_error!`.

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

### Mistake 3 — Using `Self` Outside `impl Dom`

```rust,does_not_compile
zfn Identity<Self>: TNat::AsTrait { Self }
```

`du_t3::program!` rejects this at macro-expansion time (`Self` is only valid inside `impl Dom { ... }`).
