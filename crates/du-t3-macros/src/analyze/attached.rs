//! `Self` receiver sugar for the associated `zfn`s of a module-attached
//! `impl Dom { ... }` block: the receiver parameter, the impl-level telescope,
//! and the `Self` → `__Self` rewrite across bounds, clauses, and bodies.

use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::{angle_end, app, single_ident};
use crate::convention::names;
use crate::diagnostics::Error;
use crate::parse::split_commas;
use crate::syntax::{Arg, Body, ImplBlock, LitItem, Match, Param, Zfn};

/// Whether `toks[i]` is an identifier directly preceded by a `::` path
/// separator (a path segment such as `module::Self`, never a receiver).
fn preceded_by_path_sep(toks: &[TokenTree], i: usize) -> bool {
    i >= 2
        && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':')
}

/// Whether `toks[i]` opens a runtime `fn` item: the keyword followed by a
/// name (a bare `fn (` is a function-pointer type, not an item).
fn opens_fn_item(toks: &[TokenTree], i: usize) -> bool {
    matches!(&toks[i], TokenTree::Ident(id) if id == "fn")
        && matches!(toks.get(i + 1), Some(TokenTree::Ident(_)))
}

/// Rewrite every `Self` in `toks` into `__Self`, recursing into delimited
/// groups but never into a runtime `fn` item: the `fn` keyword, its name,
/// signature, and brace body are copied verbatim (Rust `Self` inside a
/// runtime function keeps its ordinary meaning).
fn rewrite_toks(toks: &[TokenTree]) -> Vec<TokenTree> {
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        let t = &toks[i];
        match t {
            TokenTree::Ident(id) if id == "Self" && !preceded_by_path_sep(toks, i) => {
                out.push(TokenTree::Ident(Ident::new(names::SELF_PARAM, id.span())));
                i += 1;
            }
            TokenTree::Ident(_) if opens_fn_item(toks, i) => {
                let body_end = toks[i + 2..]
                    .iter()
                    .position(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace));
                match body_end {
                    Some(offset) => {
                        out.extend(toks[i..=i + 2 + offset].iter().cloned());
                        i += 2 + offset + 1;
                    }
                    None => {
                        out.push(t.clone());
                        i += 1;
                    }
                }
            }
            TokenTree::Group(g) => {
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                let mut outer = Group::new(g.delimiter(), rewrite_toks(&inner).into_iter().collect());
                outer.set_span(g.span());
                out.push(TokenTree::Group(outer));
                i += 1;
            }
            _ => {
                out.push(t.clone());
                i += 1;
            }
        }
    }
    out
}

/// Rewrite every receiver `Self` in a token stream into `__Self`. An
/// identifier directly preceded by `::` is a path segment and is left alone.
fn rewrite_receiver(ts: &TokenStream) -> TokenStream {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    rewrite_toks(&toks).into_iter().collect()
}

/// Span of the first receiver `Self` in `ts` — not preceded by `::`, and
/// never inside a runtime `fn` item — or `None` when there is none. Used to
/// diagnose a `Self` written outside an `impl Dom { ... }` block.
pub fn first_receiver_span(ts: &TokenStream) -> Option<Span> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    find_receiver(&toks)
}

/// Span of the first receiver `Self` in a `Body` — never inside a runtime
/// `fn` item of a struct literal, where Rust's own `Self` names the carrier.
pub fn first_receiver_span_body(body: &Body) -> Option<Span> {
    match body {
        Body::Expr(e) => first_receiver_span(e),
        Body::Match(m) => first_receiver_span(&m.scrut)
            .or_else(|| m.ty.as_ref().and_then(|ty| first_receiver_span(ty)))
            .or_else(|| {
                m.arms.iter().find_map(|arm| {
                    arm.args
                        .iter()
                        .find_map(|a| match a {
                            Arg::Typed { bound, .. } => first_receiver_span(bound),
                            Arg::Bare { tokens } => first_receiver_span(tokens),
                        })
                        .or_else(|| first_receiver_span_body(&arm.body))
                })
            }),
        Body::Lets(lets, tail) => lets
            .iter()
            .find_map(|l| {
                first_receiver_span(&l.bound).or_else(|| first_receiver_span(&l.rhs))
            })
            .or_else(|| first_receiver_span_body(tail)),
        Body::StructLit(sl) => sl
            .targs
            .iter()
            .find_map(|t| first_receiver_span(t))
            .or_else(|| {
                sl.items.iter().find_map(|item| match item {
                    LitItem::Type { rhs, .. } => first_receiver_span(rhs),
                    LitItem::Const { ty, rhs, .. } => {
                        first_receiver_span(ty).or_else(|| first_receiver_span(rhs))
                    }
                    LitItem::Fn { .. } => None,
                })
            }),
    }
}

