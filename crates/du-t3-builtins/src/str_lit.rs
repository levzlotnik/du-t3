//! Expansion for `builtin_str_lit!` — parses a Rust string literal (normal or
//! raw, with standard escape sequences) into a type-level list of UTF-8 bytes
//! represented as pairs of 4-bit nibbles.

use proc_macro2::{Span, TokenStream as TokenStream2, TokenTree};

use crate::parse::{
    LitError, apply_layer, apply_layer2, expect_path, flatten_opaque, split_top_level_commas,
};

/// Upper bound on byte length for a single `builtin_str_lit!` expansion.
const MAX_STR_BYTES: usize = 256;

/// Parse a Rust string literal token (`"..."` or `r#"..."#`) into UTF-8 bytes.
fn parse_rust_str_literal(raw: &str, span: Span) -> Result<Vec<u8>, LitError> {
    if let Some(rest) = raw.strip_prefix('r') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        let after_hashes = &rest[hashes..];
        if !after_hashes.starts_with('"') {
            return Err(LitError {
                span,
                msg: format!("du_t3::builtin_str_lit!: expected a string literal, found `{raw}`"),
            });
        }
        let tail = &after_hashes[1..];
        let end_delim = format!("\"{}", "#".repeat(hashes));
        let Some(body) = tail.strip_suffix(&end_delim) else {
            return Err(LitError {
                span,
                msg: format!("du_t3::builtin_str_lit!: malformed raw string literal `{raw}`"),
            });
        };
        let bytes = body.as_bytes().to_vec();
        if bytes.len() > MAX_STR_BYTES {
            return Err(LitError {
                span,
                msg: format!(
                    "du_t3::builtin_str_lit!: string literal of {} bytes exceeds the {MAX_STR_BYTES}-byte maximum",
                    bytes.len()
                ),
            });
        }
        return Ok(bytes);
    }

    if !(raw.starts_with('"') && raw.ends_with('"') && raw.len() >= 2) {
        return Err(LitError {
            span,
            msg: format!("du_t3::builtin_str_lit!: expected a string literal, found `{raw}`"),
        });
    }

    let inner = &raw[1..raw.len() - 1];
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(esc) = chars.next() else {
            return Err(LitError {
                span,
                msg: "du_t3::builtin_str_lit!: trailing backslash in string literal".into(),
            });
        };
        match esc {
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            '0' => out.push('\0'),
            '\n' => {
                while matches!(chars.peek(), Some(' ' | '\t' | '\r' | '\n')) {
                    chars.next();
                }
            }
            'x' => {
                let h1 = chars.next().and_then(|c| c.to_digit(16));
                let h2 = chars.next().and_then(|c| c.to_digit(16));
                match (h1, h2) {
                    (Some(a), Some(b)) => {
                        let code = (a << 4) | b;
                        if code > 0x7F {
                            return Err(LitError {
                                span,
                                msg: "du_t3::builtin_str_lit!: `\\xNN` escape in string literal must be <= 0x7F".into(),
                            });
                        }
                        out.push(code as u8 as char);
                    }
                    _ => {
                        return Err(LitError {
                            span,
                            msg: "du_t3::builtin_str_lit!: invalid `\\xNN` escape".into(),
                        });
                    }
                }
            }
            'u' => {
                if chars.next() != Some('{') {
                    return Err(LitError {
                        span,
                        msg: "du_t3::builtin_str_lit!: expected `{` after `\\u`".into(),
                    });
                }
                let mut val: u32 = 0;
                let mut digits = 0usize;
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('_') => continue,
                        Some(c) => {
                            let Some(d) = c.to_digit(16) else {
                                return Err(LitError {
                                    span,
                                    msg: "du_t3::builtin_str_lit!: invalid hex digit in `\\u{...}`".into(),
                                });
                            };
                            val = val.saturating_mul(16).saturating_add(d);
                            digits += 1;
                        }
                        None => {
                            return Err(LitError {
                                span,
                                msg: "du_t3::builtin_str_lit!: unterminated `\\u{...}` escape".into(),
                            });
                        }
                    }
                }
                if digits == 0 || digits > 6 {
                    return Err(LitError {
                        span,
                        msg: "du_t3::builtin_str_lit!: invalid `\\u{...}` length".into(),
                    });
                }
                let Some(decoded) = char::from_u32(val) else {
                    return Err(LitError {
                        span,
                        msg: format!(
                            "du_t3::builtin_str_lit!: invalid Unicode scalar value 0x{val:X}"
                        ),
                    });
                };
                out.push(decoded);
            }
            other => {
                return Err(LitError {
                    span,
                    msg: format!("du_t3::builtin_str_lit!: unsupported escape `\\{other}`"),
                });
            }
        }
    }

    let bytes = out.into_bytes();
    if bytes.len() > MAX_STR_BYTES {
        return Err(LitError {
            span,
            msg: format!(
                "du_t3::builtin_str_lit!: string literal of {} bytes exceeds the {MAX_STR_BYTES}-byte maximum",
                bytes.len()
            ),
        });
    }
    Ok(bytes)
}

