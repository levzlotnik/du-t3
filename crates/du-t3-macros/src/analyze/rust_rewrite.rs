//! Rewrite DTT surface syntax inside the headers and bodies of regular Rust
//! items (`impl` / `unsafe impl` blocks and free functions) that live directly
//! inside a `du_t3::program!` block.
//!
//! A regular Rust item is emitted with its DTT surface syntax expanded to the
//! same ABI form the clause-function emitters produce:
//!
//! - `Dom::Value<Idx := Val>` index bindings expand to `Dom::Value<Idx: IsDefEq<Val>>`
//!   on evaluated `Value` parameters, or `Dom::Expr<__NF: Dom::Value<Idx: IsDefEq<Val>>>`
//!   on normalizable `Expr` expressions.
//! - `where L := R` predicates desugar to `L: IsDefEq<R>` (flipping to
//!   `R: IsDefEq<L>` when `L` is a bare `Value`-bounded parameter and `R` is not,
//!   preventing duplicate `HasEval::__NF` bounds).
//! - `where Eval<L> = R` predicates desugar to `L: HasEval<__NF = R>`.
//! - `where <ZfnApp><Args...>: Dom::Value<...>` predicates whose leading path
//!   is a registered `zfn` (same-block, `use ... is zfn`, or `extern ... is zfn`) lower `Dom::Value`
//!   to `Dom::Expr` (placing index constraints on `__NF: Dom::Value<...>`) and
//!   synthesize the callability obligation
//!   `Dtt::Evaluator: <ZfnPath>__CanCall<...>`.
//! - UFCS projections `<ZfnApp<Args...> as Dom::Value<...>>` whose subject is a
//!   registered `zfn` application lower `Dom::Value` to `Dom::Expr`.
//!
//! Every other token — plain Rust bounds, turbofish, expression bodies — is
//! copied verbatim, and delimited groups are recursed into so nested items and
//! UFCS projections are rewritten cleanly.

use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};
use quote::{format_ident, quote};

use crate::analyze::bounds::{
    BoundMode, dtt_bound_path, parse_value_bound, render_value_path, split_eval_eq,
    split_top_level_defeq, split_where_pred, translate_where_pred,
};
use crate::analyze::cancall::needs_eval_bridge;
use crate::convention::names;
use crate::ir::DomainIndexTable;
use crate::tokens::{
    angle_end, app, is_lifetime, leading_path, path_ts, single_ident, split_commas, split_top_level,
};

/// Rewrite one regular Rust item (an `impl` block or a free function) so its
/// DTT surface syntax expands to ABI form while every other token is copied
/// verbatim.
pub fn rewrite_rust_item(ts: TokenStream, table: &DomainIndexTable) -> TokenStream {
    let toks: Vec<TokenTree> = ts.into_iter().collect();
    rewrite_stream(&toks, table, &[])
}

/// Whether `id` is one of the MLTT domain point-judgement segments.
fn is_judgement(id: &Ident) -> bool {
    id == names::VALUE || id == names::TERM || id == names::DOMAIN_EXPR
}

/// Whether `bound` carries an evaluated `Dom::Value` judgement conjunct
/// (implying `HasEval<__NF = Self>`).
fn is_value_judgement(bound: &TokenStream) -> bool {
    dtt_bound_path(bound).is_some_and(|vp| vp.last == names::VALUE)
}

/// Whether `ts` is a bare identifier whose active ambient bound is an evaluated
/// `Dom::Value` judgement.
fn is_value_param(ts: &TokenStream, ambient: &[(Ident, TokenStream)]) -> bool {
    single_ident(ts).is_some_and(|id| {
        ambient
            .iter()
            .find(|(n, _)| *n == id)
            .is_some_and(|(_, b)| is_value_judgement(b))
    })
}

