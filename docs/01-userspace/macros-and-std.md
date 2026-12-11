# Domain Macros & `du_t3::std`

`du-t3` ships a practical, computation-focused standard library (`du_t3::std`) written entirely in `du_t3::program!`, plus module-attached `impl Dom { pub macro_rules! ... }` so your own domains can expose ergonomic literal syntax too.

---

## 1. The Standard Library (`du_t3::std`)

Enabled by default via the `std` feature on `du-t3`. Every domain uses a uniform **`T*` prefix** so `use du_t3::std::*;` **never shadows** Rust's prelude `Vec`, `Option`, `Result`, or `Ordering`.

| Domain | Constructors / Shape | Associated `zfn`s & Helpers |
|---|---|---|
| **`TBool`** | `True`, `False` | `Not`, `And`, `Or`, `If`, `IfType`; `Reify`, `to_bool` |
| **`TOrdering`** | `Less`, `Equal`, `Greater` | `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
| **`TNat`** | `Zero`, `Succ<N>` | `lit!(n)` (up to `256`), `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
| **`TFin`** | `FZero<K>`, `FSucc<K, Prev>` (`: <N: TNat> -> Type`) | `lit!(i below n)` (compile-time check `i < n`); `Reify`, `to_usize`, `bound` |
| **`TOption<T>`** | `None<T>`, `Some<T, V>` | `IsSome`, `Map`, `UnwrapOr` |
| **`TResult<T, E>`** | `Ok<T, E, V>`, `Err<T, E, ErrV>` | `IsOk`, `Map`, `MapErr` |
| **`TPair<A, B>`** | `zstruct` (`type Fst: TypeCheck<A>; type Snd: TypeCheck<B>;`) | `Fst<P>`, `Snd<P>`, `Swap` |
| **`TList<T>`** | `Nil<T>`, `Cons<T, Head, Tail>` | `lit![T; a, b, ...]`, `Append`, `Length`, `Map`, `Snoc`, `Reverse` |
| **`TVec<T>`** | `VNil<T>`, `VCons<T, K, Head, Tail>` (`: <N: TNat> -> Type`) | `lit![T; a, b, ...]`, `Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`, `Index` (via `TFin`) |
| **`TFn<A, B>`** | `decl zfn TFn<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;` | Shared signature accepted by `TOption::Map`, `TResult::Map`, `TList::Map`, `TVec::Map` |

### Practical Call Notes

1. **Bind `lit!` macros to `type` aliases before nesting at the end of `<...>`**: Rust's parser rejects a macro invocation immediately followed by `>` as the last generic argument of an outer type (`Outer<TNat::lit!(2)>` can hit `>>` tokenization issues in some positions). Writing `type Two = TNat::lit!(2);` and passing `Two` always parses cleanly.
2. **All stdlib `lit!` macros are `$crate`-relative**: `du_t3::std::TNat::lit!(4)`, `du_t3::std::TFin::lit!(2 below 5)`, `du_t3::std::TList::lit![TNat::AsType; TNat::Zero, TNat::lit!(1)]`, and `du_t3::std::TVec::lit![...]` work from any downstream crate with zero constructor imports.
3. **Telescope order for associated `zfn`s**: domain `: Type` parameters come first, then operation `: Type` parameters, then term arguments (including the `Self` receiver in its declared position):
   - `TNat::Add::Call<A, B>`
   - `TList::Append::Call<T, L1, L2>`
   - `TList::Map::Call<T, U, F, L>`
   - `TVec::Index::Call<T, V, I>`
   - `TVec::Zip::Call<T, U, V2, V1>`
4. **Checking results (`TypeCheck<T>`) vs. domain `AsTrait`**: `TBool::If` and `TPair::Fst`/`Snd` return `TypeCheck<T>` (because they are polymorphic in `T: Type`). If your function must return `Dom::AsTrait<...>`, `match` directly on the boolean/pair instead of routing through `TBool::If`.

---

