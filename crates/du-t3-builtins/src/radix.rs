//! Expansion for the 8 arbitrary-precision radix literal proc-macros:
//! binary (`builtin_nn_bin_lit!`, `builtin_bin_lit!`),
//! octal (`builtin_nn_oct_lit!`, `builtin_oct_lit!`),
//! decimal (`builtin_nn_dec_lit!`, `builtin_dec_lit!`), and
//! hexadecimal (`builtin_nn_hex_lit!`, `builtin_hex_lit!`).

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use quote::quote;

use crate::bigint::{BigUint, parse_signed_bigint, parse_unsigned_bigint};
use crate::parse::{LitError, apply_layer, apply_layer2, expect_path, split_top_level_commas};

/// Configuration for a positional radix literal family (base 8, 10, or 16).
struct PositionalSpec {
    /// Macro name for diagnostics (without trailing `!`).
    macro_name: &'static str,
    /// Target base (`8`, `10`, or `16`).
    radix: u8,
    /// Digit constructor prefix (`'O'`, `'D'`, or `'X'`).
    digit_prefix: char,
}

/// Emit `<mod_path>::<prefix><digit>` (uppercase hex `A..F`).
fn digit_path(mod_path: &TokenStream2, prefix: char, digit: u8) -> TokenStream2 {
    let ch = match digit {
        0..=9 => (b'0' + digit) as char,
        10..=15 => (b'A' + (digit - 10)) as char,
        _ => unreachable!("positional digit out of range"),
    };
    let ident = Ident::new(&format!("{prefix}{ch}"), Span::call_site());
    let mut out = mod_path.clone();
    out.extend(quote! { :: #ident });
    out
}

/// Encode a strictly positive integer into canonical Coq positive binary
/// (`One` = 1, `X0<P>` = 2*P, `X1<P>` = 2*P + 1, LSB outermost).
fn encode_positive_bin(
    mag: &BigUint,
    one: &TokenStream2,
    x0: &TokenStream2,
    x1: &TokenStream2,
) -> TokenStream2 {
    let bits_lsb = mag.to_digits_lsb(2);
    let (&msb, rest) = bits_lsb
        .split_last()
        .expect("encode_positive_bin called on positive integer");
    debug_assert_eq!(msb, 1);
    let mut acc = one.clone();
    for &bit in rest.iter().rev() {
        acc = if bit == 0 {
            apply_layer(x0, acc)
        } else {
            apply_layer(x1, acc)
        };
    }
    acc
}

/// Encode a strictly positive integer into LSB-first positional constructors:
/// `Lead<NzMod::{Prefix}{msb}>` wrapped outward by
/// `Step<DigitMod::{Prefix}{d}, High>` from MSB-1 down to LSB.
fn encode_positive_positional(
    mag: &BigUint,
    radix: u8,
    prefix: char,
    lead: &TokenStream2,
    step: &TokenStream2,
    nz_mod: &TokenStream2,
    digit_mod: &TokenStream2,
) -> TokenStream2 {
    let digits_lsb = mag.to_digits_lsb(radix);
    let (&msb, rest) = digits_lsb
        .split_last()
        .expect("encode_positive_positional called on positive integer");
    debug_assert!(msb >= 1 && msb < radix);
    let mut acc = apply_layer(lead, digit_path(nz_mod, prefix, msb));
    for &d in rest.iter().rev() {
        acc = apply_layer2(step, digit_path(digit_mod, prefix, d), acc);
    }
    acc
}

/// Expand `builtin_nn_bin_lit!(lit, Zero, Pos, One, X0, X1)`.
pub(crate) fn expand_nn_bin(input: TokenStream2) -> Result<TokenStream2, LitError> {
    const MACRO: &str = "builtin_nn_bin_lit";
    let args = split_top_level_commas(input);
    if args.len() != 6 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: expected `<lit>, <Zero>, <Pos>, <One>, <X0>, <X1>` (6 arguments, found {})",
                args.len()
            ),
        });
    }
    let mag = parse_unsigned_bigint(&args[0], MACRO)?;
    let zero = expect_path(&args[1], "`Zero`", MACRO)?;
    let pos = expect_path(&args[2], "`Pos`", MACRO)?;
    let one = expect_path(&args[3], "`One`", MACRO)?;
    let x0 = expect_path(&args[4], "`X0`", MACRO)?;
    let x1 = expect_path(&args[5], "`X1`", MACRO)?;
    if mag.is_zero() {
        Ok(zero)
    } else {
        Ok(apply_layer(&pos, encode_positive_bin(&mag, &one, &x0, &x1)))
    }
}

/// Expand `builtin_bin_lit!(lit, Zero, Pos, Neg, One, X0, X1)`.
pub(crate) fn expand_bin(input: TokenStream2) -> Result<TokenStream2, LitError> {
    const MACRO: &str = "builtin_bin_lit";
    let args = split_top_level_commas(input);
    if args.len() != 7 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: expected `<lit>, <Zero>, <Pos>, <Neg>, <One>, <X0>, <X1>` (7 arguments, found {})",
                args.len()
            ),
        });
    }
    let val = parse_signed_bigint(&args[0], MACRO)?;
    let zero = expect_path(&args[1], "`Zero`", MACRO)?;
    let pos = expect_path(&args[2], "`Pos`", MACRO)?;
    let neg = expect_path(&args[3], "`Neg`", MACRO)?;
    let one = expect_path(&args[4], "`One`", MACRO)?;
    let x0 = expect_path(&args[5], "`X0`", MACRO)?;
    let x1 = expect_path(&args[6], "`X1`", MACRO)?;
    if val.magnitude.is_zero() {
        Ok(zero)
    } else {
        let inner = encode_positive_bin(&val.magnitude, &one, &x0, &x1);
        let wrapper = if val.negative { &neg } else { &pos };
        Ok(apply_layer(wrapper, inner))
    }
}

