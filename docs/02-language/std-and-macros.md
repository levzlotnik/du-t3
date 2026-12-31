# Standard Library (`du_t3::std`) & Domain Macros

`du-t3` ships a practical, `#![no_std]`, zero-dependency standard library (`du_t3::std`) written entirely in `du_t3::program!`. It spans booleans, naturals, bounded indices, containers, higher-order Pi signatures, compile-time UTF-8 strings, arbitrary-precision radix integers, and fixed-width unsigned integers built as balanced `zstruct` trees that scale up to **4096-bit multiplication** at `rustc`'s default `recursion_limit = 128`.

---

## 1. Complete `du_t3::std` Domain Catalog

Enabled by default via the `std` feature on `du-t3` (disable with `default-features = false` for a kernel-only dependency). Every domain uses a uniform **`T*` prefix** so `use du_t3::std::*;` **never shadows** Rust's prelude `Vec`, `Option`, `Result`, or `Ordering`.

| Domain | Module | Constructors / Shape | Associated `zfn`s & Helpers |
|---|---|---|---|
| **`TBool`** | `t_bool` | `True`, `False` | `Not`, `And`, `Or`, `Xor`, `EqBool`, `If`, `IfType`; `Reify`, `to_bool` |
| **`TOrdering`** | `t_ordering` | `Less`, `Equal`, `Greater` | `IsLess`, `IsEqual`, `IsGreater`, `Reverse`; `Reify`, `to_ordering` |
| **`TNat`** | `t_nat` | `Zero`, `Succ<N>` | `lit!(n)` (`0..=256`), `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`; `Reify`, `to_usize` |
| **`TFin`** | `t_fin` | `FZero<K>`, `FSucc<I>` (`: <N: TNat> -> Type`) | `lit!(i below n)` (`i < n`), `ToNat`, `Weaken`; `Reify` (`INDEX`/`BOUND`), `to_usize`, `bound` |
| **`TOption<T>`** | `t_option` | `None<T>`, `Some<T, Val>` | `IsSome`, `UnwrapOr`, `Map` |
| **`TResult<T, E>`** | `t_result` | `Ok<T, E, Val>`, `Err<T, E, ErrVal>` | `IsOk`, `Map`, `MapErr` |
| **`TPair<A, B>`** | `t_pair` | `zstruct` (`type Fst: OfType<A>; type Snd: OfType<B>;`) | `Swap`; `Data<A, B, I>`, `Fst<A, B, P>` / `Snd<A, B, P>` |
| **`TList<T>`** | `t_list` | `Nil<T>`, `Cons<T, Head, Tail>` | `lit![T; a, b, ...]`, `Append`, `Length`, `Snoc`, `Reverse`, `Map`, `Foldl`, `Foldr` |
| **`TVec<T>`** | `t_vec` | `VNil<T>`, `VCons<T, Head, Tail>` (`: <N: TNat> -> Type`) | `lit![T; a, b, ...]`, `Append`, `Head`, `Tail`, `Zip`, `Snoc`, `Reverse`, `Index`, `Map`, `Foldl`, `Foldr` |
| **`TFn` / `TFn2`** | `t_fn` | `decl zfn TFn { A, B } <X> -> B`, `decl zfn TFn2 { A, B, C } <X, Y> -> C` | Unary and binary Pi signatures shared by `Map`, `Foldl`, and `Foldr` |
| **`TNibble` & `TUint8`..`TUint4096`** | `t_uint` | `TNibble::Data<B0..B3>` + `zstruct TUint<W> { type Hi; type Lo; }` | `t_uint::lit!(n as u{4..4096})`, `Zero`, `Sel`, `AddWithCarry`, `Add`, `SubWithBorrow`, `Cmp`, `Mul` (up to `TUint2048::Mul -> TUint4096`), `Reify<T>`, `reify`, `ReifyHex`, `to_hex` |
| **`TByte` & `TStr`** | `t_str` | `TByte::Byte<Hi, Lo>`, `TStr::{Empty, Cons<Head, Tail>}` | `TStr::lit!("...")`, `IsEmpty`, `Len`, `Concat`, `Snoc`, `Reverse`, `Eq`, `StartsWith`, `ReifyStr`, `to_str`, `to_bytes`, `TByte::to_u8` |
| **`TBin` / `TNNBin` / `TOct` / `TDec` / `THex`** | `t_radix` | Canonical LSB-first positive/unsigned/signed radix trees | `lit!(...)` wired to all 8 radix builtins; `TPosBin`/`TNNBin`/`TBin` `Succ`, `Add`, `Sub`, `Mul`, `Negate`, `Abs`, `Cmp`; `to_u128`/`to_i128` |

