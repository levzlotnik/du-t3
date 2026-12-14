//! End-to-end integration tests for all 8 arbitrary-precision radix literal
//! proc-macros: `0`, `-0`, positive, negative, cross-base inputs, >128-bit
//! (256-bit) bigints, and `macro_rules!` wrappers passing `$n:literal`,
//! `-$n:literal`, and `$m:path`.

#![recursion_limit = "512"]

use std::marker::PhantomData;

use du_t3_builtins::{
    builtin_bin_lit, builtin_dec_lit, builtin_hex_lit, builtin_nn_bin_lit, builtin_nn_dec_lit,
    builtin_nn_hex_lit, builtin_nn_oct_lit, builtin_oct_lit,
};

/// Equality witness between two types.
trait Same<T> {}
impl<T> Same<T> for T {}

/// Compile-time assertion that `A` and `B` are identical types.
fn assert_same<A: Same<B>, B>() {}

/// Shared zero/positive/negative/positional carrier stubs for structural checks.
#[allow(dead_code)]
mod carriers {
    use super::PhantomData;

    /// Canonical zero.
    pub struct Zero;
    /// Positive wrapper.
    pub struct Pos<P>(PhantomData<P>);
    /// Negative wrapper.
    pub struct Neg<P>(PhantomData<P>);

    /// Coq positive binary: 1.
    pub struct One;
    /// Coq positive binary: 2 * P.
    pub struct X0<P>(PhantomData<P>);
    /// Coq positive binary: 2 * P + 1.
    pub struct X1<P>(PhantomData<P>);

    /// Positional MSB lead digit.
    pub struct Lead<D>(PhantomData<D>);
    /// Positional LSB-first step `Low + Base * High`.
    pub struct Step<Low, High>(PhantomData<(Low, High)>);

    /// Non-zero hex digits `1..=F`.
    pub mod hex_nz {
        pub struct X1;
        pub struct X2;
        pub struct X3;
        pub struct X4;
        pub struct X5;
        pub struct X6;
        pub struct X7;
        pub struct X8;
        pub struct X9;
        pub struct XA;
        pub struct XB;
        pub struct XC;
        pub struct XD;
        pub struct XE;
        pub struct XF;
    }

    /// All hex digits `0..=F`.
    pub mod hex_d {
        pub struct X0;
        pub struct X1;
        pub struct X2;
        pub struct X3;
        pub struct X4;
        pub struct X5;
        pub struct X6;
        pub struct X7;
        pub struct X8;
        pub struct X9;
        pub struct XA;
        pub struct XB;
        pub struct XC;
        pub struct XD;
        pub struct XE;
        pub struct XF;
    }

    /// Non-zero octal digits `1..=7`.
    pub mod oct_nz {
        pub struct O1;
        pub struct O2;
        pub struct O3;
        pub struct O4;
        pub struct O5;
        pub struct O6;
        pub struct O7;
    }

    /// All octal digits `0..=7`.
    pub mod oct_d {
        pub struct O0;
        pub struct O1;
        pub struct O2;
        pub struct O3;
        pub struct O4;
        pub struct O5;
        pub struct O6;
        pub struct O7;
    }

    /// Non-zero decimal digits `1..=9`.
    pub mod dec_nz {
        pub struct D1;
        pub struct D2;
        pub struct D3;
        pub struct D4;
        pub struct D5;
        pub struct D6;
        pub struct D7;
        pub struct D8;
        pub struct D9;
    }

    /// All decimal digits `0..=9`.
    pub mod dec_d {
        pub struct D0;
        pub struct D1;
        pub struct D2;
        pub struct D3;
        pub struct D4;
        pub struct D5;
        pub struct D6;
        pub struct D7;
        pub struct D8;
        pub struct D9;
    }
}

/// Evaluate a binary carrier type into a canonical `String` in base 2 with sign
/// for verifying arbitrarily wide (e.g. 256-bit) expansions at runtime too.
trait RenderBin {
    /// Render the canonical signed binary representation.
    fn render() -> String;
}

