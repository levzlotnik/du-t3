//! Obligation rendering: explicit `where` predicates validated as standard
//! `Subject: Bound` form.

use proc_macro2::{Span, TokenStream, TokenTree};

use crate::analyze::{BoundMode, Oblig, dedup_obligs, translate_where_pred};
use crate::diagnostics::Error;
use crate::ir::DomainIndexTable;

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

/// Validate one explicit `where` predicate as standard `Subject: Bound` form
/// (or the directional equality `Eval<L> = R`, which `translate_where_pred`
/// lowers to `L: HasEval<__NF = R>`).
pub fn normalize_where_pred(pred: &TokenStream) -> Result<TokenStream, Error> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let span = toks.first().map(|t| t.span()).unwrap_or_else(Span::call_site);
    if has_subject_colon(&toks) {
        return Ok(pred.clone());
    }
    if crate::analyze::bounds::split_eval_eq(pred).is_some() {
        return Ok(pred.clone());
    }
    Err(Error::new(
        span,
        "du_t3::program!: `where` predicates need a subject: write `Subject: Bound`",
    ))
}

/// Render explicit `where` predicates as validated obligations translated under `mode`.
pub fn user_where_obligs(
    where_preds: &[TokenStream],
    mode: BoundMode,
    table: Option<&DomainIndexTable>,
) -> Result<Vec<Oblig>, Error> {
    let mut out = Vec::new();
    for p in where_preds {
        let norm = normalize_where_pred(p)?;
        out.push(Oblig {
            pred: translate_where_pred(&norm, mode, table),
        });
    }
    Ok(dedup_obligs(out))
}
