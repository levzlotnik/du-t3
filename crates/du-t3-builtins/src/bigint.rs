//! Pure-Rust arbitrary-precision integer parsing and radix conversion backed by
//! a base-256 `Vec<u8>` limb buffer (no external dependencies, no `u128` cap).

use proc_macro2::{Span, TokenStream as TokenStream2, TokenTree};

use crate::parse::{LitError, flatten_opaque};

/// Generous upper bound on literal bit-width (4096 bits = 1024 hex digits =
/// ~1233 decimal digits), preventing accidental multi-megabyte literals from
/// exhausting rustc's memory while comfortably supporting 256-bit, 512-bit,
/// and 4096-bit compile-time integers.
pub(crate) const MAX_BIGINT_BITS: usize = 4096;

/// Arbitrary-precision non-negative integer stored as base-256 limbs in
/// little-endian order with no trailing zero bytes (`0` is empty).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BigUint {
    /// Base-256 limbs, LSB first, with `limbs.last() != Some(&0)`.
    limbs: Vec<u8>,
}

impl BigUint {
    /// Construct canonical zero.
    pub(crate) fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    /// Whether the integer is zero.
    pub(crate) fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// Multiply `self` by `radix` (in `2..=16`) and add `digit` (`0..radix`).
    pub(crate) fn mul_add_small(&mut self, radix: u32, digit: u32) {
        let mut carry = digit;
        for limb in &mut self.limbs {
            let acc = (*limb as u32) * radix + carry;
            *limb = (acc & 0xFF) as u8;
            carry = acc >> 8;
        }
        while carry > 0 {
            self.limbs.push((carry & 0xFF) as u8);
            carry >>= 8;
        }
    }

    /// Divide `self` in place by `radix` (in `2..=16`), returning the
    /// remainder in `0..radix`.
    pub(crate) fn div_rem_small(&mut self, radix: u32) -> u32 {
        let mut rem = 0u32;
        for limb in self.limbs.iter_mut().rev() {
            let cur = (rem << 8) | (*limb as u32);
            *limb = (cur / radix) as u8;
            rem = cur % radix;
        }
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
        rem
    }

    /// Exact bit length (`0` for zero, `1` for `1`, `256` for `2^255 .. 2^256 - 1`).
    pub(crate) fn bit_len(&self) -> usize {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() - 1) * 8 + (8 - top.leading_zeros() as usize),
        }
    }

    /// Convert a positive integer into its base-`radix` digits in LSB-first
    /// order. Returns an empty vector for `0`.
    pub(crate) fn to_digits_lsb(&self, radix: u8) -> Vec<u8> {
        let mut copy = self.clone();
        let mut digits = Vec::new();
        while !copy.is_zero() {
            digits.push(copy.div_rem_small(radix as u32) as u8);
        }
        digits
    }
}

/// Arbitrary-precision signed integer whose zero representation is canonical
/// (`magnitude.is_zero()` implies `!negative`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SignedBigInt {
    /// `true` strictly for values `< 0`; `-0` normalizes to `false`.
    pub negative: bool,
    /// Absolute value.
    pub magnitude: BigUint,
}

/// Parse an unsuffixed non-negative integer literal string in decimal,
/// `0x`/`0X`, `0o`/`0O`, or `0b`/`0B` (with optional `_` separators).
fn parse_uint_str(raw: &str, span: Span, macro_name: &str) -> Result<BigUint, LitError> {
    if !raw.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return Err(LitError {
            span,
            msg: format!(
                "du_t3::{macro_name}!: expected an unsuffixed integer literal, found `{raw}`"
            ),
        });
    }
    let (radix, body) = if let Some(rest) = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
    {
        (16u32, rest)
    } else if let Some(rest) = raw
        .strip_prefix("0o")
        .or_else(|| raw.strip_prefix("0O"))
    {
        (8u32, rest)
    } else if let Some(rest) = raw
        .strip_prefix("0b")
        .or_else(|| raw.strip_prefix("0B"))
    {
        (2u32, rest)
    } else {
        (10u32, raw)
    };

    let mut value = BigUint::zero();
    let mut saw_digit = false;
    for byte in body.bytes() {
        if byte == b'_' {
            continue;
        }
        let digit = match byte {
            b'0'..=b'9' => (byte - b'0') as u32,
            b'a'..=b'f' => (byte - b'a' + 10) as u32,
            b'A'..=b'F' => (byte - b'A' + 10) as u32,
            _ => {
                return Err(LitError {
                    span,
                    msg: format!(
                        "du_t3::{macro_name}!: expected an unsuffixed integer literal, found `{raw}`"
                    ),
                });
            }
        };
        if digit >= radix {
            return Err(LitError {
                span,
                msg: format!(
                    "du_t3::{macro_name}!: invalid digit in base-{radix} integer literal `{raw}`"
                ),
            });
        }
        saw_digit = true;
        value.mul_add_small(radix, digit);
        if value.bit_len() > MAX_BIGINT_BITS {
            return Err(LitError {
                span,
                msg: format!(
                    "du_t3::{macro_name}!: integer literal exceeds the {MAX_BIGINT_BITS}-bit maximum"
                ),
            });
        }
    }

    if !saw_digit {
        return Err(LitError {
            span,
            msg: format!(
                "du_t3::{macro_name}!: expected at least one digit in integer literal `{raw}`"
            ),
        });
    }
    Ok(value)
}

