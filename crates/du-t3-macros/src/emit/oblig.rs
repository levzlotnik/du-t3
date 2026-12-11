//! Obligation rendering: explicit `where` predicates validated as standard
//! `Subject: Bound` form and extended with the callee obligations of the calls
//! they mention, plus the shared `where_obligs` / `user_where_obligs` entry
//! points used by every domain and clause-function emitter.

use proc_macro2::{Ident, Span, TokenStream, TokenTree};

use crate::analyze::{Oblig, collect_calls, dedup_obligs};
use crate::diagnostics::Error;

/// Whether a predicate has a top-level (depth-zero) single `:` subject
/// separator, i.e. is in `Subject: Bound` form.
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

/// Validate one explicit `where` predicate as standard `Subject: Bound` form.
pub fn normalize_where_pred(pred: &TokenStream) -> Result<TokenStream, Error> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let span = toks.first().map(|t| t.span()).unwrap_or_else(Span::call_site);
    if has_subject_colon(&toks) {
        return Ok(pred.clone());
    }
    Err(Error::new(
        span,
        "du_t3::program!: `where` predicates need a subject: write `Subject: Bound`",
    ))
}

/// Render explicit `where` predicates as validated obligations.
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
/// validated predicates plus the callee obligations of every `Callee::Call<...>`
/// they mention, so a predicate naming a `zfn` call stays well-formed on each
/// parameterized item it rides.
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
