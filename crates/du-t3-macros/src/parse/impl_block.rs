//! Parser for `impl` items: distinguishes module-attached `impl Dom { ... }`
//! blocks from Pi signature attachments
//! `impl[<...>] zfn SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgs...>] for TargetExpr [where ...];`.

use proc_macro2::{Ident, Span, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::common::{parse_generics, parse_path, parse_where};
use crate::parse::cursor::Cur;
use crate::parse::rust_item::take_rust_item;
use crate::parse::zfn::parse_zfn;
use crate::syntax::{
    Attach, ImplBlock, ImplItem, ImplKind, Item, LifetimeParam, MacroDef, Param, RustImpl,
    RustItem,
};
use crate::tokens::{angle_end, leading_path, single_ident, split_commas};

/// Parse an `impl` item once the leading `impl` keyword has been consumed.
///
/// Single-token lookahead after the optional generic list disambiguates the
/// three forms with zero heuristics:
/// - `impl[<...>] zfn Sig { ... } for Target;` — a Pi attachment.
/// - `impl[<...>] zenum Dom[<...>] { ... }` / `impl[<...>] zstruct Dom[<...>] { ... }`
///   — a kind-tagged DTT domain attachment.
/// - anything else — a regular Rust `impl` block, passed through with DTT
///   surface syntax rewritten.
///
/// The optional generic list is peeked past with `angle_end` before any
/// parsing: only the three DTT forms consume it via `parse_generics`, so a
/// plain Rust `impl<const N: usize> Foo<N> { ... }` never fails in
/// `parse_generics` before the rewind.
pub fn parse_impl_or_attach(c: &mut Cur, span: Span, attrs: TokenStream) -> Result<Item, Error> {
    let save = c.pos;
    let tagged = if c.peek_punct('<') {
        match angle_end(&c.toks[c.pos..], 0) {
            Some(end) => is_dtt_attach_ident(c.toks.get(c.pos + end)),
            None => false,
        }
    } else {
        is_dtt_attach_ident(c.peek())
    };
    if !tagged {
        c.pos = save;
        let header = c.take_until_brace();
        let body = c.expect_brace("expected the `impl ... { ... }` body")?;
        return Ok(Item::RustImpl(RustImpl {
            span,
            attrs,
            header,
            body,
        }));
    }

    let (lifetimes, params) = if c.peek_punct('<') {
        parse_generics(c)?
    } else {
        (Vec::new(), Vec::new())
    };

    if c.eat_ident("zfn") {
        return parse_impl_zfn_attach(c, span, attrs, lifetimes, params).map(Item::Attach);
    }

    let kind = if c.eat_ident("zenum") {
        Some(ImplKind::Zenum)
    } else if c.eat_ident("zstruct") {
        Some(ImplKind::Zstruct)
    } else {
        None
    };

    if let Some(kind) = kind {
        let path = parse_path(c, "expected the domain target after `impl zenum|zstruct`")?;
        let angle_args: Vec<TokenStream> = if c.peek_punct('<') {
            let sp = c.span();
            let inner = c.take_angle().ok_or_else(|| {
                Error::new(sp, "unbalanced `<...>` after the `impl` target name")
            })?;
            split_commas(&inner)
                .into_iter()
                .filter(|a| !a.is_empty())
                .collect()
        } else {
            Vec::new()
        };

        if path.len() != 1 {
            return Err(Error::new(
                span,
                "du_t3::program!: `impl zenum|zstruct Dom { ... }` target must be a bare domain identifier (or write `impl zfn Sig { ... } for ...;` for a Pi attachment)",
            ));
        }
        let target = path.into_iter().next().expect("len 1");
        let body = c.expect_brace("expected the `impl zenum|zstruct Dom { ... }` body")?;
        let mut b = Cur::new(body);
        let mut items = Vec::new();
        while !b.eof() {
            let item_attrs = b.take_attrs();
            if b.eof() {
                break;
            }
            items.push(parse_impl_item(&mut b, item_attrs)?);
        }
        return Ok(Item::Impl(ImplBlock {
            span,
            lifetimes,
            params,
            kind,
            target,
            target_args: angle_args,
            items,
        }));
    }

    c.pos = save;
    let header = c.take_until_brace();
    let body = c.expect_brace("expected the `impl ... { ... }` body")?;
    Ok(Item::RustImpl(RustImpl {
        span,
        attrs,
        header,
        body,
    }))
}

/// Whether the token is the `zfn`, `zenum`, or `zstruct` kind tag that marks
/// one of the three DTT `impl` attachment forms.
fn is_dtt_attach_ident(tok: Option<&TokenTree>) -> bool {
    matches!(tok, Some(TokenTree::Ident(id)) if id == "zfn" || id == "zenum" || id == "zstruct")
}

/// Parse `SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgs...>] for TargetExpr [where ...];`
/// after `impl[<...>] zfn`.
fn parse_impl_zfn_attach(
    c: &mut Cur,
    span: Span,
    attrs: TokenStream,
    lifetimes: Vec<LifetimeParam>,
    params: Vec<Param>,
) -> Result<Attach, Error> {
    let sig_path = parse_path(c, "expected Pi signature path after `impl zfn`")?;
    let brace_inner = c.expect_brace("expected `{ TArg = Expr, ... }` after Pi signature path")?;
    let mut sig_targs = Vec::new();
    for frag in split_commas(&brace_inner) {
        if frag.is_empty() {
            continue;
        }
        let mut fc = Cur::new(frag.clone());
        let is_named = matches!(fc.peek(), Some(TokenTree::Ident(_)))
            && matches!(fc.toks.get(fc.pos + 1), Some(TokenTree::Punct(p)) if p.as_char() == '=');
        if is_named {
            let k = fc.expect_next_ident("expected parameter name in `{ ... }`")?;
            fc.expect_punct('=', "after parameter name in `{ ... }`")?;
            let expr = fc.take_rest();
            if expr.is_empty() {
                return Err(Error::new(
                    k.span(),
                    "expected type expression after `=` in `impl zfn` `{ ... }`",
                ));
            }
            sig_targs.push((Some(k), expr));
        } else {
            sig_targs.push((None, frag));
        }
    }

    let mut sig_indices = Vec::new();
    if c.eat_punct(':') {
        let sp = c.span();
        let inner = c
            .take_angle()
            .ok_or_else(|| Error::new(sp, "expected `<Idx = Expr, ...>` after `:` in `impl zfn`"))?;
        for frag in split_commas(&inner) {
            if frag.is_empty() {
                continue;
            }
            let mut fc = Cur::new(frag);
            let k = fc.expect_next_ident("expected index name in `: <Idx = Expr>`")?;
            fc.expect_punct('=', "after index name in `: <Idx = Expr>`")?;
            let expr = fc.take_rest();
            if expr.is_empty() {
                return Err(Error::new(
                    k.span(),
                    "expected index expression after `=` in `: <Idx = Expr>`",
                ));
            }
            sig_indices.push((k, expr));
        }
    }

    let mut explicit_iargs: Option<Vec<Ident>> = None;
    if c.peek_punct('<') {
        let sp = c.span();
        let inner = c
            .take_angle()
            .ok_or_else(|| Error::new(sp, "unbalanced `<IArgs...>` in `impl zfn`"))?;
        let mut names = Vec::new();
        for frag in split_commas(&inner) {
            if frag.is_empty() {
                continue;
            }
            let mut fc = Cur::new(frag);
            let id = fc.expect_next_ident("expected argument identifier in `impl zfn` `<...>`")?;
            if !fc.eof() {
                return Err(Error::new(
                    fc.span(),
                    "expected bare argument name (no bounds) in `impl zfn` `<...>`",
                ));
            }
            names.push(id);
        }
        explicit_iargs = Some(names);
    }

    c.expect_ident("for", "before target `zfn` in `impl zfn`")?;

    let target_expr = c.take_until_ident_or_punct("where", ';');
    if target_expr.is_empty() {
        return Err(Error::new(
            c.span(),
            "expected target expression after `for` in `impl zfn`",
        ));
    }
    let where_preds = parse_where(c, |cur| cur.take_until_punct(';'));
    c.expect_punct(';', "at end of `impl zfn` attachment")?;

    let toks: Vec<TokenTree> = target_expr.clone().into_iter().collect();
    let (target_path, consumed) = leading_path(&toks).ok_or_else(|| {
        Error::new(
            span,
            "du_t3::program!: `impl zfn ... for ...` target must begin with a `zfn` path",
        )
    })?;

    let iarg_names = if let Some(names) = explicit_iargs {
        if names.is_empty() {
            return Err(Error::new(
                span,
                "du_t3::program!: `impl zfn` requires at least one applied argument in `<...>`",
            ));
        }
        names
    } else {
        let mut tail_cur = Cur::new(toks[consumed..].iter().cloned().collect());
        let args_inner = tail_cur.take_angle().ok_or_else(|| {
            Error::new(
                span,
                "du_t3::program!: expected `<Args...>` on target `zfn` (or specify `<Args...>` before `for`)",
            )
        })?;
        let param_names: Vec<String> = params.iter().map(|p| p.name.to_string()).collect();
        let mut inferred = Vec::new();
        for frag in split_commas(&args_inner) {
            if let Some(id) = single_ident(&frag) {
                if !param_names.contains(&id.to_string()) {
                    inferred.push(id);
                }
            }
        }
        if inferred.is_empty() {
            return Err(Error::new(
                span,
                "du_t3::program!: could not infer applied arguments from target; specify `<Arg, ...>` before `for`",
            ));
        }
        inferred
    };

    Ok(Attach {
        attrs,
        span,
        lifetimes,
        params,
        sig_path,
        sig_targs,
        sig_indices,
        iarg_names,
        target_path,
        target_expr,
        where_preds,
    })
}

/// Parse one item of an `impl Dom { ... }` body: a `[pub] macro_rules!`, an
/// associated `zfn`, or an ordinary Rust item passed through verbatim.
fn parse_impl_item(b: &mut Cur, attrs: TokenStream) -> Result<ImplItem, Error> {
    let is_macro = b.peek_ident("macro_rules");
    let is_pub_macro = b.peek_ident("pub")
        && matches!(b.toks.get(b.pos + 1), Some(TokenTree::Ident(i)) if i == "macro_rules");
    if is_macro || is_pub_macro {
        if is_pub_macro {
            b.pos += 1;
        }
        return parse_macro(b, attrs, is_pub_macro);
    }
    if b.eat_ident("zfn") {
        return Ok(ImplItem::Zfn(parse_zfn(b, attrs)?));
    }
    for kw in ["decl", "zenum", "zstruct"] {
        if b.peek_ident(kw) {
            return Err(Error::new(
                b.span(),
                format!(
                    "du_t3::program!: `{kw}` cannot be declared inside `impl Dom {{ ... }}`; only `macro_rules!`, `zfn`, and ordinary Rust items are allowed"
                ),
            ));
        }
    }
    Ok(ImplItem::Rust(RustItem {
        attrs,
        tokens: take_rust_item(b)?,
    }))
}

/// Parse `macro_rules! name { rules }` once the keyword is in sight.
fn parse_macro(b: &mut Cur, attrs: TokenStream, is_pub: bool) -> Result<ImplItem, Error> {
    b.expect_ident("macro_rules", "to begin a macro definition")?;
    b.expect_punct('!', "after `macro_rules`")?;
    let name = b.expect_next_ident("expected the macro name")?;
    let body = b.expect_brace("expected the macro rules `{ ... }`")?;
    Ok(ImplItem::Macro(MacroDef {
        attrs,
        is_pub,
        name,
        body,
    }))
}