All stdlib `lit!` macros are `$crate`-relative: `du_t3::std::TNat::lit!(4)`, `du_t3::std::TFin::lit!(2 below 5)`, `du_t3::std::t_uint::lit!(0xCAFE as u16)`, `du_t3::std::TStr::lit!("hello")`, `du_t3::std::TList::lit![...]`, and `du_t3::std::TVec::lit![...]` work from any downstream crate with no constructor imports.

> **Suffixed literal sugar inside `du_t3::program!`:** Any literal with an uppercase-initial suffix lowers automatically by convention to `{Domain}::lit!(literal)` — for example **`0_TNat`**, **`10_TNat`**, **`"hi"_TStr`**, or **`0xCAFE_TUint16`**. Lowercase Rust numeric suffixes (`u8`, `usize`, etc.) are left untouched.

---

## 2. Core Domains & Combinators (`TNat`, `TFin`, `TVec`, `TOption`, `TFn` / `TFn2`)

### Example 1 — `TNat`, `TBool`, `TFin` & `TVec`

```rust,compiles
du_t3::setup!();
use du_t3::std::*;

#[test]
fn core_domains_and_reification() {
    type Three = TNat::lit!(3);
    type Five = TNat::lit!(5);

    assert_defeq::<TNat::Add<Three, Five>, TNat::lit!(8)>();
    assert_defeq::<TNat::Mul<Three, Five>, TNat::lit!(15)>();
    assert_defeq::<TBool::Xor<TBool::True, TBool::False>, TBool::True>();

    // Bounded indices: forget bound with `ToNat`, widen bound with `Weaken`:
    type Ix2 = TFin::lit!(2 below 4);
    assert_defeq::<TFin::ToNat<Ix2>, TNat::lit!(2)>();
    type Ix2Wide = TFin::Weaken<Ix2>;
    assert_eq!(TFin::to_usize::<Ix2Wide>(), 2);
    assert_eq!(TFin::bound::<Eval<Ix2Wide>>(), 5);

    // Length-indexed vector append + safe indexing:
    type Left = TVec::lit![TNat::AsType; TNat::lit!(2), Three];
    type Right = TVec::lit![TNat::AsType; TNat::lit!(4), Five];
    type Joined = TVec::Append<TNat::AsType, Left, Right>;
    assert_defeq::<TVec::Index<TNat::AsType, Joined, Ix2>, TNat::lit!(4)>();

    // Runtime `const` reification:
    assert_eq!(TNat::to_usize::<TNat::Add<Three, Five>>(), 8);
    assert!(TBool::to_bool::<TNat::Lt<Three, Five>>());
}
```

### Example 2 — Higher-Order `Map`, `Foldl` & `Foldr` (`TFn` / `TFn2`)

Attach a local `zfn` to `TFn` (unary) or `TFn2` (binary) and pass its `Lambda` handle into `TList` / `TVec` / `TOption` / `TResult` combinators:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TFn, TFn2, TList, TNat, TOption, TVec};

du_t3::program! {
    extern { TFn, TFn2 } is decl zfn;
    use TNat::Add is zfn as NatAdd;

    zfn Double<N: TNat::Value>: TNat::Value { NatAdd<N, N> }
    zfn AddFn<X: TNat::Value, Y: TNat::Value>: TNat::Value { NatAdd<X, Y> }

    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<N>;
    impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for AddFn<X, Y>;
}

