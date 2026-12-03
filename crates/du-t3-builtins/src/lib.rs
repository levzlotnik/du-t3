//! `du-t3-builtins` — builtin proc-macros expanding Peano literals
//! (`builtin_nat_lit!`, `builtin_fin_lit!`).
//!
//! Both macros are syntactic: they expand an integer literal written in the
//! surface syntax into the corresponding nesting of constructor paths. The
//! constructors are passed in as paths, so the macros need no dependency on
//! `du-t3` and work with any `zenum` following the `du_t3::program!` ABI
//! (`Nat { Zero, Succ<N: Nat::AsTrait> }` and `Fin: <N: Nat::AsTrait> -> Type
//! { FZero<K>, FSucc<I> }`). Paths are resolved at the invocation site, so a
//! `macro_rules!` wrapper (see `impl Dom { pub macro_rules! lit { ... } }`)
//! stays usable from any crate that has the constructors in scope.
//!
//! The `du-t3` facade re-exports both macros as `du_t3::builtin_nat_lit!` and
//! `du_t3::builtin_fin_lit!`.
//!
//! # `builtin_nat_lit!(n, Zero, Succ)`
//!
//! `n` must be an unsuffixed non-negative integer literal (at most `256`). The expansion is `Zero` for `0` and `n` layers of `Succ`
//! otherwise:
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
//! # `builtin_fin_lit!(i below n, FZero, FSucc, Zero, Succ)`
//!
//! `i` and `n` are unsuffixed non-negative integer literals separated by the
//! identifier `below`, and `i` must be strictly below `n`. The expansion is
//! `i` layers of `FSucc` around `FZero<` `n - i - 1` layers of `Succ` around
//! `Zero` `>`, which inhabits `Fin<Succ^(n) Zero>`:
//!
//! ```text
//! 0 below 1  =>  FZero<Zero>
//! 0 below 3  =>  FZero<Succ<Succ<Zero>>>
//! 2 below 5  =>  FSucc<FSucc<FZero<Succ<Succ<Zero>>>>>
//! ```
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
//! An index that is not strictly below the bound (including any index below
//! `0`) is rejected with a spanned `compile_error!`:
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(5 below 5, FZero, FSucc, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(0 below 0, FZero, FSucc, Zero, Succ);
//! ```
//!
//! Malformed input is rejected too:
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(2, FZero, FSucc, Zero, Succ);
//! ```
//!
//! ```compile_fail
//! type Bad = du_t3_builtins::builtin_fin_lit!(2 below 5, FZero, FSucc, Zero);
//! ```

use proc_macro::TokenStream;
use proc_macro2::{Delimiter, Span, TokenStream as TokenStream2, TokenTree};
use quote::{quote, quote_spanned};

/// The largest value the literal macros expand, bounding the nesting depth of
/// the emitted constructor paths so a mistyped literal cannot produce a type
/// that overflows the trait solver's recursion limit.
const MAX_LITERAL: u64 = 256;

/// A spanned diagnostic, lowered to a `compile_error!`.
struct LitError {
    /// Span of the offending token.
    span: Span,
    /// The message.
    msg: String,
}

impl LitError {
    /// Lower the diagnostic to a spanned `compile_error!` token stream.
    fn into_compile_error(self) -> TokenStream2 {
        let msg = self.msg;
        quote_spanned! { self.span => compile_error!(#msg); }
    }
}

/// Expand `builtin_nat_lit!(<uint_literal>, <ZeroPath>, <SuccPath>)` into
/// `<ZeroPath>` (for `0`) or `<SuccPath><...<ZeroPath>...>` with one layer per
/// unit.
#[proc_macro]
pub fn builtin_nat_lit(input: TokenStream) -> TokenStream {
    match expand_nat(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Expand `builtin_fin_lit!(<idx> below <bound>, <FZeroPath>, <FSuccPath>,
/// <ZeroPath>, <SuccPath>)` into `<idx>` layers of `<FSuccPath>` around
/// `<FZeroPath><<bound - idx - 1> layers of <SuccPath> around <ZeroPath>>`.
#[proc_macro]
pub fn builtin_fin_lit(input: TokenStream) -> TokenStream {
    match expand_fin(input.into()) {
        Ok(ts) => ts.into(),
        Err(e) => e.into_compile_error().into(),
    }
}

/// Split a token stream at its top-level commas (angle-bracket-depth aware).
fn split_top_level_commas(ts: TokenStream2) -> Vec<TokenStream2> {
    let mut parts = Vec::new();
    let mut current: Vec<TokenTree> = Vec::new();
    let mut depth = 0usize;
    for token in ts {
        match &token {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                depth += 1;
                current.push(token);
            }
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => {
                depth -= 1;
                current.push(token);
            }
            TokenTree::Punct(p) if p.as_char() == ',' && depth == 0 => {
                if !current.is_empty() {
                    parts.push(current.drain(..).collect());
                }
            }
            _ => current.push(token),
        }
    }
    if !current.is_empty() {
        parts.push(current.into_iter().collect());
    }
    parts
}

/// Unwrap a fragment substituted from a `macro_rules!` wrapper: a
/// metavariable such as `$n:literal` reaches a proc-macro wrapped in an
/// invisible-delimiter group, which is unwrapped down to its single token.
fn unwrap_opaque(mut token: TokenTree) -> TokenTree {
    while let TokenTree::Group(group) = &token {
        if group.delimiter() != Delimiter::None {
            break;
        }
        let mut inner: Vec<TokenTree> = group.stream().into_iter().collect();
        if inner.len() != 1 {
            break;
        }
        token = inner.pop().expect("checked single token");
    }
    token
}

/// Unwrap every token of a fragment (see `unwrap_opaque`).
fn unwrap_opaque_all(frag: &TokenStream2) -> Vec<TokenTree> {
    frag.clone().into_iter().map(unwrap_opaque).collect()
}

/// Parse an unsuffixed non-negative integer literal token (decimal, `0x`,
/// `0o`, `0b`, or `_`-separated).
fn parse_uint_literal(token: &TokenTree) -> Option<u64> {
    let TokenTree::Literal(lit) = token else {
        return None;
    };
    let digits = lit.to_string().replace('_', "");
    let (radix, digits) = if let Some(rest) = digits.strip_prefix("0x") {
        (16, rest.to_string())
    } else if let Some(rest) = digits.strip_prefix("0o") {
        (8, rest.to_string())
    } else if let Some(rest) = digits.strip_prefix("0b") {
        (2, rest.to_string())
    } else {
        (10, digits)
    };
    u64::from_str_radix(&digits, radix).ok()
}

/// Interpret one argument as a non-negative integer literal, returning its
/// value and the span of its token.
fn expect_uint(
    token: &TokenTree,
    role: &str,
    macro_name: &str,
) -> Result<(u64, Span), LitError> {
    let token = unwrap_opaque(token.clone());
    let span = token.span();
    match parse_uint_literal(&token) {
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

/// Interpret one argument as a non-empty constructor path.
fn expect_path(
    frag: &TokenStream2,
    role: &str,
    macro_name: &str,
) -> Result<TokenStream2, LitError> {
    if frag.is_empty() {
        return Err(LitError {
            span: Span::call_site(),
            msg: format!("du_t3::{macro_name}!: expected the {role} path, found an empty argument"),
        });
    }
    Ok(frag.clone())
}

/// Wrap `inner` in `path<inner>`. The paths are emitted verbatim, so they
/// resolve at the invocation site.
fn apply_layer(path: &TokenStream2, inner: TokenStream2) -> TokenStream2 {
    let mut out = path.clone();
    out.extend(quote! { < #inner > });
    out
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
    let tokens = unwrap_opaque_all(frag);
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
fn expand_nat(input: TokenStream2) -> Result<TokenStream2, LitError> {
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
    let lit_tokens = unwrap_opaque_all(&args[0]);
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
fn expand_fin(input: TokenStream2) -> Result<TokenStream2, LitError> {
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