/// Rewrite one token slice: translate `where` clauses, expand inline
/// `Dom::Value<... := ...>` judgements, lower `<ZfnApp as Dom::Value>` UFCS
/// projections to `Dom::Expr`, and recurse into delimited groups.
///
/// `base_ambient` carries the `(parameter, bound)` pairs of enclosing outer
/// items; `item_bounds` accumulates only the current item's `<...>` generics
/// and `where`-clause bounds, is merged on top of `base_ambient` for that
/// item's `where` clause and `{ ... }` body, and is cleared after the item's
/// `{ ... }` body or `;` terminator so sibling methods never leak bounds into
/// each other.
fn rewrite_stream(
    toks: &[TokenTree],
    table: &DomainIndexTable,
    base_ambient: &[(Ident, TokenStream)],
) -> TokenStream {
    let mut out: Vec<TokenTree> = Vec::new();
    let mut marks = vec![0usize; toks.len() + 1];
    let mut item_bounds: Vec<(Ident, TokenStream)> = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        marks[i] = out.len();
        if let TokenTree::Ident(id) = &toks[i] {
            if id == "where" {
                out.push(toks[i].clone());
                let mut active = item_bounds.clone();
                active.extend(base_ambient.iter().cloned());
                let (preds, where_pairs, consumed) =
                    rewrite_where_clause(&toks[i + 1..], table, &active);
                let mut merged_item = where_pairs;
                merged_item.extend(item_bounds);
                item_bounds = merged_item;
                out.extend(preds);
                i += 1 + consumed;
                continue;
            }
            if id == "fn" || id == "impl" {
                item_bounds.clear();
                if let Some(bounds) = item_generic_bounds(toks, i) {
                    item_bounds = bounds;
                }
            }
            if is_judgement(id) {
                if let Some(close) = judgement_defeq_span(toks, i) {
                    let start = backwards_path_start(toks, i);
                    let span: TokenStream = toks[start..close].iter().cloned().collect();
                    if let Some(vp) = parse_value_bound(&span) {
                        out.truncate(marks[start]);
                        out.extend(render_value_path(&vp, &vp.last, Some(table)));
                        i = close;
                        continue;
                    }
                }
            }
        }
        if let TokenTree::Punct(p) = &toks[i] {
            if p.as_char() == '<' {
                if let Some((rewritten, close)) = rewrite_zfn_ufcs(toks, i, table) {
                    out.extend(rewritten);
                    i = close;
                    continue;
                }
            }
            if p.as_char() == ';' {
                item_bounds.clear();
            }
        }
        if let TokenTree::Group(g) = &toks[i] {
            match g.delimiter() {
                Delimiter::Brace => {
                    let mut inner_ambient = item_bounds;
                    item_bounds = Vec::new();
                    inner_ambient.extend(base_ambient.iter().cloned());
                    let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                    let rewritten = rewrite_stream(&inner, table, &inner_ambient);
                    let mut ng = Group::new(Delimiter::Brace, rewritten);
                    ng.set_span(g.span());
                    out.push(TokenTree::Group(ng));
                    i += 1;
                    continue;
                }
                Delimiter::Parenthesis | Delimiter::Bracket => {
                    let mut active = item_bounds.clone();
                    active.extend(base_ambient.iter().cloned());
                    let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                    let rewritten = rewrite_stream(&inner, table, &active);
                    let mut ng = Group::new(g.delimiter(), rewritten);
                    ng.set_span(g.span());
                    out.push(TokenTree::Group(ng));
                    i += 1;
                    continue;
                }
                Delimiter::None => {}
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out.into_iter().collect()
}

/// Rewrite a UFCS projection `<ZfnApp<Args...> as Dom::Value<...>>` into
/// `<ZfnApp<Args...> as Dom::Expr<...>>` when the subject is a registered
/// `zfn` application. Returns the rewritten tokens and the index just past the
/// closing `>`.
fn rewrite_zfn_ufcs(
    toks: &[TokenTree],
    open: usize,
    table: &DomainIndexTable,
) -> Option<(TokenStream, usize)> {
    let close = angle_end(toks, open)?;
    let inner = &toks[open + 1..close - 1];
    let mut depth = 0usize;
    let mut as_pos = None;
    for (k, t) in inner.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Ident(id) if id == "as" && depth == 0 => {
                as_pos = Some(k);
                break;
            }
            _ => {}
        }
    }
    let as_pos = as_pos?;
    let subj_toks = &inner[..as_pos];
    if !is_zfn_app_toks(subj_toks, table) {
        return None;
    }
    let trait_ts: TokenStream = inner[as_pos + 1..].iter().cloned().collect();
    let vp = parse_value_bound(&trait_ts)?;
    if vp.last != names::VALUE {
        return None;
    }
    let subj_ts: TokenStream = subj_toks.iter().cloned().collect();
    let expr_trait = render_zfn_expr_path(&vp);
    Some((quote! { <#subj_ts as #expr_trait> }, close))
}

/// Render a `ValuePath` whose subject is an unevaluated `zfn` application as
/// `Dom::Expr<Pos...>` (or `Dom::Expr<Pos..., __NF: Dom::Value<Pos..., ...>>`
/// when associated-type constraints are present, preserving exact `=` bindings
/// and lowering `:=` bindings to `IsDefEq`).
fn render_zfn_expr_path(vp: &crate::analyze::ValuePath) -> TokenStream {
    let mut expr_segs = vp.dom_segs.clone();
    expr_segs.push(Ident::new(names::DOMAIN_EXPR, Span::call_site()));
    let expr_head = path_ts(&expr_segs);
    if vp.indices.is_empty() {
        return app(expr_head, &vp.positional);
    }
    let mut expr_args: Vec<TokenStream> = vp.positional.clone();
    let mut val_args: Vec<TokenStream> = vp.positional.clone();
    for idx in &vp.indices {
        let name = &idx.name;
        let val = &idx.value;
        if idx.is_defeq {
            val_args.push(quote! { #name: IsDefEq<#val> });
        } else {
            val_args.push(quote! { #name = #val });
        }
    }
    let mut val_segs = vp.dom_segs.clone();
    val_segs.push(Ident::new(names::VALUE, Span::call_site()));
    let val_trait = app(path_ts(&val_segs), &val_args);
    expr_args.push(quote! { __NF: #val_trait });
    app(expr_head, &expr_args)
}

/// Rewrite the RHS bound of a `where` predicate whose subject is a registered
/// `zfn` application: lowers `Dom::Value<...>` conjuncts to `Dom::Expr<...>`
/// (preserving exact `=` and lowering `:=` to `IsDefEq` on `__NF`), while
/// keeping non-`Value` conjuncts (e.g. `OfType<T>`, plain Rust traits) intact.
fn rewrite_zfn_rhs_bound(rhs: &TokenStream, table: &DomainIndexTable) -> TokenStream {
    let mut out = Vec::new();
    for c in split_top_level(rhs, '+') {
        if let Some(vp) = parse_value_bound(&c) {
            if vp.last == names::VALUE {
                out.push(render_zfn_expr_path(&vp));
            } else if vp.indices.iter().any(|idx| idx.is_defeq) {
                out.push(render_value_path(&vp, &vp.last, Some(table)));
            } else {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    quote! { #(#out)+* }
}

/// Translate the predicates of one `where` clause. `toks` starts just after the
/// `where` keyword; the clause runs up to the next top-level `{ ... }` body or
/// `;` terminator (neither consumed). Returns the translated predicates joined
/// by commas, the `(param, bound)` pairs gathered from this clause, and the
/// number of tokens consumed.
fn rewrite_where_clause(
    toks: &[TokenTree],
    table: &DomainIndexTable,
    ambient: &[(Ident, TokenStream)],
) -> (TokenStream, Vec<(Ident, TokenStream)>, usize) {
    let mut end = toks.len();
    let mut angle = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => angle += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && angle > 0 => angle -= 1,
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace && angle == 0 => {
                end = i;
                break;
            }
            TokenTree::Punct(p) if p.as_char() == ';' && angle == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    let preds: TokenStream = toks[..end].iter().cloned().collect();
    let preds_frgs = split_top_level(&preds, ',');
    let where_pairs = where_pred_pairs(&preds_frgs);
    let mut merged: Vec<(Ident, TokenStream)> = where_pairs.clone();
    merged.extend(ambient.iter().cloned());
    let mut out = TokenStream::new();
    for (k, pred) in preds_frgs.iter().enumerate() {
        if k > 0 {
            out.extend(quote! { , });
        }
        if let Some((lhs, rhs)) = split_eval_eq(pred) {
            out.extend(quote! { #lhs: HasEval<__NF = #rhs> });
            if let Some(oblig) = zfn_cancall_for_subject(&lhs, table, &merged) {
                out.extend(quote! { , Dtt::Evaluator : #oblig });
            }
        } else if let Some((lhs, rhs)) = split_top_level_defeq(pred) {
            if is_value_param(&lhs, &merged) && !is_value_param(&rhs, &merged) {
                out.extend(quote! { #rhs: IsDefEq<#lhs> });
            } else {
                out.extend(quote! { #lhs: IsDefEq<#rhs> });
            }
            if let Some(oblig) = zfn_cancall_for_subject(&lhs, table, &merged) {
                out.extend(quote! { , Dtt::Evaluator : #oblig });
            }
        } else if let Some((lhs, rhs)) = split_where_pred(pred) {
            if let Some(oblig) = zfn_cancall_for_subject(&lhs, table, &merged) {
                let rewritten_rhs = rewrite_zfn_rhs_bound(&rhs, table);
                out.extend(quote! { #lhs: #rewritten_rhs , Dtt::Evaluator : #oblig });
            } else if pred_needs_translation(pred) {
                out.extend(translate_where_pred(pred, BoundMode::Verbatim, Some(table)));
            } else {
                out.extend(pred.clone());
            }
        } else if pred_needs_translation(pred) {
            out.extend(translate_where_pred(pred, BoundMode::Verbatim, Some(table)));
        } else {
            out.extend(pred.clone());
        }
    }
    (out, where_pairs, end)
}

/// Collect `(parameter, bound)` pairs from `X: Bound` `where` predicates with
/// a bare-identifier subject. Qualified-path subjects, `L := R` directional
/// bindings, and `Eval<L> = R` equalities contribute nothing.
fn where_pred_pairs(preds: &[TokenStream]) -> Vec<(Ident, TokenStream)> {
    let mut out = Vec::new();
    for pred in preds {
        let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
        let Some(TokenTree::Ident(first)) = toks.first() else {
            continue;
        };
        if toks.len() < 3
            || !matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':')
            || matches!(toks.get(2), Some(TokenTree::Punct(p)) if p.as_char() == '=')
        {
            continue;
        }
        let bound: TokenStream = toks[2..].iter().cloned().collect();
        if bound.is_empty() {
            continue;
        }
        out.push((first.clone(), bound));
    }
    out
}

/// Collect the `(parameter, bound)` pairs of the `<...>` generic list of the
/// `fn` / `impl` item whose keyword sits at `toks[kw]` (`fn` takes one name
/// segment before the list). `const` generics, lifetimes, unbounded parameters,
/// and default values contribute nothing.
fn item_generic_bounds(toks: &[TokenTree], kw: usize) -> Option<Vec<(Ident, TokenStream)>> {
    let mut j = kw + 1;
    if matches!(&toks[kw], TokenTree::Ident(id) if id == "fn") {
        j += 1;
    }
    if !matches!(toks.get(j), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let end = angle_end(toks, j)?;
    let inner: TokenStream = toks[j + 1..end - 1].iter().cloned().collect();
    Some(split_commas(&inner).iter().filter_map(generic_frag_bound).collect())
}

/// Parse one generic-list fragment (`Name[: Bound] [ = Default]`) into a
/// `(parameter, bound)` pair; `None` for `const` generics, lifetimes,
/// unbounded parameters, and boundsless defaults.
fn generic_frag_bound(frag: &TokenStream) -> Option<(Ident, TokenStream)> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    if toks.is_empty()
        || matches!(&toks[0], TokenTree::Ident(id) if id == "const")
        || matches!(&toks[0], TokenTree::Punct(p) if p.as_char() == '\'')
    {
        return None;
    }
    let mut depth = 0usize;
    let mut split = None;
    for (j, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == ':' && depth == 0 => {
                let next_colon =
                    matches!(toks.get(j + 1), Some(TokenTree::Punct(q)) if q.as_char() == ':');
                let prev_colon = matches!(
                    toks.get(j.wrapping_sub(1)),
                    Some(TokenTree::Punct(q)) if q.as_char() == ':'
                );
                if !next_colon && !prev_colon {
                    split = Some(j);
                    break;
                }
            }
            _ => {}
        }
    }
    let split = split?;
    let name = single_ident(&toks[..split].iter().cloned().collect())?;
    let mut end = toks.len();
    let mut depth = 0usize;
    for j in split + 1..toks.len() {
        match &toks[j] {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == '=' && depth == 0 => {
                let next_eq = matches!(
                    toks.get(j + 1),
                    Some(TokenTree::Punct(q)) if q.as_char() == '='
                );
                let prev_colon = matches!(
                    toks.get(j.wrapping_sub(1)),
                    Some(TokenTree::Punct(q)) if q.as_char() == ':'
                );
                if !next_eq && !prev_colon {
                    end = j;
                    break;
                }
            }
            _ => {}
        }
    }
    let bound: TokenStream = toks[split + 1..end].iter().cloned().collect();
    if bound.is_empty() {
        return None;
    }
    Some((name, bound))
}

/// Whether `toks` is a complete `<ZfnPath><Args...>` application whose leading
/// path is a registered `zfn` in `table`.
fn is_zfn_app_toks(toks: &[TokenTree], table: &DomainIndexTable) -> bool {
    let Some((segs, consumed)) = leading_path(toks) else {
        return false;
    };
    if !table.is_zfn(&segs, None) {
        return false;
    }
    if !matches!(toks.get(consumed), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return false;
    }
    let Some(close) = angle_end(toks, consumed) else {
        return false;
    };
    close == toks.len()
}

/// For a `where`-predicate subject `<ZfnPath><Args...>` whose leading path is
/// a registered `zfn` (same-block, `use ... is zfn`, or `extern ... is zfn`), synthesize the
/// callability obligation `<ZfnPath>__CanCall<Arg_0', ...>` (returned without
/// the leading `Dtt::Evaluator:` prefix).
fn zfn_cancall_for_subject(
    subject: &TokenStream,
    table: &DomainIndexTable,
    ambient: &[(Ident, TokenStream)],
) -> Option<TokenStream> {
    let toks: Vec<TokenTree> = subject.clone().into_iter().collect();
    let (segs, consumed) = leading_path(&toks)?;
    if !matches!(toks.get(consumed), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let close = angle_end(&toks, consumed)?;
    if close != toks.len() {
        return None;
    }
    if !table.is_zfn(&segs, None) {
        return None;
    }
    let inner: TokenStream = toks[consumed + 1..close - 1].iter().cloned().collect();
    let args = split_commas(&inner);
    if args.is_empty() {
        return None;
    }
    let last = segs.last()?;
    let cc = format_ident!("{}{}", last, names::CAN_CALL_SUFFIX);
    let prefix = &segs[..segs.len() - 1];
    let cc_head = if prefix.is_empty() {
        quote! { #cc }
    } else {
        let p = path_ts(prefix);
        quote! { #p::#cc }
    };
    let cc_args: Vec<TokenStream> = args
        .iter()
        .map(|a| bridge_zfn_arg(a, ambient))
        .collect();
    Some(app(cc_head, &cc_args))
}

/// Bridge one `zfn`-subject argument for a synthesized `__CanCall` obligation:
/// - raw when the argument is a lifetime, an `Eval<...>` application, or an
///   `AsType` former;
/// - raw when the argument is a bare identifier whose ambient bound is already
///   an evaluated `Dom::Value` (`HasEval<__NF = Self>`) or a plain Rust / `Type`
///   bound that does not need `Eval<...>`;
/// - `Eval<...>`-wrapped for bare identifiers with `Dom::Expr` / `OfType<T>`
///   bounds and for compound expressions (`zfn` calls, `zstruct` projections).
fn bridge_zfn_arg(a: &TokenStream, ambient: &[(Ident, TokenStream)]) -> TokenStream {
    if is_lifetime(a) || is_eval_app(a) || ends_with_as_type(a) {
        return a.clone();
    }
    if let Some(id) = single_ident(a) {
        return match ambient.iter().find(|(n, _)| *n == id) {
            Some((_, bound)) if !is_value_judgement(bound) && needs_eval_bridge(bound) => {
                quote! { Eval<#a> }
            }
            _ => a.clone(),
        };
    }
    quote! { Eval<#a> }
}

/// Whether `ts` is an `Eval<...>` application.
fn is_eval_app(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    leading_path(&toks).is_some_and(|(segs, _)| segs.len() == 1 && segs[0] == "Eval")
}

/// Whether the last segment of `ts`'s leading path is `AsType`.
fn ends_with_as_type(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    leading_path(&toks).is_some_and(|(segs, _)| segs.last().is_some_and(|s| s == names::AS_TYPE))
}

/// Whether a `where` predicate carries `Eval<L> = R` or `:=` surface syntax
/// that needs translation.
fn pred_needs_translation(pred: &TokenStream) -> bool {
    if split_eval_eq(pred).is_some() {
        return true;
    }
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    toks.iter().enumerate().any(|(i, t)| {
        matches!(t, TokenTree::Punct(p) if p.as_char() == ':')
            && !matches!(
                toks.get(i.wrapping_sub(1)),
                Some(TokenTree::Punct(q)) if q.as_char() == ':'
            )
            && matches!(
                toks.get(i + 1),
                Some(TokenTree::Punct(q)) if q.as_char() == '='
            )
    })
}

/// If `toks[i]` is a judgement segment preceded by `::` and followed by a
/// `<...>` whose arguments hold a top-level `:=` index binding, return the
/// index just past the matching `>`.
fn judgement_defeq_span(toks: &[TokenTree], i: usize) -> Option<usize> {
    let is_colon = |j: usize| {
        matches!(toks.get(j), Some(TokenTree::Punct(p)) if p.as_char() == ':')
    };
    if !is_colon(i.wrapping_sub(1)) || !is_colon(i.wrapping_sub(2)) {
        return None;
    }
    let open = i + 1;
    if !matches!(toks.get(open), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let close = angle_end(toks, open)?;
    if !inner_has_colon_eq(toks, open, close) {
        return None;
    }
    Some(close)
}

/// Index of the first segment of the `::`-separated path ending at `toks[i]`.
fn backwards_path_start(toks: &[TokenTree], i: usize) -> usize {
    let is_colon = |j: usize| {
        matches!(toks.get(j), Some(TokenTree::Punct(p)) if p.as_char() == ':')
    };
    let mut start = i;
    while start >= 3
        && is_colon(start - 1)
        && is_colon(start - 2)
        && matches!(toks.get(start - 3), Some(TokenTree::Ident(_)))
    {
        start -= 3;
    }
    start
}

/// Whether the angle arguments `toks[open + 1 .. close - 1]` contain a
/// top-level `:=` (a depth-zero `:` immediately followed by `=`, not `::`).
fn inner_has_colon_eq(toks: &[TokenTree], open: usize, close: usize) -> bool {
    let mut depth = 0usize;
    let mut j = open + 1;
    while j + 1 < close {
        match &toks[j] {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == ':' && depth == 0 => {
                let prev_colon = matches!(
                    toks.get(j.wrapping_sub(1)),
                    Some(TokenTree::Punct(q)) if q.as_char() == ':'
                );
                let next_eq = matches!(
                    toks.get(j + 1),
                    Some(TokenTree::Punct(q)) if q.as_char() == '='
                );
                if next_eq && !prev_colon {
                    return true;
                }
            }
            _ => {}
        }
        j += 1;
    }
    false
}