/// Render a positive binary payload MSB-first.
trait RenderPosBin {
    /// Push bits MSB-first into `out`.
    fn push_bits(out: &mut String);
}

impl RenderPosBin for carriers::One {
    fn push_bits(out: &mut String) {
        out.push('1');
    }
}
impl<P: RenderPosBin> RenderPosBin for carriers::X0<P> {
    fn push_bits(out: &mut String) {
        P::push_bits(out);
        out.push('0');
    }
}
impl<P: RenderPosBin> RenderPosBin for carriers::X1<P> {
    fn push_bits(out: &mut String) {
        P::push_bits(out);
        out.push('1');
    }
}
impl RenderBin for carriers::Zero {
    fn render() -> String {
        "0".to_string()
    }
}
impl<P: RenderPosBin> RenderBin for carriers::Pos<P> {
    fn render() -> String {
        let mut s = String::new();
        P::push_bits(&mut s);
        s
    }
}
impl<P: RenderPosBin> RenderBin for carriers::Neg<P> {
    fn render() -> String {
        let mut s = String::from("-");
        P::push_bits(&mut s);
        s
    }
}

/// Render a digit type to its ASCII digit character.
trait DigitChar {
    /// The ASCII digit character.
    const CH: char;
}

/// Render a positive positional carrier MSB-first into a digit string.
trait RenderPos {
    /// Push digits MSB-first into `out`.
    fn push_digits(out: &mut String);
}

impl<D: DigitChar> RenderPos for carriers::Lead<D> {
    fn push_digits(out: &mut String) {
        out.push(D::CH);
    }
}
impl<Low: DigitChar, High: RenderPos> RenderPos for carriers::Step<Low, High> {
    fn push_digits(out: &mut String) {
        High::push_digits(out);
        out.push(Low::CH);
    }
}

/// Render a signed positional carrier type into a canonical string.
trait RenderSigned {
    /// Render the signed digit string.
    fn render_signed() -> String;
}

impl RenderSigned for carriers::Zero {
    fn render_signed() -> String {
        "0".to_string()
    }
}
impl<P: RenderPos> RenderSigned for carriers::Pos<P> {
    fn render_signed() -> String {
        let mut s = String::new();
        P::push_digits(&mut s);
        s
    }
}
impl<P: RenderPos> RenderSigned for carriers::Neg<P> {
    fn render_signed() -> String {
        let mut s = String::from("-");
        P::push_digits(&mut s);
        s
    }
}

/// Stamp `DigitChar` onto a list of `(Type, char)` pairs.
macro_rules! impl_digit_chars {
    ($(($ty:ty, $ch:literal)),* $(,)?) => {
        $(
            impl DigitChar for $ty {
                const CH: char = $ch;
            }
        )*
    };
}