## 2. Attaching Custom Macros & Rust Items (`impl Dom { ... }`)

Any `zenum` or `zstruct` declared in a `du_t3::program!` block can collect one or more `impl Dom { ... }` blocks in that same `program!` invocation:

```rust
du_t3::setup!();

du_t3::program! {
    zenum Peano {
        Z,
        S<N: Peano::AsTrait>,
    }

    impl Peano {
        /// Cross-crate public macro attached to `Peano::lit!(...)`.
        pub macro_rules! lit {
            ($n:literal) => {
                ::du_t3::builtin_nat_lit!($n, $crate::Peano::Z, $crate::Peano::S)
            };
        }

        /// Ordinary Rust trait & impls emitted directly inside `pub mod Peano`.
        pub trait Reify {
            const VALUE: usize;
        }
        impl Reify for Z {
            const VALUE: usize = 0;
        }
        impl<N: Peano::AsTrait + Reify> Reify for S<N> {
            const VALUE: usize = 1 + N::VALUE;
        }
        pub const fn to_usize<N: Peano::AsTrait + Reify>() -> usize {
            N::VALUE
        }
    }
}
```

### How `pub macro_rules!` Works Cross-Crate

Because Rust does not allow `#[macro_export]` inside nested modules without polluting crate-root names, `du_t3::program!` automatically emits a `#[doc(hidden)] #[macro_export]` macro with a disambiguated name `__du_t3_<Dom>_<name>_<hash>` and re-exports it inside `pub mod Dom` as `pub use ... as name;`. Downstream crates simply call `my_crate::Peano::lit!(3)`.

### Builtin Literal Proc-Macros (`du_t3::builtin_*`)

`du-t3` re-exports two zero-`syn` proc-macros from `du-t3-builtins` specifically for building custom `lit!` macros:
- **`::du_t3::builtin_nat_lit!(n, ZeroPath, SuccPath)`** — expands decimal integer `n` (`0..=256`) into nested `SuccPath<...ZeroPath>`.
- **`::du_t3::builtin_fin_lit!(i below n, FZeroPath, FSuccPath, ZeroPath, SuccPath)`** — expands `i below n` into a `Fin` term of bound `n`, rejecting `i >= n` with a spanned `compile_error!`.

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Out-of-Bounds `TFin::lit!`

```rust
/// Does NOT compile: index 5 is not strictly below bound 5.
type Bad = TFin::lit!(5 below 5);
```

```text
error: du_t3::builtin_fin_lit!: Fin literal index 5 must be strictly below bound 5
```

**Valid**: `TFin::lit!(0 below 5)` through `TFin::lit!(4 below 5)`.

### Mistake 2 — `TNat::lit!` Above the Maximum Depth (`256`)

```rust
/// Does NOT compile: Peano depth is capped at 256 to protect solver recursion limits.
type TooBig = TNat::lit!(257);
```

```text
error: du_t3::builtin_nat_lit!: the literal `257` is too large; the supported maximum is `256`
```

### Mistake 3 — Using `Self` Outside `impl Dom`, or Shadowing an `impl` Parameter

```rust
/// Does NOT compile: `Self` only exists inside `impl Dom { ... }`.
zfn Identity<Self>: Nat::AsTrait { Self }
```

```text
error: du_t3::program!: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`
```

And inside a parameterized `impl<T: Type> Wrap<T> { ... }`, do **not** redeclare `T` on the associated `zfn` (it is already in scope):

```rust
/// Does NOT compile: `T` is already declared on `impl<T: Type> Wrap<T>`.
impl<T: Type> Wrap<T> {
    zfn Identity<T: Type, Self>: Wrap::AsTrait<T> { Self }
}
```

```text
error: du_t3::program!: associated `zfn` parameter `T` redeclares the parameter of the same name on `impl`
```

**Fix**: write `zfn Identity<Self>: Wrap::AsTrait<T> { Self }` — callers still pass `Wrap::Identity::Call<T, W>`.
