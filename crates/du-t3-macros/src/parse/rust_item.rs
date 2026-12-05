//! Scanner for pass-through Rust items inside `impl Dom { ... }` blocks: it
//! finds the item's terminating `;` or `{ ... }` body while ignoring angle
//! brackets, brace initializers, and expression-position comparison operators.

use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};

use crate::diagnostics::Error;
use crate::parse::cursor::Cur;

/// Collect a pass-through Rust item: every token up to the first top-level
/// `;` or the first top-level `{ ... }` brace group (whichever comes first),
/// including that terminator as the item's body or `;`.
///
/// A `const`, `static`, `type`, or `use` item always ends at `;`, so a brace
/// initializer (`const X: u32 = { 1 };`) or a braced import list
/// (`use a::{b, c};`) never truncates it. Angle-bracket depth is tracked so a
/// `;` or brace inside `<...>` never ends the scan, but a `<` that is really
/// the less-than or shift operator of a const expression
/// (`pub const MASK: u32 = 1 << 4;`, `pub const ORDERED: bool = A < B;`)
/// never opens a level, so the terminating `;` is not skipped either.
pub fn take_rust_item(cur: &mut Cur) -> Result<TokenStream, Error> {
    let semi_only = ends_with_semi(&cur.toks, cur.pos);
    let initializer = semi_only && has_initializer(&cur.toks, cur.pos);
    let mut out: Vec<TokenTree> = Vec::new();
    let mut depth: usize = 0;
    let mut after_init_eq = false;
    loop {
        match cur.peek() {
            None => break,
            Some(TokenTree::Punct(p)) if p.as_char() == '<' => {
                let run = lt_run_len(&cur.toks, cur.pos);
                let bracket = if run == 2 {
                    matches!(out.last(), Some(TokenTree::Punct(p)) if p.as_char() == ':')
                } else if after_init_eq && depth == 0 {
                    type_context(out.last())
                } else {
                    !lt_is_operator(out.last(), cur.toks.get(cur.pos + 1))
                };
                if bracket {
                    depth += run;
                }
                out.extend(cur.toks[cur.pos..cur.pos + run].iter().cloned());
                cur.pos += run;
            }
            Some(TokenTree::Punct(p)) if p.as_char() == '>' && depth > 0 => {
                depth -= 1;
                out.push(cur.toks[cur.pos].clone());
                cur.pos += 1;
            }
            Some(TokenTree::Punct(p))
                if p.as_char() == '=' && depth == 0 && initializer && !after_init_eq =>
            {
                after_init_eq = true;
                out.push(cur.toks[cur.pos].clone());
                cur.pos += 1;
            }
            Some(t) if depth == 0 && rust_item_terminator(t, semi_only) => {
                out.push(t.clone());
                cur.pos += 1;
                return Ok(out.into_iter().collect());
            }
            Some(_) => {
                out.push(cur.toks[cur.pos].clone());
                cur.pos += 1;
            }
        }
    }
    Err(Error::new(
        cur.span(),
        "expected `;` or a `{ ... }` body to end the item",
    ))
}