/// Shared expansion for unsigned positional radix macros
/// (`builtin_nn_{oct,dec,hex}_lit!`).
fn expand_nn_positional(
    input: TokenStream2,
    spec: PositionalSpec,
) -> Result<TokenStream2, LitError> {
    let args = split_top_level_commas(input);
    if args.len() != 7 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{}!: expected `<lit>, <Zero>, <Pos>, <Lead>, <Step>, <NzMod>, <DigitMod>` (7 arguments, found {})",
                spec.macro_name,
                args.len()
            ),
        });
    }
    let mag = parse_unsigned_bigint(&args[0], spec.macro_name)?;
    let zero = expect_path(&args[1], "`Zero`", spec.macro_name)?;
    let pos = expect_path(&args[2], "`Pos`", spec.macro_name)?;
    let lead = expect_path(&args[3], "`Lead`", spec.macro_name)?;
    let step = expect_path(&args[4], "`Step`", spec.macro_name)?;
    let nz_mod = expect_path(&args[5], "`NzMod`", spec.macro_name)?;
    let digit_mod = expect_path(&args[6], "`DigitMod`", spec.macro_name)?;
    if mag.is_zero() {
        Ok(zero)
    } else {
        let inner = encode_positive_positional(
            &mag,
            spec.radix,
            spec.digit_prefix,
            &lead,
            &step,
            &nz_mod,
            &digit_mod,
        );
        Ok(apply_layer(&pos, inner))
    }
}

/// Shared expansion for signed positional radix macros
/// (`builtin_{oct,dec,hex}_lit!`).
fn expand_positional(
    input: TokenStream2,
    spec: PositionalSpec,
) -> Result<TokenStream2, LitError> {
    let args = split_top_level_commas(input);
    if args.len() != 8 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{}!: expected `<lit>, <Zero>, <Pos>, <Neg>, <Lead>, <Step>, <NzMod>, <DigitMod>` (8 arguments, found {})",
                spec.macro_name,
                args.len()
            ),
        });
    }
    let val = parse_signed_bigint(&args[0], spec.macro_name)?;
    let zero = expect_path(&args[1], "`Zero`", spec.macro_name)?;
    let pos = expect_path(&args[2], "`Pos`", spec.macro_name)?;
    let neg = expect_path(&args[3], "`Neg`", spec.macro_name)?;
    let lead = expect_path(&args[4], "`Lead`", spec.macro_name)?;
    let step = expect_path(&args[5], "`Step`", spec.macro_name)?;
    let nz_mod = expect_path(&args[6], "`NzMod`", spec.macro_name)?;
    let digit_mod = expect_path(&args[7], "`DigitMod`", spec.macro_name)?;
    if val.magnitude.is_zero() {
        Ok(zero)
    } else {
        let inner = encode_positive_positional(
            &val.magnitude,
            spec.radix,
            spec.digit_prefix,
            &lead,
            &step,
            &nz_mod,
            &digit_mod,
        );
        let wrapper = if val.negative { &neg } else { &pos };
        Ok(apply_layer(wrapper, inner))
    }
}

/// Expand `builtin_nn_oct_lit!(lit, Zero, Pos, Lead, Step, NzMod, DigitMod)`.
pub(crate) fn expand_nn_oct(input: TokenStream2) -> Result<TokenStream2, LitError> {
    expand_nn_positional(
        input,
        PositionalSpec {
            macro_name: "builtin_nn_oct_lit",
            radix: 8,
            digit_prefix: 'O',
        },
    )
}

/// Expand `builtin_oct_lit!(lit, Zero, Pos, Neg, Lead, Step, NzMod, DigitMod)`.
pub(crate) fn expand_oct(input: TokenStream2) -> Result<TokenStream2, LitError> {
    expand_positional(
        input,
        PositionalSpec {
            macro_name: "builtin_oct_lit",
            radix: 8,
            digit_prefix: 'O',
        },
    )
}

/// Expand `builtin_nn_dec_lit!(lit, Zero, Pos, Lead, Step, NzMod, DigitMod)`.
pub(crate) fn expand_nn_dec(input: TokenStream2) -> Result<TokenStream2, LitError> {
    expand_nn_positional(
        input,
        PositionalSpec {
            macro_name: "builtin_nn_dec_lit",
            radix: 10,
            digit_prefix: 'D',
        },
    )
}

/// Expand `builtin_dec_lit!(lit, Zero, Pos, Neg, Lead, Step, NzMod, DigitMod)`.
pub(crate) fn expand_dec(input: TokenStream2) -> Result<TokenStream2, LitError> {
    expand_positional(
        input,
        PositionalSpec {
            macro_name: "builtin_dec_lit",
            radix: 10,
            digit_prefix: 'D',
        },
    )
}

/// Expand `builtin_nn_hex_lit!(lit, Zero, Pos, Lead, Step, NzMod, DigitMod)`.
pub(crate) fn expand_nn_hex(input: TokenStream2) -> Result<TokenStream2, LitError> {
    expand_nn_positional(
        input,
        PositionalSpec {
            macro_name: "builtin_nn_hex_lit",
            radix: 16,
            digit_prefix: 'X',
        },
    )
}

/// Expand `builtin_hex_lit!(lit, Zero, Pos, Neg, Lead, Step, NzMod, DigitMod)`.
pub(crate) fn expand_hex(input: TokenStream2) -> Result<TokenStream2, LitError> {
    expand_positional(
        input,
        PositionalSpec {
            macro_name: "builtin_hex_lit",
            radix: 16,
            digit_prefix: 'X',
        },
    )
}