#[test]
fn map_and_fold_combinators() {
    type Dbl = TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>;
    type AddLam = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, AddFn__Lambda>;

    type L = TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    assert_defeq::<
        TList::Map<TNat::AsType, L, TNat::AsType, Dbl>,
        TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4), TNat::lit!(6)],
    >();
    assert_defeq::<
        TList::Foldl<TNat::AsType, L, TNat::AsType, AddLam, TNat::lit!(10)>,
        TNat::lit!(16),
    >();

    type V = TVec::lit![TNat::AsType; TNat::lit!(4), TNat::lit!(5), TNat::lit!(6)];
    assert_defeq::<
        TVec::Foldr<TNat::AsType, V, TNat::AsType, AddLam, TNat::Zero>,
        TNat::lit!(15),
    >();
    assert_defeq::<
        TOption::Map<TNat::AsType, TOption::Some<TNat::AsType, TNat::lit!(7)>, TNat::AsType, Dbl>,
        TOption::Some<TNat::AsType, TNat::lit!(14)>,
    >();
}
```

### Parameter-Order Cheatsheet

Associated `zfn` arguments always follow **domain lifetimes → domain `: Type` parameters → operation `: Type` parameters → value parameters (`Self` in its declared position)**:

| Call | Notes |
|---|---|
| `TNat::Add<A, B>` · `TNat::Cmp<A, B>` | receiver first |
| `TBool::Not<B>` · `TBool::And<A, B>` · `TBool::Xor<A, B>` · `TBool::If<T, B, Then, Else>` · `TBool::IfType<B, Then, Else>` | |
| `TFin::ToNat<I>` · `TFin::Weaken<I>` | |
| `TList::Append<T, L1, L2>` · `TList::Map<T, L, U, F>` · `TList::Foldl<T, L, Acc, F, Init>` · `TList::Foldr<T, L, Acc, F, Init>` | domain `T`, then `Self = L`, then op params |
| `TVec::Append<T, V1, V2>` · `TVec::Head<T, K, V>` · `TVec::Tail<T, K, V>` · `TVec::Zip<T, U, V2, V>` · `TVec::Index<T, V, I>` · `TVec::Map<T, V, U, F>` · `TVec::Foldl<T, V, Acc, F, Init>` · `TVec::Foldr<T, V, Acc, F, Init>` | `Self` sits where declared (`Zip` declares it last) |
| `TOption::IsSome<T, O>` · `TOption::UnwrapOr<T, O, D>` · `TOption::Map<T, O, U, F>` | |
| `TResult::IsOk<T, E, R>` · `TResult::Map<T, E, R, U, F>` · `TResult::MapErr<T, E, R, E2, F>` | |
| `TPair::Swap<A, B, P>` · `TPair::Fst<A, B, P>` · `TPair::Snd<A, B, P>` | |

> **Gating a partial trait `impl` with `TOption`:** In Rust trait `impl`s (like `impl<A, B> Mul<Qty<B>> for Qty<A>`), adding an extra `Out` generic for `Eval<MulUnit<A, B>> = TOption::Some<Measure::AsType, Out>` triggers `E0207` (unconstrained parameter). Instead, gate with `TOption::IsSome<Measure::AsType, MulUnit<A, B>> := TBool::True` and project `type Output = Qty<Eval<TOption::UnwrapOr<Measure::AsType, MulUnit<A, B>, Measure::Meter>>>;` (bounding both `TOption::UnwrapOr<...>: OfType<Measure::AsType>` and `Eval<TOption::UnwrapOr<...>>: Measure::Value`).

> **Bind `lit!` macros to `type` aliases before nesting at the end of `<...>`**: writing `type Two = TNat::lit!(2);` and passing `Two` avoids Rust macro-token boundary quirks before a closing `>`.

---

## 3. `zstruct`-Based Computation & Large Arithmetic (`du_t3::std::t_uint`)

Linear inductive numbers (`TNat`, `TPosBin`) work well for small indices, but their trait-solver depth grows linearly (`O(V)` or `O(W)`). To compute on **hundreds or thousands of bits at compile time** under `rustc`'s default `recursion_limit = 128`, `du_t3::std::t_uint` stores each fixed-width integer as a balanced binary tree of `zstruct` halves (`Hi` and `Lo`) and computes wide products with Karatsuba multiplication over shared `let` bindings.

### How `TNibble` Scales Up to `TUint4096`

```mermaid
flowchart BT
    nib["<b>TNibble</b> (4-bit <code>zenum</code>)<br/>1-bit full adder/subtractor + 4-bit Add/Sub/Cmp/Mul/Bitwise"]
    u8["<b>TUint8</b> (<code>zstruct { Hi, Lo: TNibble }</code>)<br/>Schoolbook <code>Mul -&gt; TUint16</code>"]
    u16["<b>TUint16</b> (<code>zstruct { Hi, Lo: TUint8 }</code>)<br/>Schoolbook <code>Mul -&gt; TUint32</code>"]
    u32["<b>TUint32 .. TUint2048</b> (7 Karatsuba doubling levels)<br/>3-mul additive Karatsuba with shared <code>let</code> bindings"]
    u4096["<b>TUint4096</b> (<code>zstruct { Hi, Lo: TUint2048 }</code>)<br/>Exact target of <code>TUint2048::Mul</code> + 4096-bit Add/Sub/Cmp"]

    nib --> u8 --> u16 --> u32 --> u4096
