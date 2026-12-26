//! `du-t3-builtins` — builtin proc-macros expanding Peano literals
//! (`builtin_nat_lit!`, `builtin_fin_lit!`), fixed-width unsigned integer
//! literals (`builtin_uint_lit!`), UTF-8 byte-string literals
//! (`builtin_str_lit!`), and arbitrary-precision unsigned / signed radix
//! literals in binary, octal, decimal, and hexadecimal
//! (`builtin_nn_bin_lit!`, `builtin_bin_lit!`, `builtin_nn_oct_lit!`,
//! `builtin_oct_lit!`, `builtin_nn_dec_lit!`, `builtin_dec_lit!`,
//! `builtin_nn_hex_lit!`, `builtin_hex_lit!`).
//!
//! Every macro is purely syntactic: it expands a literal written in the
//! surface syntax into the corresponding nesting of constructor paths passed
//! in as arguments, so this crate needs no dependency on `du-t3`. Paths
//! resolve at the invocation site, so `macro_rules!` wrappers stay usable from
//! any crate that has the constructors in scope.
//!
//! The `du-t3` facade re-exports all twelve macros directly under `du_t3::*`.
//!
//! # Peano literals: `builtin_nat_lit!` and `builtin_fin_lit!`
//!
//! `builtin_nat_lit!(n, Zero, Succ)` requires an unsuffixed non-negative
//! integer literal at most `256`:
//!
//! ```
//! use du_t3_builtins::builtin_nat_lit;
//!
//! struct Zero;
//! struct Succ<T>(std::marker::PhantomData<T>);
//!
//! trait Same<T> {}
//! impl<T> Same<T> for T {}
//!
//! type ZeroLit = builtin_nat_lit!(0, Zero, Succ);
//! type ThreeLit = builtin_nat_lit!(3, Zero, Succ);
//! type Three = Succ<Succ<Succ<Zero>>>;
//!
//! fn check<A: Same<B>, B>() {}
//!
//! fn main() {
//!     check::<ZeroLit, Zero>();
//!     check::<ThreeLit, Three>();
//! }
//! ```
//!
//! Negative, fractional, suffixed, non-literal, or too large values are
//! rejected with a spanned `compile_error!`:
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nat_lit!(-1, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nat_lit!(1.5, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nat_lit!(257, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nat_lit!(1, Zero);
//! ```
//!
//! `builtin_fin_lit!(i below n, FZero, FSucc, Zero, Succ)` requires `i < n`:
//!
//! ```
//! use du_t3_builtins::builtin_fin_lit;
//!
//! struct Zero;
//! struct Succ<T>(std::marker::PhantomData<T>);
//! struct FZero<K>(std::marker::PhantomData<K>);
//! struct FSucc<I>(std::marker::PhantomData<I>);
//!
//! trait Same<T> {}
//! impl<T> Same<T> for T {}
//!
//! type FirstOfOne = builtin_fin_lit!(0 below 1, FZero, FSucc, Zero, Succ);
//! type ThirdOfFive = builtin_fin_lit!(2 below 5, FZero, FSucc, Zero, Succ);
//! type TwoBelowFive = FSucc<FSucc<FZero<Succ<Succ<Zero>>>>>;
//!
//! fn check<A: Same<B>, B>() {}
//!
//! fn main() {
//!     check::<FirstOfOne, FZero<Zero>>();
//!     check::<ThirdOfFive, TwoBelowFive>();
//! }
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(5 below 5, FZero, FSucc, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(0 below 0, FZero, FSucc, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(2, FZero, FSucc, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(2 below 5, FZero, FSucc, Zero);
//! ```
//!
//! # Arbitrary-precision radix literals
//!
//! All eight radix literal macros parse arbitrary-length unsuffixed integer
//! literals in decimal, `0x`/`0X`, `0o`/`0O`, or `0b`/`0B` (with `_`
//! separators) up to 4096 bits using pure-Rust arbitrary-precision arithmetic
//! (no `u128` cap), converting into the target base in LSB-first constructor
//! order. The signed variants accept an optional leading `-` and normalize `-0`
//! canonically to `<Zero>`.
//!
//! ## Binary: `builtin_nn_bin_lit!` / `builtin_bin_lit!`
//!
//! ```
//! use du_t3_builtins::{builtin_bin_lit, builtin_nn_bin_lit};
//!
//! struct Zero;
//! struct Pos<P>(std::marker::PhantomData<P>);
//! struct Neg<P>(std::marker::PhantomData<P>);
//! struct One;
//! struct X0<P>(std::marker::PhantomData<P>);
//! struct X1<P>(std::marker::PhantomData<P>);
//!
//! trait Same<T> {}
//! impl<T> Same<T> for T {}
//! fn check<A: Same<B>, B>() {}
//!
//! type Ten = builtin_nn_bin_lit!(10, Zero, Pos, One, X0, X1);
//! type NegTen = builtin_bin_lit!(-0b1010, Zero, Pos, Neg, One, X0, X1);
//! type NegZero = builtin_bin_lit!(-0, Zero, Pos, Neg, One, X0, X1);
//!
//! fn main() {
//!     check::<Ten, Pos<X0<X1<X0<One>>>>>();
//!     check::<NegTen, Neg<X0<X1<X0<One>>>>>();
//!     check::<NegZero, Zero>();
//! }
//! ```
//!
//! ## Positional radices: hex (`X`), oct (`O`), dec (`D`)
//!
//! ```
//! use du_t3_builtins::{builtin_dec_lit, builtin_hex_lit, builtin_nn_hex_lit, builtin_oct_lit};
//!
//! struct Zero;
//! struct Pos<P>(std::marker::PhantomData<P>);
//! struct Neg<P>(std::marker::PhantomData<P>);
//! struct Lead<D>(std::marker::PhantomData<D>);
//! struct Step<D, H>(std::marker::PhantomData<(D, H)>);
//!
//! mod HNz { pub struct X1; pub struct XF; }
//! mod HD { pub struct X0; pub struct X2; pub struct XA; pub struct XF; }
//! mod ONz { pub struct O1; }
//! mod OD { pub struct O2; }
//! mod DNz { pub struct D2; }
//! mod DD { pub struct D5; }
//!
//! trait Same<T> {}
//! impl<T> Same<T> for T {}
//! fn check<A: Same<B>, B>() {}
//!
//! type Hex1A2 = builtin_nn_hex_lit!(0x1A2, Zero, Pos, Lead, Step, HNz, HD);
//! type NegFF = builtin_hex_lit!(-255, Zero, Pos, Neg, Lead, Step, HNz, HD);
//! type Oct10 = builtin_oct_lit!(0b1010, Zero, Pos, Neg, Lead, Step, ONz, OD);
//! type Dec255 = builtin_dec_lit!(0xFF, Zero, Pos, Neg, Lead, Step, DNz, DD);
//!
//! fn main() {
//!     check::<Hex1A2, Pos<Step<HD::X2, Step<HD::XA, Lead<HNz::X1>>>>>();
//!     check::<NegFF, Neg<Step<HD::XF, Lead<HNz::XF>>>>();
//!     check::<Oct10, Pos<Step<OD::O2, Lead<ONz::O1>>>>();
//!     check::<Dec255, Pos<Step<DD::D5, Step<DD::D5, Lead<DNz::D2>>>>>();
//! }
//! ```
//!
//! Invalid inputs — negative literals on `nn_*` macros, floats, type suffixes,
//! and wrong argument counts — are rejected with spanned `compile_error!`s:
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nn_hex_lit!(-1, Z, P, L, S, N, D);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nn_bin_lit!(-0, Z, P, O, X0, X1);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nn_oct_lit!(-7, Z, P, L, S, N, D);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_nn_dec_lit!(-42, Z, P, L, S, N, D);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_hex_lit!(1.5, Z, P, N, L, S, Nz, D);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_dec_lit!(42u8, Z, P, N, L, S, Nz, D);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_bin_lit!(42i64, Z, P, N, O, X0, X1);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_oct_lit!(0o10, Z, P, N, L, S, Nz);
//! ```

mod bigint;
mod fixed_uint;
mod parse;
mod peano;
mod radix;
mod str_lit;

use proc_macro::TokenStream;

/// Expand `builtin_nat_lit!(<uint_literal>, <ZeroPath>, <SuccPath>)` into
/// `<ZeroPath>` (for `0`) or `<SuccPath><...<ZeroPath>...>` with one layer per
/// unit.
#[proc_macro]
pub fn builtin_nat_lit(input: TokenStream) -> TokenStream {
    match peano::expand_nat(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_fin_lit!(<idx> below <bound>, <FZeroPath>, <FSuccPath>,
/// <ZeroPath>, <SuccPath>)` into `<idx>` layers of `<FSuccPath>` around
/// `<FZeroPath><<bound - idx - 1> layers of <SuccPath> around <ZeroPath>>`.
#[proc_macro]
pub fn builtin_fin_lit(input: TokenStream) -> TokenStream {
    match peano::expand_fin(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_nn_hex_lit!(<lit>, <Zero>, <Pos>, <Lead>, <Step>, <NzMod>,
/// <DigitMod>)` for an arbitrary-precision non-negative integer literal into
/// LSB-first base-16 constructors (`<NzMod>::X{1..F}`, `<DigitMod>::X{0..F}`).
#[proc_macro]
pub fn builtin_nn_hex_lit(input: TokenStream) -> TokenStream {
    match radix::expand_nn_hex(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_hex_lit!(<lit>, <Zero>, <Pos>, <Neg>, <Lead>, <Step>,
/// <NzMod>, <DigitMod>)` for an arbitrary-precision signed integer literal into
/// LSB-first base-16 constructors (`-0` normalizes to `<Zero>`).
#[proc_macro]
pub fn builtin_hex_lit(input: TokenStream) -> TokenStream {
    match radix::expand_hex(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_nn_bin_lit!(<lit>, <Zero>, <Pos>, <One>, <X0>, <X1>)` for an
/// arbitrary-precision non-negative integer literal into canonical LSB-first
/// Coq positive binary constructors (`One`, `X0<P>`, `X1<P>`).
#[proc_macro]
pub fn builtin_nn_bin_lit(input: TokenStream) -> TokenStream {
    match radix::expand_nn_bin(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_bin_lit!(<lit>, <Zero>, <Pos>, <Neg>, <One>, <X0>, <X1>)`
/// for an arbitrary-precision signed integer literal into canonical LSB-first
/// Coq positive binary constructors (`-0` normalizes to `<Zero>`).
#[proc_macro]
pub fn builtin_bin_lit(input: TokenStream) -> TokenStream {
    match radix::expand_bin(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_nn_oct_lit!(<lit>, <Zero>, <Pos>, <Lead>, <Step>, <NzMod>,
/// <DigitMod>)` for an arbitrary-precision non-negative integer literal into
/// LSB-first base-8 constructors (`<NzMod>::O{1..7}`, `<DigitMod>::O{0..7}`).
#[proc_macro]
pub fn builtin_nn_oct_lit(input: TokenStream) -> TokenStream {
    match radix::expand_nn_oct(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_oct_lit!(<lit>, <Zero>, <Pos>, <Neg>, <Lead>, <Step>,
/// <NzMod>, <DigitMod>)` for an arbitrary-precision signed integer literal into
/// LSB-first base-8 constructors (`-0` normalizes to `<Zero>`).
#[proc_macro]
pub fn builtin_oct_lit(input: TokenStream) -> TokenStream {
    match radix::expand_oct(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_nn_dec_lit!(<lit>, <Zero>, <Pos>, <Lead>, <Step>, <NzMod>,
/// <DigitMod>)` for an arbitrary-precision non-negative integer literal into
/// LSB-first base-10 constructors (`<NzMod>::D{1..9}`, `<DigitMod>::D{0..9}`).
#[proc_macro]
pub fn builtin_nn_dec_lit(input: TokenStream) -> TokenStream {
    match radix::expand_nn_dec(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_dec_lit!(<lit>, <Zero>, <Pos>, <Neg>, <Lead>, <Step>,
/// <NzMod>, <DigitMod>)` for an arbitrary-precision signed integer literal into
/// LSB-first base-10 constructors (`-0` normalizes to `<Zero>`).
#[proc_macro]
pub fn builtin_dec_lit(input: TokenStream) -> TokenStream {
    match radix::expand_dec(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_str_lit!(<str_lit>, <Empty>, <Cons>, <Byte>, <NibbleData>,
/// <False>, <True>)` into a type-level UTF-8 byte list of nibble pairs.
#[proc_macro]
pub fn builtin_str_lit(input: TokenStream) -> TokenStream {
    match str_lit::expand_str(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_uint_lit!(<bits>, <lit>, <NibbleData>, <False>, <True>,
/// <Data8>, <Pair8>, ..., <DataW>, <PairW>)` into a canonical fixed-width
/// doubling-tower normal form (`8..=4096` bits).
#[proc_macro]
pub fn builtin_uint_lit(input: TokenStream) -> TokenStream {
    match fixed_uint::expand_fixed_uint(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}