/// Whether the pass-through Rust item starting at `start` ends at `;` only
/// (`const`, `static`, `type`, and `use` items) rather than at a `{ ... }`
/// body: a brace in their initializer, type, or import list is an opaque
/// group, never the item's body. Visibility qualifiers and leading modifiers
/// (`pub`, `unsafe`, `extern`, `async`) are skipped first; a `const fn`,
/// `const unsafe fn`, and `const extern "C" fn` are functions and keep a
/// brace body.
fn ends_with_semi(toks: &[TokenTree], start: usize) -> bool {
    let tok = |i: usize| toks.get(i);
    let mut i = start;
    if matches!(tok(i), Some(TokenTree::Ident(id)) if id == "pub") {
        i += 1;
        if matches!(tok(i), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
        {
            i += 1;
        }
    }
    i = skip_fn_modifiers(toks, i);
    match tok(i) {
        Some(TokenTree::Ident(id)) if id == "const" => {
            let after = skip_fn_modifiers(toks, i + 1);
            !matches!(tok(after), Some(TokenTree::Ident(next)) if next == "fn")
        }
        Some(TokenTree::Ident(id)) => {
            matches!(id.to_string().as_str(), "static" | "type" | "use")
        }
        _ => false,
    }
}

/// Whether the item at `start` begins with the `const` or `static` keyword
/// (after visibility and function modifiers), the two item kinds that carry an
/// initializer (`=`), so a top-level comparison `<` in that initializer is an
/// operator rather than an angle bracket. A `const fn` is a function and is
/// reported as `false`.
fn has_initializer(toks: &[TokenTree], start: usize) -> bool {
    let tok = |i: usize| toks.get(i);
    let mut i = start;
    if matches!(tok(i), Some(TokenTree::Ident(id)) if id == "pub") {
        i += 1;
        if matches!(tok(i), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
        {
            i += 1;
        }
    }
    i = skip_fn_modifiers(toks, i);
    match tok(i) {
        Some(TokenTree::Ident(id)) => matches!(id.to_string().as_str(), "const" | "static"),
        _ => false,
    }
}

/// Skip the function modifiers that may stand between `const` and `fn`
/// (`unsafe`, `async`, `extern "C"`).
fn skip_fn_modifiers(toks: &[TokenTree], mut i: usize) -> usize {
    loop {
        match toks.get(i) {
            Some(TokenTree::Ident(id)) if matches!(id.to_string().as_str(), "unsafe" | "async") => {
                i += 1;
            }
            Some(TokenTree::Ident(id)) if id == "extern" => {
                i += 1;
                if matches!(toks.get(i), Some(TokenTree::Literal(_))) {
                    i += 1;
                }
            }
            _ => return i,
        }
    }
}

/// Length (1 or 2) of the run of adjacent `<` punctuation at `pos`: a lone
/// `<`, or a joint `<<` (the shift operator, or two nested opening brackets
/// directly after a path separator, as in `Foo::<<A as B>::C>`).
fn lt_run_len(toks: &[TokenTree], pos: usize) -> usize {
    match (toks.get(pos), toks.get(pos + 1)) {
        (Some(TokenTree::Punct(p)), Some(TokenTree::Punct(q)))
            if p.as_char() == '<' && p.spacing() == Spacing::Joint && q.as_char() == '<' =>
        {
            2
        }
        _ => 1,
    }
}

/// Whether a `<` in an initializer is in type context: directly after a `::`
/// path separator or an `as` cast.
fn type_context(prev: Option<&TokenTree>) -> bool {
    matches!(prev, Some(TokenTree::Punct(p)) if p.as_char() == ':')
        || matches!(prev, Some(TokenTree::Ident(id)) if id == "as")
}

/// Whether `t` ends a pass-through Rust item: the `;` terminator, or — unless
/// the item is `const`, `static`, `type`, or `use` (`semi_only`) — a
/// `{ ... }` body.
fn rust_item_terminator(t: &TokenTree, semi_only: bool) -> bool {
    match t {
        TokenTree::Punct(p) => p.as_char() == ';',
        TokenTree::Group(g) => !semi_only && g.delimiter() == Delimiter::Brace,
        _ => false,
    }
}

/// Keywords that introduce a generic argument list, so a `<` directly after
/// one always opens a bracket (`fn<`, `impl<`, `trait<`, `type<`, ...).
const GENERIC_KEYWORDS: [&str; 8] = ["fn", "impl", "trait", "type", "struct", "enum", "union", "for"];

/// Whether a `<` following `prev` and preceding `next` is the less-than or
/// shift operator rather than an opening angle bracket. After a literal
/// (`1 << 4`), a delimited group (`(a) < b`), or any operator punctuation it
/// is an operator; after `::` or a single `:` it is a turbofish or a
/// qualified path; after a path segment it is a bracket unless the next token
/// shows a comparison in progress (`N < 4`, `N <= 4`).
fn lt_is_operator(prev: Option<&TokenTree>, next: Option<&TokenTree>) -> bool {
    match prev {
        None => false,
        Some(TokenTree::Literal(_)) | Some(TokenTree::Group(_)) => true,
        Some(TokenTree::Punct(p)) => p.as_char() != ':',
        Some(TokenTree::Ident(id)) => {
            let introduces_generics = GENERIC_KEYWORDS.contains(&id.to_string().as_str());
            !introduces_generics
                && (matches!(next, Some(TokenTree::Literal(_)))
                    || matches!(next, Some(TokenTree::Punct(p)) if p.as_char() == '='))
        }
    }
}