```

Four design choices keep this fast and well within `rustc`'s default recursion limit:

1. **`zstruct` field projection instead of `match`:** Each width `TUint<2W>` is a two-field record (`type Hi: TUint<W>::Value; type Lo: TUint<W>::Value;`). Reading `TUint256::Hi<A>` or `TUint256::Lo<A>` projects straight through the record without running a `match`, keeping total solver depth logarithmic (`O(log W)`).
2. **Sharing Karatsuba intermediates with `let`:** In `TUint<2W>::Mul<A, B>`, each intermediate (`Z0 = Lo(A)*Lo(B)`, `Z2 = Hi(A)*Hi(B)`, `SA = Hi(A)+Lo(A)`, `SB = Hi(B)+Lo(B)`, `Pmid = SA*SB`, `Mid = Pmid - Z0 - Z2`) is bound once in a compute block. Because `du_t3::program!` evaluates each `let` once and shares the result across all downstream references, 4 sub-multiplications drop to 3 (`3^k` instead of `4^k`, roughly 10× fewer nibble multiplications at 1024–2048 bits). *(See [Part V — Macro & Builtins Compiler](../05-internals/macro-compiler.md) for how compute-block layers are lowered.)*
3. **Pre-evaluated literals (`t_uint::lit!`):** Invoking **`t_uint::lit!(0x... as u2048)`** expands directly into a balanced tree of canonical `Data<Pair<Hi, Lo>>` values, costing zero evaluation steps and zero recursion-limit frames to construct operands.
4. **Schoolbook base (`TUint8`, `TUint16`) + Karatsuba (`TUint32`..`TUint2048`):** Keeping the smallest two widths schoolbook trims an extra layer of intermediate `let` bindings from the bottom of the recursion stack, keeping **`TUint2048::Mul<A, B> -> TUint4096`** strictly under `rustc`'s default `recursion_limit = 128` with **zero warnings**.

### Example 3 — Unified `t_uint::lit!`, 4096-Bit Arithmetic & `const` Reification

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TAdd4096, TUint256, TUint2048, TUint4096, reify, t_uint, to_hex};

#[test]
fn wide_compile_time_arithmetic() {
    // Unified `t_uint::lit!(<number> as u{4..4096})` accepts decimal, 0x, 0o, and 0b:
    type A = t_uint::lit!(0xDEAD_BEEF_CAFE_BABE_0123_4567_89AB_CDEF_FEDC_BA98_7654_3210_1122_3344_5566_7788 as u256);
    type B = t_uint::lit!(0x9988_7766_5544_3322_1100_FFEE_DDCC_BBAA_AAAA_BBBB_CCCC_DDDD_EEEE_FFFF_1357_9BDF as u256);

    // 256-bit x 256-bit -> 512-bit exact widening product at compile time:
    type Prod512 = TUint256::Mul<A, B>;
    const LIMBS: [u64; 8] = reify::<[u64; 8], Prod512>();
    const HEX: &str = to_hex::<Prod512>();
    assert_eq!(HEX.len(), 128);
    assert!(LIMBS[7] != 0);

    // 4096-bit addition with carry-out:
    type Big = t_uint::lit!(0xDEAD_BEEF_CAFE_BABE as u4096);
    type One = t_uint::lit!(1 as u4096);
    type Sum = TUint4096::AddWithCarry<Big, One, TBool::False>;
    const SUM_LIMBS: [u64; 64] = reify::<[u64; 64], TAdd4096::Val<Sum>>();
    assert_eq!(SUM_LIMBS[0], 0xDEAD_BEEF_CAFE_BABF);
}
```

