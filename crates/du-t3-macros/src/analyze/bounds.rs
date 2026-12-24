//! Bound parsing and the 3-rule MLTT + NbE macro convention.
//!
//! - **Rule 1 (`Path::Value<...>`)**:
//!   - Weakening (`BoundMode::Weak`): `Path::Value<...>` -> `Path::Term<...>`.
//!   - Canonicalization (`BoundMode::Canonical`): `Path::Value<...>` ->
//!     `Path::Canonical<...>` with `Idx: IsDefEq<Expr>` (or `Idx = Expr` for
//!     indices whose declared bound does not imply `NormalForm`).
//!   - Raw value (`BoundMode::RawValue` / `BoundMode::Verbatim`): keeps
//!     `Path::Value<...>` (or the judgement written) with `Idx: IsDefEq<Expr>`
//!     (or `Idx = Expr` for non-`NormalForm` indices).
//! - **Rule 2**: arbitrary non-`::Value` trait bounds (`Copy`, `Type`, user
//!   Rust traits) are copied verbatim.
//! - **Rule 3 (`AnyTrait + OfType<SomeAsType>`)**: when weakening, strip
//!   plain Rust conjuncts while preserving `OfType<SomeAsType>` and any
//!   sibling DTT `::Value` conjuncts.

use proc_macro2::{Group, Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::convention::names as abi;
use crate::ir::DomainIndexTable;
use crate::tokens::{
    angle_end, app, leading_path, path_ts, single_ident, split_commas, split_top_level,
};

/// A pre-rendered `where`-clause obligation predicate.
#[derive(Clone)]
pub struct Oblig {
    /// The rendered trait-bound predicate.
    pub pred: TokenStream,
}

/// Deduplicate obligations while preserving first-seen order.
pub fn dedup_obligs(obligs: Vec<Oblig>) -> Vec<Oblig> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for o in obligs {
        let key = o.pred.to_string();
        if !seen.contains(&key) {
            seen.push(key);
            out.push(o);
        }
    }
    out
}

/// One associated-index binding `Idx[: Bound] = Value` (or `Idx[: Bound] := Value`)
/// inside `Dom::Value<...>`.
#[derive(Clone)]
pub struct IndexArg {
    /// Index associated-type name (e.g. `N`, `Rows`, `Cols`).
    pub name: Ident,
    /// Optional explicit index bound written after `:`.
    pub explicit_bound: Option<TokenStream>,
    /// Bound index expression.
    pub value: TokenStream,
    /// Whether the binding was written with `:=`, routing the index through
    /// `IsDefEq` instead of exact associated-type equality.
    pub is_defeq: bool,
}

/// Parsed view of `Domain::Value<Positional..., Idx[: Bound] = Val, ...>`.
#[derive(Clone)]
pub struct ValuePath {
    /// Domain path without the trailing judgement segment (`Value`/`Term`/`Canonical`).
    pub dom_path: TokenStream,
    /// Domain path segments without the trailing judgement segment.
    pub dom_segs: Vec<Ident>,
    /// Positional generic arguments (lifetimes and type/domain parameters).
    pub positional: Vec<TokenStream>,
    /// Associated-index bindings (`Idx[: Bound] = Val`).
    pub indices: Vec<IndexArg>,
    /// Trailing judgement segment name as written (`Value`, `Term`, `Canonical`).
    pub last: String,
}

/// Whether `id` is one of the MLTT domain point-judgement segments.
fn is_judgement_segment(id: &Ident) -> bool {
    id == abi::VALUE || id == abi::TERM || id == abi::DOMAIN_EXPR
}

/// Split a single comma fragment on its top-level (depth 0) `=`.
fn split_top_level_eq(frag: &TokenStream) -> Option<(TokenStream, TokenStream)> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == '=' && depth == 0 => {
                let lhs: TokenStream = toks[..i].iter().cloned().collect();
                let rhs: TokenStream = toks[i + 1..].iter().cloned().collect();
                return Some((lhs, rhs));
            }
            _ => {}
        }
    }
    None
}