impl_digit_chars!(
    (carriers::hex_nz::X1, '1'),
    (carriers::hex_nz::X2, '2'),
    (carriers::hex_nz::X3, '3'),
    (carriers::hex_nz::X4, '4'),
    (carriers::hex_nz::X5, '5'),
    (carriers::hex_nz::X6, '6'),
    (carriers::hex_nz::X7, '7'),
    (carriers::hex_nz::X8, '8'),
    (carriers::hex_nz::X9, '9'),
    (carriers::hex_nz::XA, 'A'),
    (carriers::hex_nz::XB, 'B'),
    (carriers::hex_nz::XC, 'C'),
    (carriers::hex_nz::XD, 'D'),
    (carriers::hex_nz::XE, 'E'),
    (carriers::hex_nz::XF, 'F'),
    (carriers::hex_d::X0, '0'),
    (carriers::hex_d::X1, '1'),
    (carriers::hex_d::X2, '2'),
    (carriers::hex_d::X3, '3'),
    (carriers::hex_d::X4, '4'),
    (carriers::hex_d::X5, '5'),
    (carriers::hex_d::X6, '6'),
    (carriers::hex_d::X7, '7'),
    (carriers::hex_d::X8, '8'),
    (carriers::hex_d::X9, '9'),
    (carriers::hex_d::XA, 'A'),
    (carriers::hex_d::XB, 'B'),
    (carriers::hex_d::XC, 'C'),
    (carriers::hex_d::XD, 'D'),
    (carriers::hex_d::XE, 'E'),
    (carriers::hex_d::XF, 'F'),
    (carriers::oct_nz::O1, '1'),
    (carriers::oct_nz::O2, '2'),
    (carriers::oct_nz::O3, '3'),
    (carriers::oct_nz::O4, '4'),
    (carriers::oct_nz::O5, '5'),
    (carriers::oct_nz::O6, '6'),
    (carriers::oct_nz::O7, '7'),
    (carriers::oct_d::O0, '0'),
    (carriers::oct_d::O1, '1'),
    (carriers::oct_d::O2, '2'),
    (carriers::oct_d::O3, '3'),
    (carriers::oct_d::O4, '4'),
    (carriers::oct_d::O5, '5'),
    (carriers::oct_d::O6, '6'),
    (carriers::oct_d::O7, '7'),
    (carriers::dec_nz::D1, '1'),
    (carriers::dec_nz::D2, '2'),
    (carriers::dec_nz::D3, '3'),
    (carriers::dec_nz::D4, '4'),
    (carriers::dec_nz::D5, '5'),
    (carriers::dec_nz::D6, '6'),
    (carriers::dec_nz::D7, '7'),
    (carriers::dec_nz::D8, '8'),
    (carriers::dec_nz::D9, '9'),
    (carriers::dec_d::D0, '0'),
    (carriers::dec_d::D1, '1'),
    (carriers::dec_d::D2, '2'),
    (carriers::dec_d::D3, '3'),
    (carriers::dec_d::D4, '4'),
    (carriers::dec_d::D5, '5'),
    (carriers::dec_d::D6, '6'),
    (carriers::dec_d::D7, '7'),
    (carriers::dec_d::D8, '8'),
    (carriers::dec_d::D9, '9'),
);

/// Wrapper invoking `builtin_hex_lit!` through `$n:literal` (testing opaque
/// `Delimiter::None` group unwrapping for both `-42` and `-$n:literal`) as well
/// as `$Nz:path` / `$D:path`.
macro_rules! wrap_hex {
    ($n:literal, $nz:path, $d:path) => {
        builtin_hex_lit!(
            $n,
            carriers::Zero,
            carriers::Pos,
            carriers::Neg,
            carriers::Lead,
            carriers::Step,
            $nz,
            $d
        )
    };
    (neg $n:literal) => {
        builtin_hex_lit!(
            -$n,
            carriers::Zero,
            carriers::Pos,
            carriers::Neg,
            carriers::Lead,
            carriers::Step,
            carriers::hex_nz,
            carriers::hex_d
        )
    };
}

/// Wrapper invoking `builtin_bin_lit!` through `$n:literal` and `-$n:literal`.
macro_rules! wrap_bin {
    ($n:literal) => {
        builtin_bin_lit!(
            $n,
            carriers::Zero,
            carriers::Pos,
            carriers::Neg,
            carriers::One,
            carriers::X0,
            carriers::X1
        )
    };
    (neg $n:literal) => {
        builtin_bin_lit!(
            -$n,
            carriers::Zero,
            carriers::Pos,
            carriers::Neg,
            carriers::One,
            carriers::X0,
            carriers::X1
        )
    };
}