/// Recursive worker for `first_receiver_span`.
fn find_receiver(toks: &[TokenTree]) -> Option<Span> {
    let mut i = 0usize;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Ident(id) if id == "Self" && !preceded_by_path_sep(toks, i) => {
                return Some(id.span());
            }
            TokenTree::Ident(_) if opens_fn_item(toks, i) => {
                match toks[i + 2..]
                    .iter()
                    .position(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace))
                {
                    Some(offset) => i += 2 + offset + 1,
                    None => i += 1,
                }
            }
            TokenTree::Group(g) => {
                let inner: Vec<TokenTree> = g.stream().into_iter().collect();
                if let Some(span) = find_receiver(&inner) {
                    return Some(span);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

/// Rewrite the receiver in a `Body`: scrutinees, scrutinee types, arm pattern
/// arguments, `let` bounds and right-hand sides, and struct-literal type
/// arguments and `type` / `const` items. Runtime `fn` items of a struct
/// literal are never entered. An inferred `match __Self` receives
/// `receiver_ty` as its scrutinee type when provided.
fn rewrite_receiver_body(body: &mut Body, receiver_ty: Option<&TokenStream>) {
    match body {
        Body::Expr(e) => *e = rewrite_receiver(e),
        Body::Match(m) => rewrite_receiver_match(m, receiver_ty),
        Body::Lets(lets, tail) => {
            for l in lets {
                l.bound = rewrite_receiver(&l.bound);
                l.rhs = rewrite_receiver(&l.rhs);
            }
            rewrite_receiver_body(tail, receiver_ty);
        }
        Body::StructLit(sl) => {
            for t in &mut sl.targs {
                *t = rewrite_receiver(t);
            }
            for item in &mut sl.items {
                match item {
                    LitItem::Type { rhs, .. } => *rhs = rewrite_receiver(rhs),
                    LitItem::Const { ty, rhs, .. } => {
                        *ty = rewrite_receiver(ty);
                        *rhs = rewrite_receiver(rhs);
                    }
                    LitItem::Fn { .. } => {}
                }
            }
        }
    }
}

/// Rewrite the receiver throughout a `match`, giving an inferred
/// `match __Self` the receiver's explicit scrutinee type.
fn rewrite_receiver_match(m: &mut Match, receiver_ty: Option<&TokenStream>) {
    m.scrut = rewrite_receiver(&m.scrut);
    if let Some(ty) = &mut m.ty {
        *ty = rewrite_receiver(ty);
    } else if single_ident(&m.scrut).is_some_and(|id| id == names::SELF_PARAM) {
        if let Some(ty) = receiver_ty {
            m.ty = Some(ty.clone());
        }
    }
    for arm in &mut m.arms {
        for a in &mut arm.args {
            match a {
                Arg::Typed { bound, .. } => *bound = rewrite_receiver(bound),
                Arg::Bare { tokens } => *tokens = rewrite_receiver(tokens),
            }
        }
        rewrite_receiver_body(&mut arm.body, receiver_ty);
    }
}

/// The inner tokens of `ts` when it is exactly one balanced `<...>` group,
/// otherwise `None` (a plain bound, or an unclosed fragment).
fn angle_inner(ts: &TokenStream) -> Option<TokenStream> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    if toks.len() < 2 {
        return None;
    }
    match (angle_end(&toks, 0), toks.last()) {
        (Some(end), Some(TokenTree::Punct(p))) if p.as_char() == '>' && end == toks.len() => {
            Some(toks[1..toks.len() - 1].iter().cloned().collect())
        }
        _ => None,
    }
}

/// Complete an unbounded ATB binding `Idx = Expr` into the surface
/// scrutinee-type form `Idx: Bound = Expr`, using the bound the domain
/// declares on that index. A binding that is already bounded, positional, or
/// names no declared index is unchanged.
///
/// The receiver refinement `Self<N = Nat::Succ<K>>` is a legal parameter
/// bound as written (real bounds cannot carry `Idx: Bound = Expr`), but the
/// exhaustiveness witness of a `match` gives its motive index parameter
/// exactly the bound written on the scrutinee type's binding — or none — so
/// an inferred `match Self` receives the receiver's type in this completed
/// surface form.
fn bounded_binding(binding: &TokenStream, indices: &[Param]) -> TokenStream {
    let toks: Vec<TokenTree> = binding.clone().into_iter().collect();
    let Some(TokenTree::Ident(name)) = toks.first() else {
        return binding.clone();
    };
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate().skip(1) {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == ':' && depth == 0 => return binding.clone(),
            TokenTree::Punct(p) if p.as_char() == '=' && depth == 0 => {
                let Some(index) = indices.iter().find(|p| p.name == *name) else {
                    return binding.clone();
                };
                if index.bound.is_empty() {
                    return binding.clone();
                }
                let bound = &index.bound;
                let rhs: TokenStream = toks[i..].iter().cloned().collect();
                return quote! { #name: #bound #rhs };
            }
            _ => {}
        }
    }
    binding.clone()
}

/// Desugar the `Self` receiver sugar of an associated `zfn` of `impl Dom`:
/// - `Self` becomes `__Self: Dom::AsTrait<target_args...>`.
/// - `Self<Refinements...>` becomes
///   `__Self: Dom::AsTrait<target_args..., Refinements...>`.
/// - `Self: Bound` becomes `__Self: Bound`.
///
/// Every other `Self` in the remaining parameter bounds, the result bound, the
/// `where` clause, the `use` items, and the body becomes `__Self`. An
/// inferred `match Self` receives the receiver's point judgement as its
/// explicit scrutinee type. The impl-level parameters are prepended to the
/// telescope, and a `zfn` parameter that redeclares one of them is rejected.
/// `indices` are the ATB indices the target `zenum` declares (empty for a
/// `zstruct`): their bounds complete the index bindings of that scrutinee
/// type when written without one.
pub fn desugar_associated(f: &mut Zfn, blk: &ImplBlock, indices: &[Param]) -> Result<(), Error> {
    let dom = &blk.target;
    let as_trait = |args: &[TokenStream]| app(quote! { #dom::AsTrait }, args);
    let mut args: Vec<Param> = Vec::with_capacity(blk.params.len() + f.args.len());
    args.extend(blk.params.iter().cloned());
    let mut receiver_ty: Option<TokenStream> = None;
    for p in f.args.drain(..) {
        if p.name == "Self" {
            let (bound, scrut_ty) = if p.bound.is_empty() {
                (as_trait(&blk.target_args), {
                    let completed: Vec<TokenStream> = blk
                        .target_args
                        .iter()
                        .map(|a| bounded_binding(a, indices))
                        .collect();
                    as_trait(&completed)
                })
            } else if let Some(refinements) = angle_inner(&p.bound) {
                let refinements = split_commas(&refinements);
                let mut plain: Vec<TokenStream> = blk.target_args.clone();
                plain.extend(refinements.iter().cloned());
                let mut completed: Vec<TokenStream> = blk
                    .target_args
                    .iter()
                    .map(|a| bounded_binding(a, indices))
                    .collect();
                completed.extend(refinements.iter().map(|r| bounded_binding(r, indices)));
                (as_trait(&plain), as_trait(&completed))
            } else {
                let bound = rewrite_receiver(&p.bound);
                let scrut_ty = bound.clone();
                (bound, scrut_ty)
            };
            receiver_ty = Some(scrut_ty);
            args.push(Param {
                name: Ident::new(names::SELF_PARAM, p.name.span()),
                bound,
            });
        } else {
            if blk.params.iter().any(|q| q.name == p.name) {
                return Err(Error::new(
                    p.name.span(),
                    format!(
                        "du_t3::program!: parameter `{}` of the associated `zfn` `{}` redeclares the parameter of the same name on `impl` (the `impl` parameters are already in scope; remove it from the `zfn` or rename it)",
                        p.name, f.name
                    ),
                ));
            }
            args.push(Param {
                name: p.name,
                bound: rewrite_receiver(&p.bound),
            });
        }
    }
    f.args = args;
    f.ret = rewrite_receiver(&f.ret);
    f.where_preds = f.where_preds.drain(..).map(|p| rewrite_receiver(&p)).collect();
    f.uses = f.uses.drain(..).map(|u| rewrite_receiver(&u)).collect();
    rewrite_receiver_body(&mut f.body, receiver_ty.as_ref());
    Ok(())
}
