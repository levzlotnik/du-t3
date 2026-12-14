//! Expansion for Peano literal macros (`builtin_nat_lit!`, `builtin_fin_lit!`).

use proc_macro2::{Span, TokenStream as TokenStream2, TokenTree};

use crate::parse::{
    LitError, apply_layer, expect_path, flatten_opaque, split_top_level_commas,
};

/// The largest value the Peano literal macros expand, bounding the nesting
/// depth of the emitted constructor paths so a mistyped literal cannot produce
/// a type that overflows the trait solver's recursion limit.
const MAX_LITERAL: u64 = 256;

/// Parse an unsuffixed non-negative integer literal token (decimal, `0x`/`0X`,
/// `0o`/`0O`, `0b`/`0B`, or `_`-separated) into `u64`.
fn parse_uint_literal(token: &TokenTree) -> Option<u64> {
    let TokenTree::Literal(lit) = token else {
        return None;
    };
    let digits = lit.to_string().replace('_', "");
    let (radix, digits) = if let Some(rest) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        (16, rest)
    } else if let Some(rest) = digits
        .strip_prefix("0o")
        .or_else(|| digits.strip_prefix("0O"))
    {
        (8, rest)
    } else if let Some(rest) = digits
        .strip_prefix("0b")
        .or_else(|| digits.strip_prefix("0B"))
    {
        (2, rest)
    } else {
        (10, digits.as_str())
    };
    u64::from_str_radix(digits, radix).ok()
}

/// Interpret one token as a bounded non-negative integer literal, returning
/// its value and span.
fn expect_uint(
    token: &TokenTree,
    role: &str,
    macro_name: &str,
) -> Result<(u64, Span), LitError> {
    let span = token.span();
    match parse_uint_literal(token) {
        Some(value) if value <= MAX_LITERAL => Ok((value, span)),
        Some(_) => Err(LitError {
            span,
            msg: format!(
                "du_t3::{macro_name}!: {role} `{token}` is too large; the supported maximum is `{MAX_LITERAL}`"
            ),
        }),
        None => Err(LitError {
            span,
            msg: format!(
                "du_t3::{macro_name}!: expected a non-negative integer literal for {role}, found `{token}`"
            ),
        }),
    }
}

/// Expand `n` Peano layers of `succ` around `zero`.
fn peano(n: u64, zero: &TokenStream2, succ: &TokenStream2) -> TokenStream2 {
    let mut acc = zero.clone();
    for _ in 0..n {
        acc = apply_layer(succ, acc);
    }
    acc
}

/// The first argument of `builtin_fin_lit!`: `<idx>` and `<bound>` literals
/// separated by the identifier `below`.
struct Below {
    /// The index.
    idx: u64,
    /// Span of the index literal.
    idx_span: Span,
    /// The bound.
    bound: u64,
}

/// Parse the leading `<idx> below <bound>` argument.
fn parse_below(frag: &TokenStream2) -> Result<Below, LitError> {
    const MACRO: &str = "builtin_fin_lit";
    let tokens = flatten_opaque(frag);
    let tokens = tokens.as_slice();
    let (idx_tok, bound_tok) = match tokens {
        [idx, TokenTree::Ident(below), bound] if *below == "below" => (idx, bound),
        _ => {
            return Err(LitError {
                span: tokens
                    .first()
                    .map(TokenTree::span)
                    .unwrap_or_else(Span::call_site),
                msg: format!("du_t3::{MACRO}!: expected `<idx> below <bound>`, found `{frag}`"),
            });
        }
    };
    let (idx, idx_span) = expect_uint(idx_tok, "the index", MACRO)?;
    let (bound, _) = expect_uint(bound_tok, "the bound", MACRO)?;
    Ok(Below {
        idx,
        idx_span,
        bound,
    })
}

/// The `builtin_nat_lit!` expansion.
pub(crate) fn expand_nat(input: TokenStream2) -> Result<TokenStream2, LitError> {
    const MACRO: &str = "builtin_nat_lit";
    let args = split_top_level_commas(input);
    if args.len() != 3 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: expected `<uint_literal>, <ZeroPath>, <SuccPath>` (3 arguments, found {})",
                args.len()
            ),
        });
    }
    let lit_tokens = flatten_opaque(&args[0]);
    let Some(lit_tok) = lit_tokens.as_slice().first() else {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!("du_t3::{MACRO}!: expected a non-negative integer literal for the literal"),
        });
    };
    if lit_tokens.len() != 1 {
        return Err(LitError {
            span: lit_tok.span(),
            msg: format!(
                "du_t3::{MACRO}!: expected a single non-negative integer literal for the literal, found `{}`",
                args[0]
            ),
        });
    }
    let (n, _) = expect_uint(lit_tok, "the literal", MACRO)?;
    let zero = expect_path(&args[1], "`Zero`", MACRO)?;
    let succ = expect_path(&args[2], "`Succ`", MACRO)?;
    Ok(peano(n, &zero, &succ))
}

/// The `builtin_fin_lit!` expansion.
pub(crate) fn expand_fin(input: TokenStream2) -> Result<TokenStream2, LitError> {
    const MACRO: &str = "builtin_fin_lit";
    let args = split_top_level_commas(input);
    if args.len() != 5 {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!(
                "du_t3::{MACRO}!: expected `<idx> below <bound>, <FZeroPath>, <FSuccPath>, <ZeroPath>, <SuccPath>` (5 arguments, found {})",
                args.len()
            ),
        });
    }
    let below = parse_below(&args[0])?;
    if below.idx >= below.bound {
        return Err(LitError {
            span: below.idx_span,
            msg: format!(
                "du_t3::{MACRO}!: Fin literal index {} must be strictly below bound {}",
                below.idx, below.bound
            ),
        });
    }
    let fzero = expect_path(&args[1], "`FZero`", MACRO)?;
    let fsucc = expect_path(&args[2], "`FSucc`", MACRO)?;
    let zero = expect_path(&args[3], "`Zero`", MACRO)?;
    let succ = expect_path(&args[4], "`Succ`", MACRO)?;
    let inner = peano(below.bound - below.idx - 1, &zero, &succ);
    let fzero_at = apply_layer(&fzero, inner);
    Ok(peano(below.idx, &fzero_at, &fsucc))
}