### Empirical Scaling at Default `recursion_limit = 128` (Cross-Checked vs `num_bigint::BigUint`)

The table below is a compile-time stress test of balanced `zstruct` trees on dense 512- to 4096-bit products, not typical build-time overhead for ordinary `du-t3` programs (such as small indices, schemas, or tensor layouts). Measured with `cargo-du-t3 test` on **100% dense, non-degenerate** operands (every nibble non-zero and distinct, no shared sub-blocks), comparing compile-time reified `[u64; N]` limbs and `to_hex` directly against `num_bigint::BigUint`:

| Widening Product (`W × W → 2W`, 100% dense) | Classic Trait Solver | `-Znext-solver` | Default `recursion_limit = 128` |
|---|---|---|---|
| **`TUint8..128::Mul`** (`16..256`-bit output) | 11.55 s / 1.24 GiB | ~2.5 s / ~300 MiB | 0 warnings |
| **`TUint256::Mul → TUint512`** (512-bit) | 17.51 s / 2.15 GiB | **3.83 s / 365 MiB** (4.6× faster, 6× less RAM) | 0 warnings |
| **`TUint512::Mul → TUint1024`** (1024-bit) | 44.12 s / 4.60 GiB | **3.89 s / 603 MiB** (11.3× faster, 7.8× less RAM) | 0 warnings |
| **`TUint1024::Mul → TUint2048`** (2048-bit) | Fast on structured operands | **10.01 s / 1.03 GiB** | 0 warnings |
| **`TUint2048::Mul → TUint4096`** (4096-bit, 1,233 dec digits) | Fast on structured operands | **26.17 s / 2.04 GiB** | **0 warnings (exact ceiling)** |

`ReifyHex<1024>` (`to_hex`) formats `TUint256`..`TUint4096` straight from their reified `[u64; N]` limb arrays (`limbs_to_hex_buf`) in `O(N)` const-eval memory rather than copying `[u8; 1024]` buffers at every tree node.

---

## 4. Compile-Time UTF-8 Strings (`TStr` & `TByte`)

`TStr` represents compile-time UTF-8 byte strings as cons-lists of `TByte::Byte<Hi, Lo>` nibble pairs, with `$crate`-relative string literals (`TStr::lit!("...")`, supporting standard Rust escapes and raw strings) and `const &'static str` reification:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat, TStr};

