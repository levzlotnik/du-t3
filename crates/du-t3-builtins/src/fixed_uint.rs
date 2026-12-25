//! Expansion for `builtin_uint_lit!` — parses an unsuffixed non-negative
//! integer literal (decimal, `0x`, `0o`, or `0b`, with `_` separators, up to
//! 4096 bits) into a balanced binary tree of canonical `Data<Pair<Hi, Lo>>`
//! doubling-tower normal forms down to 4-bit nibbles.

use proc_macro2::{Span, TokenStream as TokenStream2, TokenTree};

use crate::bigint::parse_unsigned_bigint;
use crate::parse::{
    LitError, apply_layer, apply_layer2, expect_path, flatten_opaque, split_top_level_commas,
};
use crate::str_lit::encode_nibble;

/// Parse the bit-width literal (`8`, `16`, `32`, ..., `4096`) and return
/// `(bits, levels)` where `levels = log2(bits / 4)` (1 for 8-bit, 10 for 4096-bit).
fn parse_width(frag: &TokenStream2, macro_name: &str) -> Result<(usize, usize), LitError> {
    let tokens = flatten_opaque(frag);
    let span = tokens
        .first()
        .map(TokenTree::span)
        .unwrap_or_else(Span::call_site);
    let raw = match tokens.as_slice() {
        [TokenTree::Literal(lit)] => lit.to_string(),
        _ => {
            return Err(LitError {
                span,
                msg: format!(
                    "du_t3::{macro_name}!: expected power-of-two bit width (8..=4096), found `{frag}`"
                ),
            });
        }
    };
    let bits: usize = raw.parse().map_err(|_| LitError {
        span,
        msg: format!(
            "du_t3::{macro_name}!: expected power-of-two bit width (8..=4096), found `{raw}`"
        ),
    })?;
    if !(4..=4096).contains(&bits) || !bits.is_power_of_two() {
        return Err(LitError {
            span,
            msg: format!(
                "du_t3::{macro_name}!: unsupported bit width `{bits}` (expected one of 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096)"
            ),
        });
    }
    let levels = (bits / 4).trailing_zeros() as usize;
    Ok((bits, levels))
}

/// Recursively emit a balanced binary tree over `nibbles_lsb` (`len == 2^level`).
/// `levels[0]` is `(TUint8::Data, TUint8::Pair)`, `levels[level - 1]` is the root level.
fn build_tree(
    nibbles_lsb: &[u8],
    level: usize,
    levels: &[(TokenStream2, TokenStream2)],
    nibble_data: &TokenStream2,
    false_path: &TokenStream2,
    true_path: &TokenStream2,
) -> TokenStream2 {
    if level == 0 {
        return encode_nibble(nibbles_lsb[0], nibble_data, false_path, true_path);
    }
    let mid = nibbles_lsb.len() / 2;
    let lo = build_tree(
        &nibbles_lsb[..mid],
        level - 1,
        levels,
        nibble_data,
        false_path,
        true_path,
    );
    let hi = build_tree(
        &nibbles_lsb[mid..],
        level - 1,
        levels,
        nibble_data,
        false_path,
        true_path,
    );
    let (data_path, pair_path) = &levels[level - 1];
    apply_layer(data_path, apply_layer2(pair_path, hi, lo))
}

/// Expand `builtin_uint_lit!(<bits>, <lit>, <NibbleData>, <False>, <True>, <Data8>, <Pair8>, ..., <DataW>, <PairW>)`.
pub(crate) fn expand_fixed_uint(input: TokenStream2) -> Result<TokenStream2, LitError> {
    const MACRO: &str = "builtin_uint_lit";
    let args = split_top_level_commas(input);
    if args.len() < 5 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: expected `<bits>, <lit>, <NibbleData>, <False>, <True>[, <Data8>, <Pair8>, ...]`"
            ),
        });
    }

    let (bits, num_levels) = parse_width(&args[0], MACRO)?;
    let expected_args = 5 + 2 * num_levels;
    if args.len() != expected_args {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: {bits}-bit literal requires {expected_args} arguments, found {}",
                args.len()
            ),
        });
    }

    let mag = parse_unsigned_bigint(&args[1], MACRO)?;
    if mag.bit_len() > bits {
        let span = flatten_opaque(&args[1])
            .first()
            .map(TokenTree::span)
            .unwrap_or_else(Span::call_site);
        return Err(LitError {
            span,
            msg: format!(
                "du_t3::{MACRO}!: literal requires {} bits, which exceeds {bits}-bit target width",
                mag.bit_len()
            ),
        });
    }

    let nibble_data = expect_path(&args[2], "`NibbleData`", MACRO)?;
    let false_path = expect_path(&args[3], "`False`", MACRO)?;
    let true_path = expect_path(&args[4], "`True`", MACRO)?;

    let mut level_paths = Vec::with_capacity(num_levels);
    for idx in 0..num_levels {
        let data_p = expect_path(&args[5 + 2 * idx], "`Data`", MACRO)?;
        let pair_p = expect_path(&args[5 + 2 * idx + 1], "`Pair`", MACRO)?;
        level_paths.push((data_p, pair_p));
    }

    let nibble_count = bits / 4;
    let mut nibbles_lsb = mag.to_digits_lsb(16);
    nibbles_lsb.resize(nibble_count, 0);

    Ok(build_tree(
        &nibbles_lsb,
        num_levels,
        &level_paths,
        &nibble_data,
        &false_path,
        &true_path,
    ))
}