/// Parse one angle-bracket fragment as an `IndexArg` (`Idx[: Bound] = Val`, or
/// the definitional-equality form `Idx[: Bound] := Val`). A `:` immediately
/// before the top-level `=` is the `:=` marker: it is stripped and recorded via
/// [`IndexArg::is_defeq`], while any explicit `: Bound` (as in
/// `Idx: TNat::Value := Val`) is preserved in `explicit_bound`.
pub fn parse_index_arg(frag: &TokenStream) -> Option<IndexArg> {
    let (lhs, rhs) = split_top_level_eq(frag)?;
    if rhs.is_empty() {
        return None;
    }
    let mut ltoks: Vec<TokenTree> = lhs.into_iter().collect();
    let is_defeq = ltoks.len() >= 2
        && matches!(
            ltoks.last(),
            Some(TokenTree::Punct(p)) if p.as_char() == ':'
        )
        && !matches!(
            ltoks.get(ltoks.len() - 2),
            Some(TokenTree::Punct(p)) if p.as_char() == ':'
        );
    if is_defeq {
        ltoks.pop();
    }
    let TokenTree::Ident(name) = ltoks.first()? else {
        return None;
    };
    let explicit_bound = if ltoks.len() == 1 {
        None
    } else if ltoks.len() >= 3
        && matches!(&ltoks[1], TokenTree::Punct(p) if p.as_char() == ':')
        && !matches!(&ltoks[2], TokenTree::Punct(p) if p.as_char() == ':')
    {
        Some(ltoks[2..].iter().cloned().collect())
    } else {
        return None;
    };
    Some(IndexArg {
        name: name.clone(),
        explicit_bound,
        value: rhs,
        is_defeq,
    })
}

/// Parse one `Idx: IsDefEq<Val>` associated-type bound fragment (used to keep
/// `translate_bound` idempotent when re-translating already-rendered bounds).
fn parse_is_def_eq_arg(frag: &TokenStream) -> Option<IndexArg> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    if toks.len() < 4 {
        return None;
    }
    let TokenTree::Ident(name) = &toks[0] else {
        return None;
    };
    if !matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':')
        || matches!(&toks[2], TokenTree::Punct(p) if p.as_char() == ':')
    {
        return None;
    }
    let rhs: TokenStream = toks[2..].iter().cloned().collect();
    let rtoks: Vec<TokenTree> = rhs.into_iter().collect();
    let (segs, consumed) = leading_path(&rtoks)?;
    if segs.last().is_none_or(|s| s != "IsDefEq") {
        return None;
    }
    if !matches!(rtoks.get(consumed), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let end = angle_end(&rtoks, consumed)?;
    if end != rtoks.len() {
        return None;
    }
    let val: TokenStream = rtoks[consumed + 1..end - 1].iter().cloned().collect();
    Some(IndexArg {
        name: name.clone(),
        explicit_bound: None,
        value: val,
        is_defeq: true,
    })
}

/// Parse a `__NF: Dom::Value<...>` fragment emitted by `render_value_path`
/// and return its embedded `IndexArg`s so `translate_bound` stays idempotent.
fn parse_nf_canon_indices(frag: &TokenStream) -> Option<Vec<IndexArg>> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    if toks.len() < 4
        || !matches!(&toks[0], TokenTree::Ident(id) if id == abi::NF_ASSOC)
        || !matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':')
        || matches!(&toks[2], TokenTree::Punct(p) if p.as_char() == ':')
    {
        return None;
    }
    let rhs: TokenStream = toks[2..].iter().cloned().collect();
    let inner_vp = parse_value_bound(&rhs)?;
    if inner_vp.last != abi::VALUE {
        return None;
    }
    Some(inner_vp.indices)
}

