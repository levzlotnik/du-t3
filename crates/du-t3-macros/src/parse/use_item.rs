//! Parser for kind-tagged `[pub] use <tree>;` imports and `extern <tree>;`
//! declarations inside `program!`.
//!
//! Supported forms:
//! - `[pub] use path::Item is zfn|ctor|zenum|zstruct|decl zfn [as Alias];`
//! - `[pub] use path::{self is zenum, A is ctor, B is zfn as Alias};`
//! - `[pub] use path::{A, B as Alias} is zfn;`
//! - `extern path::Item is zfn|zstruct|decl zfn;`
//! - `extern { TNat::{Add, Mul}, TBool::And } is zfn;`

use proc_macro2::{Delimiter, Ident, Span, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::Cur;
use crate::syntax::{ExternItem, UseItem, UseKind, UseLeaf};

/// Intermediate leaf collected while recursively parsing a `use`/`extern` tree,
/// before an enclosing `{...} is <kind>` group tag has been propagated.
struct PendingLeaf {
    leading_colon: bool,
    prefix: Vec<Ident>,
    name: Ident,
    kind: Option<UseKind>,
    alias: Option<Ident>,
    is_self: bool,
    span: Span,
}

/// Detect the removed pre-0.1.1 prefix kind syntax (`use zfn Path;`, etc.) and
/// return a targeted migration diagnostic.
fn reject_prefix_kind_syntax(cur: &Cur, kw: &str) -> Result<(), Error> {
    let is_old_single = matches!(
        cur.toks.get(cur.pos),
        Some(TokenTree::Ident(id))
            if matches!(id.to_string().as_str(), "zfn" | "ctor" | "zenum" | "zstruct")
    ) && matches!(
        cur.toks.get(cur.pos + 1),
        Some(TokenTree::Ident(_)) | Some(TokenTree::Group(_))
    );
    let is_old_decl = matches!(
        cur.toks.get(cur.pos),
        Some(TokenTree::Ident(id)) if id == "decl"
    ) && matches!(
        cur.toks.get(cur.pos + 1),
        Some(TokenTree::Ident(id)) if id == "zfn"
    );
    if is_old_single || is_old_decl {
        return Err(Error::new(
            cur.span(),
            format!(
                "du_t3::program!: prefix kind syntax `{kw} <kind> Path;` is not valid; write `{kw} Path is <kind>;` (or `extern Path is <kind>;` for already-in-scope items)"
            ),
        ));
    }
    Ok(())
}

/// Parse one kind tag after `is`: `zfn`, `ctor`, `zenum`, `zstruct`, or `decl zfn`.
fn parse_use_kind(cur: &mut Cur) -> Result<UseKind, Error> {
    if cur.eat_ident("zfn") {
        Ok(UseKind::Zfn)
    } else if cur.eat_ident("ctor") {
        Ok(UseKind::Ctor)
    } else if cur.eat_ident("zenum") {
        Ok(UseKind::Zenum)
    } else if cur.eat_ident("zstruct") {
        Ok(UseKind::Zstruct)
    } else if cur.eat_ident("decl") {
        cur.expect_ident("zfn", "after `is decl`")?;
        Ok(UseKind::DeclZfn)
    } else {
        Err(Error::new(
            cur.span(),
            "expected kind tag (`zfn`, `ctor`, `zenum`, `zstruct`, or `decl zfn`) after `is`",
        ))
    }
}

/// Parse one `[pub] use <tree>;` item after `pub` (if any) and `use` have been
/// consumed.
pub fn parse_use_item(cur: &mut Cur, is_pub: bool) -> Result<UseItem, Error> {
    reject_prefix_kind_syntax(cur, "use")?;
    let leading_colon = if cur.peek_double_colon() {
        cur.pos += 2;
        true
    } else {
        false
    };

    let mut pending = Vec::new();
    parse_tree(cur, leading_colon, &[], true, &mut pending)?;
    cur.expect_punct(';', "after `use` item")?;

    let mut leaves = Vec::with_capacity(pending.len());
    for leaf in pending {
        let Some(kind) = leaf.kind else {
            return Err(Error::new(
                leaf.span,
                format!(
                    "du_t3::program!: missing kind tag for `{}`; write `is zfn`, `is ctor`, `is zenum`, `is zstruct`, or `is decl zfn` (on the item or after its enclosing `{{...}}` group)",
                    leaf.name
                ),
            ));
        };
        if leaf.prefix.is_empty() && !leaf.leading_colon {
            if leaf.is_self {
                return Err(Error::new(
                    leaf.span,
                    format!(
                        "du_t3::program!: `self` in `use {}::{{self ...}}` has no parent path; write a qualified path or omit `self` if `{}` is already in scope",
                        leaf.name, leaf.name
                    ),
                ));
            }
            return Err(Error::new(
                leaf.span,
                format!(
                    "du_t3::program!: `use` requires a qualified path (e.g. `use Mod::{} is {};`); for an item already in scope, write `extern {} is {};`",
                    leaf.name,
                    kind.display_name(),
                    leaf.name,
                    kind.display_name(),
                ),
            ));
        }
        leaves.push(UseLeaf {
            leading_colon: leaf.leading_colon,
            prefix: leaf.prefix,
            name: leaf.name,
            kind,
            alias: leaf.alias,
            span: leaf.span,
        });
    }

    Ok(UseItem { is_pub, leaves })
}

/// Parse one `extern <tree>;` declaration after `extern` has been consumed.
pub fn parse_extern_item(cur: &mut Cur) -> Result<ExternItem, Error> {
    reject_prefix_kind_syntax(cur, "extern")?;
    let leading_colon = if cur.peek_double_colon() {
        cur.pos += 2;
        true
    } else {
        false
    };

    let mut pending = Vec::new();
    parse_tree(cur, leading_colon, &[], false, &mut pending)?;
    cur.expect_punct(';', "after `extern` declaration")?;

    let mut leaves = Vec::with_capacity(pending.len());
    for leaf in pending {
        let Some(kind) = leaf.kind else {
            return Err(Error::new(
                leaf.span,
                format!(
                    "du_t3::program!: missing kind tag for `{}`; write `is zfn`, `is zstruct`, or `is decl zfn` (on the item or after its enclosing `{{...}}` group)",
                    leaf.name
                ),
            ));
        };
        if matches!(kind, UseKind::Zenum | UseKind::Ctor) {
            return Err(Error::new(
                leaf.span,
                format!(
                    "du_t3::program!: `extern` is only needed for `zfn`, `zstruct`, and `decl zfn`; `{}` items already work without `extern`",
                    kind.display_name()
                ),
            ));
        }
        leaves.push(UseLeaf {
            leading_colon: leaf.leading_colon,
            prefix: leaf.prefix,
            name: leaf.name,
            kind,
            alias: None,
            span: leaf.span,
        });
    }

    Ok(ExternItem { leaves })
}

/// Recursively parse a `use` / `extern` tree into flattened [`PendingLeaf`]
/// entries, propagating any group-trailing `is <kind>` tag to untagged leaves.
fn parse_tree(
    cur: &mut Cur,
    leading_colon: bool,
    base_prefix: &[Ident],
    allow_alias: bool,
    out: &mut Vec<PendingLeaf>,
) -> Result<(), Error> {
    if let Some(TokenTree::Group(g)) = cur.peek() {
        if g.delimiter() == Delimiter::Brace {
            let inner = g.stream();
            cur.pos += 1;
            let mut inner_cur = Cur::new(inner);
            let mut group_leaves = Vec::new();
            while !inner_cur.eof() {
                parse_tree(
                    &mut inner_cur,
                    leading_colon,
                    base_prefix,
                    allow_alias,
                    &mut group_leaves,
                )?;
                if !inner_cur.eat_punct(',') {
                    break;
                }
            }
            if !inner_cur.eof() {
                return Err(Error::new(
                    inner_cur.span(),
                    "unexpected tokens inside `use`/`extern` group",
                ));
            }
            if cur.eat_ident("is") {
                let group_kind = parse_use_kind(cur)?;
                for leaf in &mut group_leaves {
                    if let Some(existing) = leaf.kind {
                        return Err(Error::new(
                            leaf.span,
                            format!(
                                "du_t3::program!: conflicting kind tag on `{}`: already tagged `is {}` inside a group tagged `is {}`",
                                leaf.name,
                                existing.display_name(),
                                group_kind.display_name(),
                            ),
                        ));
                    }
                    leaf.kind = Some(group_kind);
                }
            }
            out.extend(group_leaves);
            return Ok(());
        }
    }

    let mut seg_leading = leading_colon;
    if base_prefix.is_empty() && !seg_leading && cur.peek_double_colon() {
        cur.pos += 2;
        seg_leading = true;
    }

    let mut segs: Vec<Ident> = base_prefix.to_vec();
    let first = cur
        .next_ident()
        .ok_or_else(|| Error::new(cur.span(), "expected path identifier in `use`/`extern` item"))?;
    segs.push(first);

    while cur.peek_double_colon() {
        cur.pos += 2;
        if cur.peek_brace() {
            return parse_tree(cur, seg_leading, &segs, allow_alias, out);
        }
        let next = cur
            .next_ident()
            .ok_or_else(|| Error::new(cur.span(), "expected identifier or `{...}` after `::`"))?;
        segs.push(next);
    }

    let leaf_span = segs.last().map(Ident::span).unwrap_or_else(|| cur.span());
    let (name, is_self) = if segs.last().is_some_and(|id| id == "self") {
        segs.pop();
        let Some(mod_name) = segs.pop() else {
            return Err(Error::new(
                leaf_span,
                "du_t3::program!: `self` cannot appear without a module path",
            ));
        };
        if mod_name == "self" {
            return Err(Error::new(
                leaf_span,
                "du_t3::program!: invalid repeated `self::self` path",
            ));
        }
        (mod_name, true)
    } else {
        let name = segs
            .pop()
            .ok_or_else(|| Error::new(cur.span(), "empty path in `use`/`extern` item"))?;
        (name, false)
    };

    let mut kind: Option<UseKind> = None;
    let mut alias: Option<Ident> = None;
    loop {
        if cur.eat_ident("is") {
            if kind.is_some() {
                return Err(Error::new(
                    cur.span(),
                    "du_t3::program!: duplicate `is` kind tag on item",
                ));
            }
            kind = Some(parse_use_kind(cur)?);
        } else if cur.eat_ident("as") {
            if !allow_alias {
                return Err(Error::new(
                    cur.span(),
                    "du_t3::program!: aliases (`as ...`) are not allowed in `extern`; `extern` only registers already-in-scope paths",
                ));
            }
            if alias.is_some() {
                return Err(Error::new(
                    cur.span(),
                    "du_t3::program!: duplicate `as` alias on `use` item",
                ));
            }
            let a = cur
                .next_ident()
                .ok_or_else(|| Error::new(cur.span(), "expected alias identifier after `as`"))?;
            if a == "_" {
                return Err(Error::new(
                    a.span(),
                    "du_t3::program!: `as _` is not allowed in `use`; write `extern ...;` to register already-in-scope items without importing them",
                ));
            }
            alias = Some(a);
        } else {
            break;
        }
    }

    out.push(PendingLeaf {
        leading_colon: seg_leading,
        prefix: segs,
        name,
        kind,
        alias,
        is_self,
        span: leaf_span,
    });
    Ok(())
}
