//! Named typed hole (`?name`) detection and lowering into
//! `__fn::holes::<name>::Hole<Caps...>`.

use proc_macro2::{Delimiter, Ident, Spacing, Span, TokenStream, TokenTree};
use quote::quote_spanned;

use crate::analyze::{collect_calls, dedup_obligs, recognize_inline_struct_lit};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::emit::render::life_names;
use crate::ir::{HoleSpec, Telescope};
use crate::lower::LowerCtx;
use crate::parse::parse_lit_items;
use crate::syntax::{Body, LifetimeParam, LitItem};
use crate::tokens::{GroupMode, Step, app, rewrite_groups};

/// Whether `ts` contains any `?` hole in a DTT expression position,
/// descending into nested inline struct literals' type arguments and `type`
/// field RHSs while skipping runtime `const`/`fn` bodies where `?` may be
/// Rust's try operator.
pub(crate) fn contains_hole(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        if let Some(rec) = recognize_inline_struct_lit(&toks, i) {
            if rec.targs.iter().any(contains_hole) {
                return true;
            }
            if let Ok(items) = parse_lit_items(rec.items) {
                if items
                    .iter()
                    .any(|item| matches!(item, LitItem::Type { rhs, .. } if contains_hole(rhs)))
                {
                    return true;
                }
            }
            i = rec.end;
            continue;
        }
        match &toks[i] {
            TokenTree::Punct(p) if p.as_char() == '?' => return true,
            TokenTree::Group(g) if g.delimiter() != Delimiter::Brace => {
                if contains_hole(&g.stream()) {
                    return true;
                }
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Rust 2024 strict/reserved keywords and non-identifier tokens that cannot
/// appear as an unescaped module name `pub mod <name>` for a typed hole.
fn is_invalid_hole_ident(name: &Ident) -> bool {
    let raw = name.to_string();
    if let Some(stripped) = raw.strip_prefix("r#") {
        return matches!(stripped, "self" | "Self" | "super" | "crate" | "_");
    }
    matches!(
        raw.as_str(),
        "_" | "abstract"
            | "as"
            | "async"
            | "await"
            | "become"
            | "box"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "do"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "final"
            | "fn"
            | "for"
            | "gen"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "macro"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "override"
            | "priv"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "try"
            | "type"
            | "typeof"
            | "unsafe"
            | "unsized"
            | "use"
            | "virtual"
            | "where"
            | "while"
            | "yield"
    )
}

/// Whether a `Body` contains any `?` hole in any DTT expression position
/// (ignoring runtime `const`/`fn` bodies inside struct literals where `?` may
/// be Rust's try operator).
pub(crate) fn body_contains_hole(b: &Body) -> bool {
    match b {
        Body::Expr(e) => contains_hole(e),
        Body::Match(m) => {
            contains_hole(&m.scrut) || m.arms.iter().any(|a| body_contains_hole(&a.body))
        }
        Body::Lets(lets, tail) => {
            lets.iter().any(|l| contains_hole(&l.rhs)) || body_contains_hole(tail)
        }
        Body::StructLit(sl) => {
            sl.targs.iter().any(contains_hole)
                || sl
                    .items
                    .iter()
                    .any(|i| matches!(i, LitItem::Type { rhs, .. } if contains_hole(rhs)))
        }
        Body::Impossible(_) => false,
    }
}

/// Deduplicate ambient captures by identifier name, keeping the innermost
/// (last) binding for any shadowed name while preserving relative order.
fn dedup_ambient(ambient: &[(Ident, TokenStream)]) -> Vec<(Ident, TokenStream)> {
    let mut out: Vec<(Ident, TokenStream)> = Vec::with_capacity(ambient.len());
    for (idx, (name, bound)) in ambient.iter().enumerate() {
        let shadowed = ambient[idx + 1..].iter().any(|(later, _)| later == name);
        if !shadowed {
            out.push((name.clone(), bound.clone()));
        }
    }
    out
}

/// Rewrite every `?name` inside a DTT expression `ts` into
/// `__fn::holes::<name>::Hole<Caps...>`, registering each hole in `ctx` and
/// rejecting bare anonymous `?` or duplicate `?name` inside the same `zfn`.
pub(crate) fn rewrite_holes(
    ts: &TokenStream,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ctx: &mut LowerCtx<'_>,
) -> Result<TokenStream, Error> {
    if !contains_hole(ts) {
        return Ok(ts.clone());
    }
    let mut failure: Option<Error> = None;
    let mut step = |toks: &[TokenTree], i: usize| -> Option<Step> {
        let TokenTree::Punct(q) = &toks[i] else {
            return None;
        };
        if q.as_char() != '?' {
            return None;
        }
        if failure.is_some() {
            return Some(Step::verbatim(1, vec![toks[i].clone()]));
        }
        let next_ident = if q.spacing() == Spacing::Alone {
            match toks.get(i + 1) {
                Some(TokenTree::Ident(id)) => Some(id.clone()),
                _ => None,
            }
        } else {
            None
        };
        let Some(name) = next_ident else {
            failure = Some(Error::new(
                q.span(),
                "du_t3::program!: anonymous `?` holes are not supported; name the hole as `?name`",
            ));
            return Some(Step::verbatim(1, vec![toks[i].clone()]));
        };
        let hole_span = join_spans(q.span(), name.span());
        if is_invalid_hole_ident(&name) {
            failure = Some(Error::new(
                hole_span,
                format!(
                    "du_t3::program!: hole name `?{name}` is a Rust keyword and cannot be used as a hole name"
                ),
            ));
            return Some(Step::verbatim(2, toks[i..i + 2].to_vec()));
        }
        match register_hole(&name, hole_span, lifetimes, ambient, ctx) {
            Ok(hole_ty) => Some(Step::verbatim(2, hole_ty.into_iter().collect())),
            Err(e) => {
                failure = Some(e);
                Some(Step::verbatim(2, toks[i..i + 2].to_vec()))
            }
        }
    };
    let out = rewrite_groups(ts, GroupMode::NonBrace, &mut step);
    match failure {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

/// Join the span of `?` and `name` when supported by the span backend,
/// falling back to `name`'s span.
fn join_spans(a: Span, b: Span) -> Span {
    a.join(b).unwrap_or(b)
}

/// Build the path to an enclosing carrier type relative to `<zfn>::holes::<name>`:
/// `super::super::[mod_path::]*Carrier<lifetimes..., arg_idents...>`.
pub(crate) fn carrier_in_path(
    mod_path: &[Ident],
    carrier: &Ident,
    lifetimes: &[LifetimeParam],
    arg_idents: &[Ident],
) -> TokenStream {
    let head = if mod_path.is_empty() {
        quote::quote! { super::super::#carrier }
    } else {
        quote::quote! { super::super::#(#mod_path)::*::#carrier }
    };
    let mut args: Vec<TokenStream> = life_names(lifetimes);
    args.extend(arg_idents.iter().map(|n| quote::quote! { #n }));
    app(head, &args)
}

/// Register one named hole `?name` in `ctx` and return its lowered carrier
/// type `__fn::holes::<name>::Hole<Caps...>`.
fn register_hole(
    name: &Ident,
    span: Span,
    lifetimes: &[LifetimeParam],
    ambient: &[(Ident, TokenStream)],
    ctx: &mut LowerCtx<'_>,
) -> Result<TokenStream, Error> {
    let deduped = dedup_ambient(ambient);
    let mut obligs = ctx.hole_enclosing_obligs.clone();
    for (_, bound) in &deduped {
        if !bound.is_empty() {
            obligs.extend(collect_calls(bound, &deduped));
        }
    }
    let obligs = dedup_obligs(obligs);
    let spec = HoleSpec {
        name: name.clone(),
        span,
        captures: Telescope::from_pairs(lifetimes.to_vec(), &deduped),
        obligs,
        enclosing: ctx.hole_enclosing.clone(),
    };
    ctx.push_hole(spec)?;

    let fn_id = Ident::new(names::FN_ALIAS, span);
    let holes_id = Ident::new(names::HOLES_MOD, span);
    let hole_struct = Ident::new(names::HOLE_STRUCT, span);
    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(deduped.iter().map(|(n, _)| quote_spanned! { span => #n }));
    let head = quote_spanned! { span => #fn_id::#holes_id::#name::#hole_struct };
    Ok(app(head, &cap_names))
}
