//! Obligation rendering: explicit `where` predicates normalized into
//! `Subject: Bound` form and extended with the callee obligations of the calls
//! they mention, plus the shared `where_obligs` / `user_where_obligs` entry
//! points used by every domain and clause-function emitter.

use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::{collect_calls, dedup_obligs, Oblig};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::tokens::{angle_end, leading_path, split_commas};

/// Whether a predicate has a top-level (depth-zero) single `:` subject
/// separator, i.e. is already in `Subject: Bound` form.
fn has_subject_colon(toks: &[TokenTree]) -> bool {
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p)
                if p.as_char() == ':' && depth == 0
                    && !matches!(toks.get(i + 1), Some(TokenTree::Punct(q)) if q.as_char() == ':')
                    && !matches!(i.checked_sub(1).map(|j| &toks[j]), Some(TokenTree::Punct(q)) if q.as_char() == ':') =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

/// Normalize one explicit `where` predicate into `Subject: Bound` form. Rust
/// `where` clauses require a subject, so a bare kernel judgement
/// `AssertEq<L, R>` — whose subject is unambiguously its first type argument —
/// is sugar for `L: AssertEq<R>`; any other subjectless predicate is rejected.
/// Empty argument fragments (a trailing comma, as in `AssertEq<A, B,>`) are
/// ignored when pairing the two arguments.
pub fn normalize_where_pred(pred: &TokenStream) -> Result<TokenStream, Error> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let span = toks.first().map(|t| t.span()).unwrap_or_else(Span::call_site);
    if has_subject_colon(&toks) {
        return Ok(pred.clone());
    }
    let bare = (|| {
        let (segs, idx) = leading_path(&toks)?;
        if segs.last()? != names::ASSERT_EQ {
            return None;
        }
        if angle_end(&toks, idx)? != toks.len() {
            return None;
        }
        let inner: TokenStream = toks[idx + 1..toks.len() - 1].iter().cloned().collect();
        let mut args: Vec<TokenStream> = split_commas(&inner)
            .into_iter()
            .filter(|a| !a.is_empty())
            .collect();
        if args.len() != 2 {
            return None;
        }
        let rhs = args.pop()?;
        let lhs = args.pop()?;
        let path: TokenStream = toks[..idx].iter().cloned().collect();
        Some(quote! { #lhs: #path<#rhs> })
    })();
    bare.ok_or_else(|| {
        Error::new(
            span,
            "du_t3::program!: `where` predicates need a subject: write `Subject: Bound` (a bare `AssertEq<L, R>` is accepted as `L: AssertEq<R>`)",
        )
    })
}

/// Render explicit `where` predicates as (normalized) obligations.
pub fn where_obligs(preds: &[TokenStream]) -> Result<Vec<Oblig>, Error> {
    let mut out = Vec::new();
    for p in preds {
        out.push(Oblig {
            pred: normalize_where_pred(p)?,
        });
    }
    Ok(dedup_obligs(out))
}

/// The explicit `where` obligations of a domain or clause-function: the
/// normalized predicates plus the callee obligations of every
/// `Callee::Call<...>` / `Sig::Apply<...>` they mention, so a predicate naming
/// a `zfn` call stays well-formed on each parameterized item it rides.
pub fn user_where_obligs(
    telescope: &[(Ident, TokenStream)],
    where_preds: &[TokenStream],
) -> Result<Vec<Oblig>, Error> {
    let mut out = where_obligs(where_preds)?;
    for p in where_preds {
        out.extend(collect_calls(p, telescope));
    }
    Ok(dedup_obligs(out))
}