/// Parse a single bound conjunct `Path::Value<...>` (or `Term` / `Canonical`).
pub fn parse_value_bound(ts: &TokenStream) -> Option<ValuePath> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    if toks.is_empty() {
        return None;
    }
    let (mut segs, consumed) = leading_path(&toks)?;
    if segs.len() < 2 || !is_judgement_segment(segs.last()?) {
        return None;
    }
    let last = segs.pop()?.to_string();
    let mut positional = Vec::new();
    let mut indices = Vec::new();
    if consumed < toks.len() {
        if !matches!(&toks[consumed], TokenTree::Punct(p) if p.as_char() == '<') {
            return None;
        }
        let end = angle_end(&toks, consumed)?;
        if end != toks.len() {
            return None;
        }
        let inner: TokenStream = toks[consumed + 1..end - 1].iter().cloned().collect();
        for frag in split_commas(&inner) {
            if let Some(nf_idxs) = parse_nf_canon_indices(&frag) {
                indices.extend(nf_idxs);
            } else if let Some(idx) = parse_index_arg(&frag) {
                indices.push(idx);
            } else if let Some(idx) = parse_is_def_eq_arg(&frag) {
                indices.push(idx);
            } else if !frag.is_empty() {
                positional.push(frag);
            }
        }
    }
    let dom_path = path_ts(&segs);
    Some(ValuePath {
        dom_path,
        dom_segs: segs,
        positional,
        indices,
        last,
    })
}

/// Whether an index's declared bound implies `HasEval` (allowing `IsDefEq`
/// comparison rather than exact associated-type equality `=`).
pub fn bound_implies_has_eval(bound: &TokenStream) -> bool {
    if bound.is_empty() {
        return false;
    }
    for c in split_top_level(bound, '+') {
        if single_ident(&c)
            .is_some_and(|id| id == abi::TYPE || id == abi::HAS_EVAL || id == abi::NORMALIZES)
        {
            return true;
        }
        if parse_of_type(&c).is_some() {
            return true;
        }
        if let Some(vp) = parse_value_bound(&c) {
            if vp.last != abi::TERM {
                return true;
            }
        }
    }
    false
}

/// Whether an index `idx_name` on `vp` uses `IsDefEq` (true by default for
/// external domains unless an explicit non-`Normalizes` bound was given, and
/// exact against `table` for same-block domains). An `Idx := Val` binding
/// (`idx.is_defeq`) is always definitional, regardless of any explicit `: Bound`
/// preserved alongside it.
pub fn index_uses_def_eq(
    vp: &ValuePath,
    idx: &IndexArg,
    table: Option<&DomainIndexTable>,
) -> bool {
    if idx.is_defeq {
        return true;
    }
    if let Some(explicit) = &idx.explicit_bound {
        return bound_implies_has_eval(explicit);
    }
    if let Some(tbl) = table {
        if let Some(dom_short) = vp.dom_segs.last() {
            if let Some(dom) = tbl.domain(&dom_short.to_string()) {
                if let Some(decl) = dom.indices.iter().find(|p| p.name == idx.name) {
                    return decl
                        .bound
                        .as_ref()
                        .is_some_and(bound_implies_has_eval);
                }
            }
        }
    }
    true
}