/// Encode a 4-bit nibble (`0..=15`) into `<NibbleData><B0, B1, B2, B3>` (LSB-first).
pub(crate) fn encode_nibble(
    nibble: u8,
    nibble_data: &TokenStream2,
    false_path: &TokenStream2,
    true_path: &TokenStream2,
) -> TokenStream2 {
    let bit = |i: u8| {
        if ((nibble >> i) & 1) == 1 {
            true_path.clone()
        } else {
            false_path.clone()
        }
    };
    let b0 = bit(0);
    let b1 = bit(1);
    let b2 = bit(2);
    let b3 = bit(3);
    quote::quote! { #nibble_data<#b0, #b1, #b2, #b3> }
}

/// Expand `builtin_str_lit!(<str_lit>, <Empty>, <Cons>, <Byte>, <NibbleData>, <False>, <True>)`.
pub(crate) fn expand_str(input: TokenStream2) -> Result<TokenStream2, LitError> {
    const MACRO: &str = "builtin_str_lit";
    let args = split_top_level_commas(input);
    if args.len() != 7 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: expected `<str_lit>, <Empty>, <Cons>, <Byte>, <NibbleData>, <False>, <True>` (7 arguments, found {})",
                args.len()
            ),
        });
    }

    let lit_tokens = flatten_opaque(&args[0]);
    let bytes = match lit_tokens.as_slice() {
        [TokenTree::Literal(lit)] => parse_rust_str_literal(&lit.to_string(), lit.span())?,
        _ => {
            let span = lit_tokens
                .first()
                .map(TokenTree::span)
                .unwrap_or_else(Span::call_site);
            return Err(LitError {
                span,
                msg: format!(
                    "du_t3::{MACRO}!: expected a Rust string literal, found `{}`",
                    args[0]
                ),
            });
        }
    };

    let empty = expect_path(&args[1], "`Empty`", MACRO)?;
    let cons = expect_path(&args[2], "`Cons`", MACRO)?;
    let byte_ctor = expect_path(&args[3], "`Byte`", MACRO)?;
    let nibble_data = expect_path(&args[4], "`NibbleData`", MACRO)?;
    let false_path = expect_path(&args[5], "`False`", MACRO)?;
    let true_path = expect_path(&args[6], "`True`", MACRO)?;

    let mut acc = empty;
    for &b in bytes.iter().rev() {
        let hi = encode_nibble((b >> 4) & 0x0F, &nibble_data, &false_path, &true_path);
        let lo = encode_nibble(b & 0x0F, &nibble_data, &false_path, &true_path);
        let byte_ty = apply_layer2(&byte_ctor, hi, lo);
        acc = apply_layer2(&cons, byte_ty, acc);
    }
    Ok(acc)
}

/// Helper kept adjacent to `str_lit` for unary path application tests.
#[allow(dead_code)]
fn _keep_apply_layer_used(p: &TokenStream2, inner: TokenStream2) -> TokenStream2 {
    apply_layer(p, inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_normal_escaped_and_raw_strings() {
        assert_eq!(
            parse_rust_str_literal(r#""hi\n\t\x41\u{00E9}""#, Span::call_site()).unwrap(),
            "hi\n\tA\u{00E9}".as_bytes()
        );
        assert_eq!(
            parse_rust_str_literal("r#\"a\"b\\c\"#", Span::call_site()).unwrap(),
            b"a\"b\\c"
        );
    }

    #[test]
    fn rejects_non_strings_and_overlong() {
        assert!(parse_rust_str_literal("42", Span::call_site()).is_err());
        let huge = format!("\"{}\"", "a".repeat(MAX_STR_BYTES + 1));
        assert!(parse_rust_str_literal(&huge, Span::call_site()).is_err());
    }
}