#[test]
fn zero_and_negative_zero_all_bases() {
    use carriers::*;

    assert_same::<builtin_nn_bin_lit!(0, Zero, Pos, One, X0, X1), Zero>();
    assert_same::<builtin_bin_lit!(0, Zero, Pos, Neg, One, X0, X1), Zero>();
    assert_same::<builtin_bin_lit!(-0, Zero, Pos, Neg, One, X0, X1), Zero>();
    assert_same::<builtin_bin_lit!(-0b0_0, Zero, Pos, Neg, One, X0, X1), Zero>();

    assert_same::<builtin_nn_oct_lit!(0, Zero, Pos, Lead, Step, oct_nz, oct_d), Zero>();
    assert_same::<builtin_oct_lit!(0o0, Zero, Pos, Neg, Lead, Step, oct_nz, oct_d), Zero>();
    assert_same::<builtin_oct_lit!(-0, Zero, Pos, Neg, Lead, Step, oct_nz, oct_d), Zero>();

    assert_same::<builtin_nn_dec_lit!(0, Zero, Pos, Lead, Step, dec_nz, dec_d), Zero>();
    assert_same::<builtin_dec_lit!(0, Zero, Pos, Neg, Lead, Step, dec_nz, dec_d), Zero>();
    assert_same::<builtin_dec_lit!(-0x0, Zero, Pos, Neg, Lead, Step, dec_nz, dec_d), Zero>();

    assert_same::<builtin_nn_hex_lit!(0x0, Zero, Pos, Lead, Step, hex_nz, hex_d), Zero>();
    assert_same::<builtin_hex_lit!(0, Zero, Pos, Neg, Lead, Step, hex_nz, hex_d), Zero>();
    assert_same::<builtin_hex_lit!(-0, Zero, Pos, Neg, Lead, Step, hex_nz, hex_d), Zero>();
}

#[test]
fn cross_base_and_signed_structural_identities() {
    use carriers::*;

    /// Binary: 13 = 0b1101 => X1<X0<X1<One>>>
    type Bin13 = builtin_nn_bin_lit!(13, Zero, Pos, One, X0, X1);
    type Bin13Hex = builtin_nn_bin_lit!(0xD, Zero, Pos, One, X0, X1);
    type NegBin13 = builtin_bin_lit!(-0o15, Zero, Pos, Neg, One, X0, X1);
    assert_same::<Bin13, Pos<X1<X0<X1<One>>>>>();
    assert_same::<Bin13Hex, Bin13>();
    assert_same::<NegBin13, Neg<X1<X0<X1<One>>>>>();

    /// Hex: 255 = 0xFF, -0xDEAD
    type Hex255 = builtin_nn_hex_lit!(255, Zero, Pos, Lead, Step, hex_nz, hex_d);
    type NegDead = builtin_hex_lit!(-0XDE_AD, Zero, Pos, Neg, Lead, Step, hex_nz, hex_d);
    assert_same::<Hex255, Pos<Step<hex_d::XF, Lead<hex_nz::XF>>>>();
    assert_eq!(<NegDead as RenderSigned>::render_signed(), "-DEAD");

    /// Octal: 0b1010 = 10 = 0o12, -0x3F = -63 = -0o77
    type Oct10 = builtin_nn_oct_lit!(0b1010, Zero, Pos, Lead, Step, oct_nz, oct_d);
    type NegOct63 = builtin_oct_lit!(-0x3f, Zero, Pos, Neg, Lead, Step, oct_nz, oct_d);
    assert_same::<Oct10, Pos<Step<oct_d::O2, Lead<oct_nz::O1>>>>();
    assert_same::<NegOct63, Neg<Step<oct_d::O7, Lead<oct_nz::O7>>>>();

    /// Decimal: 0xFF = 255, -0o52 = -42
    type Dec255 = builtin_nn_dec_lit!(0xFF, Zero, Pos, Lead, Step, dec_nz, dec_d);
    type NegDec42 = builtin_dec_lit!(-0O52, Zero, Pos, Neg, Lead, Step, dec_nz, dec_d);
    assert_same::<Dec255, Pos<Step<dec_d::D5, Step<dec_d::D5, Lead<dec_nz::D2>>>>>();
    assert_same::<NegDec42, Neg<Step<dec_d::D2, Lead<dec_nz::D4>>>>();

    /// Exercise every digit in base 16 (`0..=F`), base 8 (`0..=7`), and base 10 (`0..=9`).
    type AllHexDigits =
        builtin_nn_hex_lit!(0x1234_5678_9ABC_DEF0, Zero, Pos, Lead, Step, hex_nz, hex_d);
    type AllOctDigits = builtin_nn_oct_lit!(0o1234_5670, Zero, Pos, Lead, Step, oct_nz, oct_d);
    type AllDecDigits = builtin_nn_dec_lit!(1_234_567_890, Zero, Pos, Lead, Step, dec_nz, dec_d);
    assert_eq!(<AllHexDigits as RenderSigned>::render_signed(), "123456789ABCDEF0");
    assert_eq!(<AllOctDigits as RenderSigned>::render_signed(), "12345670");
    assert_eq!(<AllDecDigits as RenderSigned>::render_signed(), "1234567890");
}