#[test]
fn compile_time_strings() {
    type Prefix = TStr::lit!("du-t3::");
    type Suffix = TStr::lit!("std");
    type Full = TStr::Concat<Prefix, Suffix>;

    assert_defeq::<TStr::Len<Full>, TNat::lit!(10)>();
    assert_defeq::<TStr::Eq<Full, TStr::lit!("du-t3::std")>, TBool::True>();
    assert_defeq::<TStr::StartsWith<Full, Prefix>, TBool::True>();
    assert_defeq::<TStr::Reverse<TStr::lit!("abcd")>, TStr::lit!("dcba")>();

    const NAME: &str = TStr::to_str::<Full>();
    const UTF8: &str = TStr::to_str::<TStr::lit!("caf\u{00E9}")>();
    assert_eq!(NAME, "du-t3::std");
    assert_eq!(UTF8, "caf\u{00E9}");
}
```

---

## 5. Arbitrary-Precision Radix Domains (`du_t3::std::t_radix`)

All eight arbitrary-precision radix literal macros from `du-t3-builtins` are wired to first-class stdlib domains in `du_t3::std::t_radix` (re-exported at `du_t3::std::*`):

- **Binary (`TPosBin`, `TNNBin`, `TBin`):** Coq-style canonical positive binary (`One`, `X0<P>`, `X1<P>`) with unsigned `TNNBin::lit!(...)` and signed `TBin::lit!(...)` (`-0` canonicalizes to `Zero`), full arbitrary-precision arithmetic (`Succ`, `Add`, `Sub`, `Mul`, `Negate`, `Abs`, `Cmp`), and `to_u128` / `to_i128`.
- **Octal (`TNNOct`, `TOct`), Decimal (`TNNDec`, `TDec`), Hexadecimal (`TNNHex`, `THex`):** LSB-first `Lead<NzDigit>` / `Step<Digit, High>` representations with `lit!(...)`, `Negate`, and `to_u128` / `to_i128`.

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBin, TDec, THex, TNNBin, TNNHex, TOct};

#[test]
fn radix_literals_and_signed_binary() {
    type Sum = TBin::Add<TBin::lit!(-4_200), TBin::lit!(1_337)>;
    type Prod = TBin::Mul<TBin::lit!(-420), TBin::lit!(133)>;

    assert_eq!(TBin::to_i128::<Sum>(), -2_863);
    assert_eq!(TBin::to_i128::<Prod>(), -55_860);
    assert_defeq::<TBin::lit!(-0), TBin::Zero>();

    assert_eq!(TNNBin::to_u128::<TNNBin::lit!(0b1111_0000)>(), 0xF0);
    assert_eq!(TOct::to_i128::<TOct::Negate<TOct::lit!(0o755)>>(), -0o755);
    assert_eq!(TDec::to_i128::<TDec::lit!(-9_876_543)>(), -9_876_543);
    assert_eq!(TNNHex::to_u128::<TNNHex::lit!(0xCAFE_BABE_DEAD_BEEF)>(), 0xCAFE_BABE_DEAD_BEEF);
    assert_eq!(THex::to_i128::<THex::lit!(-0x1234_ABCD)>(), -0x1234_ABCD);
}
```

---

## 6. Authoring Custom Domain Macros (`impl zenum|zstruct Dom { pub macro_rules! ... }`)

Any `zenum` or `zstruct` can attach custom `macro_rules!` helpers inside `impl zenum Dom { ... }` / `impl zstruct Dom { ... }` in the same `du_t3::program!` block. Always use **`$crate::...` paths** so downstream crates can invoke `your_crate::Dom::lit!(...)` with no extra imports.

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

### How `pub macro_rules!` Works Cross-Crate

- `du_t3::program!` exports the macro under a collision-free internal name and re-exports it inside `pub mod Dom`, so multiple domains in one crate can each expose `Dom::lit!` with no name conflicts.
- **Outside `du_t3::program!`:** attached macros expand anywhere in Rust type positions.
- **Inside `du_t3::program!`:** macros work anywhere a closed type expression is expected (`let` right-hand sides, call arguments, index equations, inline `zstruct` fields). Match-arm patterns are parsed directly by `program!`, so write constructor patterns explicitly rather than via macros.

---

## 7. Builtin Literal Proc-Macros (`du_t3::builtin_*`)

`du-t3` re-exports **twelve** purely syntactic literal proc-macros from `du-t3-builtins` (no `syn`, no dependency on `du-t3`):