/// Parse an unsigned (non-negative) arbitrary-precision integer literal
/// argument, rejecting leading `-`, floats, suffixes, and non-literals.
pub(crate) fn parse_unsigned_bigint(
    frag: &TokenStream2,
    macro_name: &str,
) -> Result<BigUint, LitError> {
    let tokens = flatten_opaque(frag);
    match tokens.as_slice() {
        [TokenTree::Literal(lit)] => parse_uint_str(&lit.to_string(), lit.span(), macro_name),
        _ => {
            let span = tokens
                .first()
                .map(TokenTree::span)
                .unwrap_or_else(Span::call_site);
            Err(LitError {
                span,
                msg: format!(
                    "du_t3::{macro_name}!: expected a non-negative unsuffixed integer literal, found `{frag}`"
                ),
            })
        }
    }
}

/// Parse a signed arbitrary-precision integer literal argument (accepting an
/// optional leading `-`, whether passed directly or through a `macro_rules!`
/// `$n:literal` / `-$n:literal` opaque group). Canonicalizes `-0` to `0`.
pub(crate) fn parse_signed_bigint(
    frag: &TokenStream2,
    macro_name: &str,
) -> Result<SignedBigInt, LitError> {
    let tokens = flatten_opaque(frag);
    let (raw_negative, raw_digits, span) = match tokens.as_slice() {
        [TokenTree::Literal(lit)] => {
            let s = lit.to_string();
            if let Some(rest) = s.strip_prefix('-') {
                (true, rest.to_string(), lit.span())
            } else {
                (false, s, lit.span())
            }
        }
        [TokenTree::Punct(p), TokenTree::Literal(lit)] if p.as_char() == '-' => {
            let s = lit.to_string();
            if s.starts_with('-') {
                return Err(LitError {
                    span: p.span(),
                    msg: format!(
                        "du_t3::{macro_name}!: expected an unsuffixed integer literal, found `{frag}`"
                    ),
                });
            }
            (true, s, lit.span())
        }
        _ => {
            let span = tokens
                .first()
                .map(TokenTree::span)
                .unwrap_or_else(Span::call_site);
            return Err(LitError {
                span,
                msg: format!(
                    "du_t3::{macro_name}!: expected an unsuffixed integer literal (with optional leading `-`), found `{frag}`"
                ),
            });
        }
    };
    let magnitude = parse_uint_str(&raw_digits, span, macro_name)?;
    let negative = raw_negative && !magnitude.is_zero();
    Ok(SignedBigInt {
        negative,
        magnitude,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    #[test]
    fn zero_and_negative_zero_canonicalize() {
        for ts in [quote!(0), quote!(0x0), quote!(0o0), quote!(0b0), quote!(00_00)] {
            let u = parse_unsigned_bigint(&ts, "test").expect("unsigned zero");
            assert!(u.is_zero());
            assert_eq!(u.bit_len(), 0);
            assert!(u.to_digits_lsb(16).is_empty());
        }
        for ts in [quote!(-0), quote!(-0x0), quote!(-0o0), quote!(-0b0)] {
            let s = parse_signed_bigint(&ts, "test").expect("signed -0");
            assert!(!s.negative, "-0 must canonicalize to non-negative zero");
            assert!(s.magnitude.is_zero());
        }
    }

    #[test]
    fn cross_base_conversions_match() {
        let from_dec = parse_unsigned_bigint(&quote!(255), "test").unwrap();
        let from_hex = parse_unsigned_bigint(&quote!(0xFF), "test").unwrap();
        let from_oct = parse_unsigned_bigint(&quote!(0o377), "test").unwrap();
        let from_bin = parse_unsigned_bigint(&quote!(0b1111_1111), "test").unwrap();
        assert_eq!(from_dec, from_hex);
        assert_eq!(from_hex, from_oct);
        assert_eq!(from_oct, from_bin);
        assert_eq!(from_dec.to_digits_lsb(16), vec![15, 15]);
        assert_eq!(from_dec.to_digits_lsb(10), vec![5, 5, 2]);
        assert_eq!(from_dec.to_digits_lsb(8), vec![7, 7, 3]);
        assert_eq!(from_dec.to_digits_lsb(2), vec![1, 1, 1, 1, 1, 1, 1, 1]);
    }

    /// `2^256 - 1` written in hex and in decimal must parse identically.
    #[test]
    fn bigint_exceeding_u128_converts_accurately() {
        let hex_max = quote!(0xFFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF_FFFF);
        let dec_max = quote!(115792089237316195423570985008687907853269984665640564039457584007913129639935);
        let a = parse_unsigned_bigint(&hex_max, "test").unwrap();
        let b = parse_unsigned_bigint(&dec_max, "test").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.bit_len(), 256);
        assert_eq!(a.to_digits_lsb(16), vec![15u8; 64]);
        assert_eq!(a.to_digits_lsb(2), vec![1u8; 256]);
    }

    #[test]
    fn bit_cap_enforced_at_4096_bits() {
        let ok_str = format!("0x{}", "F".repeat(1024));
        let ok = parse_uint_str(&ok_str, Span::call_site(), "test").unwrap();
        assert_eq!(ok.bit_len(), 4096);

        let too_big_str = format!("0x1{}", "0".repeat(1024));
        let err = parse_uint_str(&too_big_str, Span::call_site(), "test").unwrap_err();
        assert!(err.msg.contains("4096-bit maximum"));
    }

    #[test]
    fn rejects_suffixes_floats_and_negatives_on_unsigned() {
        for bad in [quote!(-1), quote!(1.5), quote!(42u8), quote!(0xFFu64), quote!("42")] {
            assert!(
                parse_unsigned_bigint(&bad, "test").is_err(),
                "expected `{bad}` to be rejected"
            );
        }
    }
}