#[test]
fn bigint_exceeding_128_bits() {
    use carriers::*;

    /// 2^256 - 1 written in decimal, expanded into base 16 (64 `F` digits) and
    /// base 2 (256 `1` bits).
    type U256MaxHex = builtin_nn_hex_lit!(
        115792089237316195423570985008687907853269984665640564039457584007913129639935,
        Zero,
        Pos,
        Lead,
        Step,
        hex_nz,
        hex_d
    );
    assert_eq!(<U256MaxHex as RenderSigned>::render_signed(), "F".repeat(64));

    type NegU256MaxDec = builtin_dec_lit!(
        -0xFFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF,
        Zero,
        Pos,
        Neg,
        Lead,
        Step,
        dec_nz,
        dec_d
    );
    assert_eq!(
        <NegU256MaxDec as RenderSigned>::render_signed(),
        "-115792089237316195423570985008687907853269984665640564039457584007913129639935"
    );

    /// 2^192 in binary (1 followed by 192 zeros) and octal (1 followed by 64 zeros).
    type Pow192Bin = builtin_nn_bin_lit!(
        0x1_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000,
        Zero,
        Pos,
        One,
        X0,
        X1
    );
    assert_eq!(<Pow192Bin as RenderBin>::render(), format!("1{}", "0".repeat(192)));

    type NegPow192Oct = builtin_oct_lit!(
        -0x1_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000,
        Zero,
        Pos,
        Neg,
        Lead,
        Step,
        oct_nz,
        oct_d
    );
    assert_eq!(
        <NegPow192Oct as RenderSigned>::render_signed(),
        format!("-1{}", "0".repeat(64))
    );
}

#[test]
fn macro_rules_opaque_group_wrappers() {
    use carriers::*;

    /// `$n:literal` passes `-42` as `Group(None, [Punct('-'), Literal(42)])`.
    type WrappedNegHex = wrap_hex!(-0x2A, carriers::hex_nz, carriers::hex_d);
    type WrappedNegHexSep = wrap_hex!(neg 42);
    type WrappedNegZeroHex = wrap_hex!(-0, carriers::hex_nz, carriers::hex_d);
    assert_same::<WrappedNegHex, Neg<Step<hex_d::XA, Lead<hex_nz::X2>>>>();
    assert_same::<WrappedNegHexSep, WrappedNegHex>();
    assert_same::<WrappedNegZeroHex, Zero>();

    type WrappedNegBin = wrap_bin!(-10);
    type WrappedNegBinSep = wrap_bin!(neg 0b1010);
    type WrappedNegZeroBin = wrap_bin!(neg 0);
    assert_same::<WrappedNegBin, Neg<X0<X1<X0<One>>>>>();
    assert_same::<WrappedNegBinSep, WrappedNegBin>();
    assert_same::<WrappedNegZeroBin, Zero>();
}