| Family | Macros | Notes |
|---|---|---|
| **Peano (2)** | `builtin_nat_lit!`, `builtin_fin_lit!` | `0..=256`; `builtin_fin_lit!` checks `i < n` at macro-expansion time |
| **Arbitrary-precision radix (8)** | `builtin_{nn_,}{bin,oct,dec,hex}_lit!` | Pure-Rust bigint parser up to 4096 bits (decimal/`0x`/`0o`/`0b`, `_` separators); signed variants canonicalize `-0` to `<Zero>` |
| **Fixed-width unsigned integers (1)** | `builtin_uint_lit!` | Expands `4..=4096`-bit power-of-two literals directly into canonical `Data<Pair<Hi, Lo>>` trees (`t_uint::lit!`) |
| **UTF-8 strings (1)** | `builtin_str_lit!` | Parses normal, escaped (`\n`, `\xNN`, `\u{...}`), and raw (`r#"..."#`) string literals up to 256 bytes into nibble-pair byte lists (`TStr::lit!`) |

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Out-of-Bounds `TFin::lit!`

<div class="dtt-flow" data-preset="why"
  data-titles="Broken / Fixed|cargo du-t3 / cargo check"
  data-legend="1:Index|2:Bound">

```rust,pane-surface
type Bad = TFin::lit!(/*[1*/5/*]*/ below /*[2*/5/*]*/);
```

```rust,pane-surface,alt
type Ok = TFin::lit!(/*[1*/4/*]*/ below /*[2*/5/*]*/);
```

```text,pane-dtt
error: macro expansion ignores `;` and any tokens following
 --> src/lib.rs:4:27
  |
4 | pub type Bad = TFin::lit!(/*[1*/5/*]*/ below /*[2*/5/*]*/);
  |                -----------^--------- caused by the macro expansion here
  |
  = note: the usage of `::du_t3::builtin_fin_lit!` is likely invalid in type context

error: du_t3::builtin_fin_lit!: Fin literal index /*[1*/5/*]*/ must be strictly below bound /*[2*/5/*]*/
 --> src/lib.rs:4:27
  |
4 | pub type Bad = TFin::lit!(/*[1*/5/*]*/ below /*[2*/5/*]*/);
  |                           ^
```

```text,pane-rustc,alt
error: macro expansion ignores `;` and any tokens following
 --> src/lib.rs:4:27
  |
4 | pub type Bad = TFin::lit!(/*[1*/5/*]*/ below /*[2*/5/*]*/);
  |                -----------^--------- caused by the macro expansion here
  |
  = note: the usage of `::du_t3::builtin_fin_lit!` is likely invalid in type context

error: du_t3::builtin_fin_lit!: Fin literal index /*[1*/5/*]*/ must be strictly below bound /*[2*/5/*]*/
 --> src/lib.rs:4:27
  |
4 | pub type Bad = TFin::lit!(/*[1*/5/*]*/ below /*[2*/5/*]*/);
  |                           ^
```

</div>

Proc-macro `compile_error!` diagnostics fire before the `cargo-du-t3` driver runs, so both outputs match.

### Mistake 2 — `TNat::lit!` Above the 256 Peano Cap

<div class="dtt-flow" data-preset="why"
  data-titles="Broken / Fixed|cargo du-t3 / cargo check"
  data-legend="1:Literal value|2:Fixed-width or radix">

```rust,pane-surface
type TooBig = /*[1*/TNat::lit!(257)/*]*/;
```

```rust,pane-surface,alt
type Wide = /*[2*/t_uint::lit!(257 as u16)/*]*/;
// or: TNNDec::lit!(257) / TNNBin::lit!(257)
```

```text,pane-dtt
error: macro expansion ignores `;` and any tokens following
 --> src/lib.rs:4:30
  |
4 | pub type TooBig = /*[1*/TNat::lit!(257)/*]*/;
  |                   -----------^^^- caused by the macro expansion here
  |
  = note: the usage of `::du_t3::builtin_nat_lit!` is likely invalid in type context

error: du_t3::builtin_nat_lit!: the literal `/*[1*/257/*]*/` is too large; the supported maximum is `256`
 --> src/lib.rs:4:30
  |
4 | pub type TooBig = /*[1*/TNat::lit!(257)/*]*/;
  |                              ^^^
```