/// Render a `ValuePath` with trailing judgement `last_seg`, translating index
/// bindings to `Idx: IsDefEq<Expr>` (or `Idx = Expr` for non-`Normalizes` indices).
///
/// Under the flipped `Expr` orientation (`Self::Idx: IsDefEq<Eval<Self>::Idx>`),
/// `IsDefEq` index constraints on `Dom::Expr<...>` are placed on `__NF: Dom::Value<...>`
/// so `Self::Idx` never receives duplicate `HasEval::__NF` bounds (`E0284`).
pub fn render_value_path(
    vp: &ValuePath,
    last_seg: &str,
    table: Option<&DomainIndexTable>,
) -> TokenStream {
    let mut segs = vp.dom_segs.clone();
    segs.push(Ident::new(last_seg, Span::call_site()));
    let head = path_ts(&segs);
    if last_seg == abi::DOMAIN_EXPR
        && vp
            .indices
            .iter()
            .any(|idx| index_uses_def_eq(vp, idx, table))
    {
        let mut expr_args: Vec<TokenStream> = vp.positional.clone();
        let mut val_args: Vec<TokenStream> = vp.positional.clone();
        for idx in &vp.indices {
            let name = &idx.name;
            let val = &idx.value;
            if index_uses_def_eq(vp, idx, table) {
                val_args.push(quote! { #name: IsDefEq<#val> });
            } else {
                expr_args.push(quote! { #name = #val });
            }
        }
        let mut vsegs = vp.dom_segs.clone();
        vsegs.push(Ident::new(abi::VALUE, Span::call_site()));
        let val_trait = app(path_ts(&vsegs), &val_args);
        expr_args.push(quote! { __NF: #val_trait });
        return app(head, &expr_args);
    }
    let mut args: Vec<TokenStream> = vp.positional.clone();
    for idx in &vp.indices {
        let name = &idx.name;
        let val = &idx.value;
        if index_uses_def_eq(vp, idx, table) {
            args.push(quote! { #name: IsDefEq<#val> });
        } else {
            args.push(quote! { #name = #val });
        }
    }
    app(head, &args)
}

/// Render the evaluated `Value` form of a `ValuePath`.
pub fn canonical_path(vp: &ValuePath, table: Option<&DomainIndexTable>) -> TokenStream {
    render_value_path(vp, abi::VALUE, table)
}

/// Parse an `OfType<T>` bound conjunct and return its inner `T`.
pub fn parse_of_type(ts: &TokenStream) -> Option<TokenStream> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let (segs, consumed) = leading_path(&toks)?;
    if segs.last().is_none_or(|s| s != abi::OF_TYPE) {
        return None;
    }
    if consumed >= toks.len()
        || !matches!(&toks[consumed], TokenTree::Punct(p) if p.as_char() == '<')
    {
        return None;
    }
    let end = angle_end(&toks, consumed)?;
    if end != toks.len() {
        return None;
    }
    Some(toks[consumed + 1..end - 1].iter().cloned().collect())
}

/// Whether `ts` is `OfType<...::AsType<...>>` (Rule 3 trigger).
fn is_of_type_as_type(ts: &TokenStream) -> bool {
    let Some(inner) = parse_of_type(ts) else {
        return false;
    };
    let toks: Vec<TokenTree> = inner.into_iter().collect();
    let Some((segs, _)) = leading_path(&toks) else {
        return false;
    };
    segs.last().is_some_and(|s| s == abi::AS_TYPE)
}

/// Bound-translation modes for the 3-rule convention.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BoundMode {
    /// Weakening (Rule 1 + Rule 3): `Path::Value` / `Path::Expr` -> `Path::Term`,
    /// `OfType<T>` -> `InferType<Type: IsDefEq<T>>`, stripping plain Rust
    /// conjuncts when paired with `OfType<...::AsType>`.
    Weak,
    /// Preserves the written judgement (`Value`/`Expr`/`Term`, `OfType<T>`)
    /// and copies all non-DTT conjuncts verbatim (Rule 2).
    Verbatim,
    /// `Path::Value` / `Path::Expr` -> `Path::Value` (evaluated normal form).
    Canonical,
    /// `Path::Value` / `Path::Expr` -> `Path::Expr` (normalizable expression).
    RawValue,
}

/// Translate one bound under the 3-rule convention.
pub fn translate_bound(
    bound: &TokenStream,
    mode: BoundMode,
    table: Option<&DomainIndexTable>,
) -> TokenStream {
    if bound.is_empty() {
        return TokenStream::new();
    }
    let conjuncts = split_top_level(bound, '+');
    if conjuncts.is_empty() {
        return bound.clone();
    }
    let strip_rust_for_rule3 =
        mode == BoundMode::Weak && conjuncts.iter().any(is_of_type_as_type);
    let mut out = Vec::new();
    for c in conjuncts {
        if strip_rust_for_rule3
            && parse_of_type(&c).is_none()
            && parse_value_bound(&c).is_none()
        {
            continue;
        }
        if let Some(vp) = parse_value_bound(&c) {
            let translated = match mode {
                BoundMode::Weak => render_value_path(&vp, abi::TERM, table),
                BoundMode::Verbatim => render_value_path(&vp, vp.last.as_str(), table),
                BoundMode::RawValue => render_value_path(&vp, abi::DOMAIN_EXPR, table),
                BoundMode::Canonical => render_value_path(&vp, abi::VALUE, table),
            };
            out.push(translated);
        } else if mode == BoundMode::Weak {
            if let Some(tc) = parse_of_type(&c) {
                out.push(quote! { InferType<Type: IsDefEq<#tc>> });
            } else {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    quote! { #(#out)+* }
}

/// Whether any `+`-conjunct of `bound` is a DTT judgement path (`Value`/`Term`/`Canonical`).
pub fn has_value_conjunct(bound: &TokenStream) -> bool {
    dtt_bound_path(bound).is_some()
}

/// Whether any `+`-conjunct of `bound` is an `OfType<T>` judgement.
pub fn has_of_type_conjunct(bound: &TokenStream) -> bool {
    split_top_level(bound, '+')
        .iter()
        .any(|c| parse_of_type(c).is_some())
}

/// Whether `ts` is an `IsDefEq<...>` conjunct (which adds `HasEval<__NF = ...>`
/// and would collide with `Canonical`'s `HasEval<__NF = Self>` with `E0284`).
fn is_def_eq_conjunct(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    leading_path(&toks).is_some_and(|(segs, _)| segs.last().is_some_and(|s| s == "IsDefEq"))
}

/// Canonical bound for a constructor/matcher/`__CanCall` parameter `fname`:
/// translates DTT `::Value` conjuncts to `::Canonical`, strips plain Rust
/// conjuncts when paired with `OfType<...::AsType>` (Rule 3, since `Eval<X>`
/// need not preserve arbitrary Rust traits), strips sibling `IsDefEq<...>`
/// conjuncts (which collide with `HasEval<__NF = Self>` on `Canonical`), and
/// adds `+ HasEval<__NF = fname>` on polymorphic `OfType<T>` fields so
/// canonical containers hold already-normalized elements.
pub fn canonical_field_bound(
    fname: &Ident,
    bound: &TokenStream,
    table: Option<&DomainIndexTable>,
) -> TokenStream {
    let conjuncts = split_top_level(bound, '+');
    let strip_rust = conjuncts.iter().any(is_of_type_as_type);
    let has_val = has_value_conjunct(bound);
    if !has_val && has_of_type_conjunct(bound) {
        let mut out = Vec::new();
        for c in conjuncts {
            if single_ident(&c).is_some_and(|id| id == abi::NORMALIZES || id == abi::HAS_EVAL)
                || is_def_eq_conjunct(&c)
            {
                continue;
            }
            if strip_rust && parse_of_type(&c).is_none() && parse_value_bound(&c).is_none() {
                continue;
            }
            out.push(c);
        }
        quote! { #(#out)+* + HasEval<__NF = #fname> }
    } else if strip_rust || (has_val && conjuncts.iter().any(is_def_eq_conjunct)) {
        let mut out = Vec::new();
        for c in conjuncts {
            if is_def_eq_conjunct(&c) {
                continue;
            }
            if strip_rust && parse_of_type(&c).is_none() && parse_value_bound(&c).is_none() {
                continue;
            }
            if let Some(vp) = parse_value_bound(&c) {
                out.push(render_value_path(&vp, abi::VALUE, table));
            } else {
                out.push(c);
            }
        }
        quote! { #(#out)+* }
    } else {
        translate_bound(bound, BoundMode::Canonical, table)
    }
}

/// Return the first DTT judgement `ValuePath` conjunct in `bound`, if any.
pub fn dtt_bound_path(bound: &TokenStream) -> Option<ValuePath> {
    for c in split_top_level(bound, '+') {
        if let Some(vp) = parse_value_bound(&c) {
            return Some(vp);
        }
    }
    None
}

/// Derive the `Canonical` domain path from a DTT bound (`Value` / `Term` / `Canonical`).
pub fn canonical_from_bound(
    bound: &TokenStream,
    table: Option<&DomainIndexTable>,
) -> Option<TokenStream> {
    dtt_bound_path(bound).map(|vp| canonical_path(&vp, table))
}

/// Build the `HasEval<__NF: Path::Canonical<...>>` predicate for an
/// index expression against its declared index bound.
pub fn index_wf_pred(
    expr: &TokenStream,
    bound: &TokenStream,
    table: Option<&DomainIndexTable>,
) -> TokenStream {
    if let Some(vp) = parse_value_bound(bound) {
        let canon = canonical_path(&vp, table);
        return quote! { #expr: HasEval<__NF: #canon> };
    }
    let b = translate_bound(bound, BoundMode::Verbatim, table);
    quote! { #expr: #b }
}

/// Split a `where` predicate `Subject: Bound` at its top-level single `:`.
pub fn split_where_pred(pred: &TokenStream) -> Option<(TokenStream, TokenStream)> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == ':' && depth == 0 => {
                let prev = i.checked_sub(1).and_then(|j| toks.get(j));
                let next = toks.get(i + 1);
                if !matches!(prev, Some(TokenTree::Punct(q)) if q.as_char() == ':')
                    && !matches!(next, Some(TokenTree::Punct(q)) if q.as_char() == ':')
                {
                    let lhs: TokenStream = toks[..i].iter().cloned().collect();
                    let rhs: TokenStream = toks[i + 1..].iter().cloned().collect();
                    return Some((lhs, rhs));
                }
            }
            _ => {}
        }
    }
    None
}

/// Split a `where` predicate `L := R` at its top-level `:=` (a depth-zero `:`
/// immediately followed by `=`, and not part of `::`). Returns the subject `L`
/// and the right-hand side `R`.
pub fn split_top_level_defeq(pred: &TokenStream) -> Option<(TokenStream, TokenStream)> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == ':' && depth == 0 => {
                let next_is_eq = matches!(
                    toks.get(i + 1),
                    Some(TokenTree::Punct(q)) if q.as_char() == '='
                );
                let prev_is_colon = matches!(
                    i.checked_sub(1).map(|j| &toks[j]),
                    Some(TokenTree::Punct(q)) if q.as_char() == ':'
                );
                if next_is_eq && !prev_is_colon {
                    let lhs: TokenStream = toks[..i].iter().cloned().collect();
                    let rhs: TokenStream = toks[i + 2..].iter().cloned().collect();
                    return Some((lhs, rhs));
                }
            }
            _ => {}
        }
    }
    None
}

/// Split a directional-equality predicate `Eval<L> = R` into the subject `L`
/// (the inner type of the `Eval<...>` normal-form alias) and the right-hand
/// side `R`. Returns `None` unless the predicate starts with `Eval` followed
/// by a balanced `<...>` and a standalone `=` (`==` and `=>` are rejected).
pub fn split_eval_eq(pred: &TokenStream) -> Option<(TokenStream, TokenStream)> {
    let toks: Vec<TokenTree> = pred.clone().into_iter().collect();
    let TokenTree::Ident(first) = toks.first()? else {
        return None;
    };
    if first != "Eval" {
        return None;
    }
    if !matches!(toks.get(1), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let close = angle_end(&toks, 1)?;
    if !matches!(toks.get(close), Some(TokenTree::Punct(p)) if p.as_char() == '=') {
        return None;
    }
    if matches!(
        toks.get(close + 1),
        Some(TokenTree::Punct(q)) if matches!(q.as_char(), '=' | '>')
    ) {
        return None;
    }
    let lhs: TokenStream = toks[2..close - 1].iter().cloned().collect();
    let rhs: TokenStream = toks[close + 1..].iter().cloned().collect();
    if lhs.is_empty() || rhs.is_empty() {
        return None;
    }
    Some((lhs, rhs))
}

/// Translate the right-hand bound of a `where` predicate `Subject: Bound` under `mode`.
///
/// Directional equalities are desugared first: `Eval<L> = R` lowers to
/// `L: HasEval<__NF = R>` and `L := R` lowers to `L: IsDefEq<R>`, then each
/// re-runs through the normal mode translation path.
pub fn translate_where_pred(
    pred: &TokenStream,
    mode: BoundMode,
    table: Option<&DomainIndexTable>,
) -> TokenStream {
    if let Some((lhs, rhs)) = split_eval_eq(pred) {
        let desugared = quote! { #lhs: HasEval<__NF = #rhs> };
        return translate_where_pred(&desugared, mode, table);
    }
    if let Some((lhs, rhs)) = split_top_level_defeq(pred) {
        let desugared = quote! { #lhs: IsDefEq<#rhs> };
        return translate_where_pred(&desugared, mode, table);
    }
    if let Some((lhs, rhs)) = split_where_pred(pred) {
        let rb = translate_bound(&rhs, mode, table);
        quote! { #lhs: #rb }
    } else {
        pred.clone()
    }
}

/// Bridge bare occurrences of earlier `Value`-bounded parameters `earlier`
/// inside positional arguments of DTT bounds in `bound` (`TensorLayout::Value<NDims>`
/// -> `TensorLayout::Value<Eval<NDims>>`, `TVec::Value<ColIndex::AsType<Len>>`
/// -> `TVec::Value<ColIndex::AsType<Eval<Len>>>`, `TensorLayout::Value<TNat::Succ<K>>`
/// -> `TensorLayout::Value<TNat::Succ<Eval<K>>>`), leaving keyword index bindings
/// (`N = Len`) untouched since `IsDefEq` already evaluates both sides.
pub fn bridge_dep_positional(bound: &TokenStream, earlier: &[Ident]) -> TokenStream {
    if earlier.is_empty() || bound.is_empty() {
        return bound.clone();
    }
    let pairs: Vec<(String, TokenStream)> = earlier
        .iter()
        .map(|p| (p.to_string(), quote! { Eval<#p> }))
        .collect();
    let mut out = Vec::new();
    for c in split_top_level(bound, '+') {
        if let Some(mut vp) = parse_value_bound(&c) {
            for pos in &mut vp.positional {
                *pos = crate::analyze::subst_idents(pos, &pairs);
            }
            let mut segs = vp.dom_segs.clone();
            segs.push(Ident::new(&vp.last, Span::call_site()));
            let mut args: Vec<TokenStream> = vp.positional.clone();
            for idx in &vp.indices {
                let n = &idx.name;
                let v = &idx.value;
                let eq = if idx.is_defeq {
                    quote! { := }
                } else {
                    quote! { = }
                };
                if let Some(eb) = &idx.explicit_bound {
                    args.push(quote! { #n: #eb #eq #v });
                } else {
                    args.push(quote! { #n #eq #v });
                }
            }
            out.push(app(path_ts(&segs), &args));
        } else {
            out.push(c);
        }
    }
    quote! { #(#out)+* }
}

/// Strip every associated-type binding (`Idx = ...` or `Idx: Bound = ...`) from
/// every `Value<...>` / `Term<...>` / `Canonical<...>` occurrence in `bound`.
pub fn strip_value_atbs(bound: &TokenStream) -> TokenStream {
    let toks: Vec<TokenTree> = bound.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let TokenTree::Ident(id) = &toks[i] {
            if is_judgement_segment(id) {
                if let Some(close) = angle_end(&toks, i + 1) {
                    let inner: TokenStream = toks[i + 2..close - 1].iter().cloned().collect();
                    let kept: Vec<TokenStream> = split_commas(&inner)
                        .into_iter()
                        .filter(|frag| parse_index_arg(frag).is_none())
                        .collect();
                    out.push(toks[i].clone());
                    if !kept.is_empty() {
                        out.extend(quote! { <#(#kept),*> });
                    }
                    i = close;
                    continue;
                }
            }
        }
        match &toks[i] {
            TokenTree::Group(g) => {
                let inner = strip_value_atbs(&g.stream());
                let mut ng = Group::new(g.delimiter(), inner);
                ng.set_span(g.span());
                out.push(TokenTree::Group(ng));
            }
            t => out.push(t.clone()),
        }
        i += 1;
    }
    out.into_iter().collect()
}

/// Strip associated-type bindings (`Idx = Value`) whose `Value` mentions any
/// identifier in `capture_names` from every `Value<...>` occurrence in `bound`.
pub fn strip_capture_atbs(bound: &TokenStream, capture_names: &[String]) -> TokenStream {
    if capture_names.is_empty() {
        return bound.clone();
    }
    let toks: Vec<TokenTree> = bound.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let TokenTree::Ident(id) = &toks[i] {
            if is_judgement_segment(id) {
                if let Some(close) = angle_end(&toks, i + 1) {
                    let inner: TokenStream = toks[i + 2..close - 1].iter().cloned().collect();
                    let kept: Vec<TokenStream> = split_commas(&inner)
                        .into_iter()
                        .filter(|frag| match parse_index_arg(frag) {
                            None => true,
                            Some(atb) => !capture_names
                                .iter()
                                .any(|c| crate::analyze::token_occurs(c, &atb.value)),
                        })
                        .collect();
                    out.push(toks[i].clone());
                    if !kept.is_empty() {
                        out.extend(quote! { <#(#kept),*> });
                    }
                    i = close;
                    continue;
                }
            }
        }
        match &toks[i] {
            TokenTree::Group(g) => {
                let inner = strip_capture_atbs(&g.stream(), capture_names);
                let mut ng = Group::new(g.delimiter(), inner);
                ng.set_span(g.span());
                out.push(TokenTree::Group(ng));
            }
            t => out.push(t.clone()),
        }
        i += 1;
    }
    out.into_iter().collect()
}

/// Translate a selfified return bound so each index binding compares against
/// `ArmCheck`'s synthetic `Self::__RetIdx_<Idx>` associated type.
pub fn translate_bound_with_retidx(
    bound: &TokenStream,
    ret_idx_flags: &[(Ident, bool)],
    assoc: &dyn Fn(&Ident) -> Ident,
) -> TokenStream {
    let mut out = Vec::new();
    for c in split_top_level(bound, '+') {
        if let Some(vp) = parse_value_bound(&c) {
            let mut segs = vp.dom_segs.clone();
            segs.push(Ident::new(abi::DOMAIN_EXPR, Span::call_site()));
            let has_def_eq = vp.indices.iter().any(|idx| {
                ret_idx_flags
                    .iter()
                    .find(|(k, _)| k == &idx.name)
                    .map(|(_, f)| *f)
                    .unwrap_or(true)
            });
            if has_def_eq {
                let mut val_args: Vec<TokenStream> = vp.positional.clone();
                let mut canon_args: Vec<TokenStream> = vp.positional.clone();
                for idx in &vp.indices {
                    let n = &idx.name;
                    let a = assoc(n);
                    let uses_def_eq = ret_idx_flags
                        .iter()
                        .find(|(k, _)| k == n)
                        .map(|(_, f)| *f)
                        .unwrap_or(true);
                    if uses_def_eq {
                        canon_args.push(quote! { #n: IsDefEq<Self::#a> });
                    } else {
                        val_args.push(quote! { #n = Self::#a });
                    }
                }
                let mut csegs = vp.dom_segs.clone();
                csegs.push(Ident::new(abi::VALUE, Span::call_site()));
                let canon = app(path_ts(&csegs), &canon_args);
                val_args.push(quote! { __NF: #canon });
                out.push(app(path_ts(&segs), &val_args));
            } else {
                let mut args: Vec<TokenStream> = vp.positional.clone();
                for idx in &vp.indices {
                    let n = &idx.name;
                    let a = assoc(n);
                    args.push(quote! { #n = Self::#a });
                }
                out.push(app(path_ts(&segs), &args));
            }
        } else {
            out.push(c);
        }
    }
    quote! { #(#out)+* }
}