```text,pane-rustc,alt
error: macro expansion ignores `;` and any tokens following
 --> src/lib.rs:4:30
  |
4 | pub type TooBig = /*[1*/TNat::lit!(257)/*]*/;
  |                   -----------^^^- caused by the macro expansion here
  |
  = note: the usage of `::du_t3::builtin_nat_lit!` is likely invalid in type context

error: du_t3::builtin_nat_lit!: the literal `/*[1*/257/*]*/` is too large; the supported maximum is `256`
 --> src/lib.rs:4:30
  |
4 | pub type TooBig = /*[1*/TNat::lit!(257)/*]*/;
  |                              ^^^
```

</div>

Proc-macro `compile_error!` diagnostics fire before the `cargo-du-t3` driver runs, so both outputs match; switch to `t_uint::lit!(257 as u16)` or `TNNDec::lit!(257)` / `TNNBin::lit!(257)`.

### Mistake 3 — Overflowing `t_uint::lit!`

<div class="dtt-flow" data-preset="why"
  data-titles="Broken / Fixed|cargo du-t3 / cargo check"
  data-legend="1:Value|2:Target width">

```rust,pane-surface
type Overflow = t_uint::lit!(/*[1*/0x100/*]*/ as /*[2*/u8/*]*/);
```

```rust,pane-surface,alt
type Fits = t_uint::lit!(/*[1*/0x100/*]*/ as /*[2*/u16/*]*/);
```

```text,pane-dtt
error: macro expansion ignores `;` and any tokens following
 --> src/lib.rs:4:34
  |
4 | pub type Overflow = t_uint::lit!(/*[1*/0x100/*]*/ as /*[2*/u8/*]*/);
  |                     -------------^^^^^------- caused by the macro expansion here
  |
  = note: the usage of `::du_t3::builtin_uint_lit!` is likely invalid in type context

error: du_t3::builtin_uint_lit!: literal /*[1*/requires 9 bits/*]*/, which exceeds /*[2*/8-bit target width/*]*/
 --> src/lib.rs:4:34
  |
4 | pub type Overflow = t_uint::lit!(/*[1*/0x100/*]*/ as /*[2*/u8/*]*/);
  |                                  ^^^^^
```

```text,pane-rustc,alt
error: macro expansion ignores `;` and any tokens following
 --> src/lib.rs:4:34
  |
4 | pub type Overflow = t_uint::lit!(/*[1*/0x100/*]*/ as /*[2*/u8/*]*/);
  |                     -------------^^^^^------- caused by the macro expansion here
  |
  = note: the usage of `::du_t3::builtin_uint_lit!` is likely invalid in type context

error: du_t3::builtin_uint_lit!: literal /*[1*/requires 9 bits/*]*/, which exceeds /*[2*/8-bit target width/*]*/
 --> src/lib.rs:4:34
  |
4 | pub type Overflow = t_uint::lit!(/*[1*/0x100/*]*/ as /*[2*/u8/*]*/);
  |                                  ^^^^^
```

</div>

Proc-macro `compile_error!` diagnostics fire before the `cargo-du-t3` driver runs, so both outputs match.

### Mistake 4 — `Self` Outside `impl zenum|zstruct Dom`

<div class="dtt-flow" data-preset="why"
  data-titles="Code|cargo du-t3 / cargo check"
  data-legend="1:Unbound Self">

```rust,pane-surface
du_t3::program! {
    zfn Bad<N: /*[1*/Self/*]*/::Value>: TNat::Value {
        N
    }
}
```

```text,pane-dtt
error: du_t3::program!: the `/*[1*/Self/*]*/` receiver is only available in an associated `zfn` inside `impl Dom { ... }`; write the parameter's bound explicitly
 --> src/lib.rs:5:16
  |
5 |     zfn Bad<N: /*[1*/Self/*]*/::Value>: TNat::Value {
  |                ^^^^
```

```text,pane-rustc,alt
error: du_t3::program!: the `/*[1*/Self/*]*/` receiver is only available in an associated `zfn` inside `impl Dom { ... }`; write the parameter's bound explicitly
 --> src/lib.rs:5:16
  |
5 |     zfn Bad<N: /*[1*/Self/*]*/::Value>: TNat::Value {
  |                ^^^^
```

</div>

Proc-macro `compile_error!` diagnostics fire before the `cargo-du-t3` driver runs, so both outputs match.
