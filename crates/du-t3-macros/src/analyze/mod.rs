//! Purely local, syntactic analysis utilities: type-argument detection,
//! bottom-up call/apply obligation collection, transitive capture closure,
//! let-binding substitution, bound rewriting, `zenum` constructor view
//! extraction, inline struct-literal recognition, ATB index-bound
//! inference, and the `Self` receiver sugar of `impl Dom` associated `zfn`s.

mod attached;

use proc_macro2::{Delimiter, Group, Ident, Punct, Spacing, Span, TokenStream, TokenTree};
use quote::quote;

use crate::convention::names;
use crate::parse::split_commas;
use crate::syntax::{Arg, Body, Ctor, Let, LitItem, Match, StructLit, Zenum};

pub use attached::{desugar_associated, first_receiver_span, first_receiver_span_body};

/// A pre-rendered `where`-clause obligation predicate.
#[derive(Clone)]
pub struct Oblig {
    /// The rendered trait-bound predicate.
    pub pred: TokenStream,
}

/// Apply a head path to argument tokens: `Head` when empty, else
/// `Head<Args...>`.
pub fn app(head: TokenStream, args: &[TokenStream]) -> TokenStream {
    if args.is_empty() {
        head
    } else {
        quote! { #head<#(#args),*> }
    }
}

/// Render a `::`-separated path from identifier segments.
pub fn path_ts(segs: &[Ident]) -> TokenStream {
    let mut out: Vec<TokenTree> = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        if i > 0 {
            out.push(TokenTree::Punct(Punct::new(':', Spacing::Joint)));
            out.push(TokenTree::Punct(Punct::new(':', Spacing::Alone)));
        }
        out.push(TokenTree::Ident(s.clone()));
    }
    out.into_iter().collect()
}

/// Extract the single identifier if `ts` consists of exactly one `Ident`.
pub fn single_ident(ts: &TokenStream) -> Option<Ident> {
    let mut iter = ts.clone().into_iter();
    let first = iter.next()?;
    if iter.next().is_some() {
        return None;
    }
    match first {
        TokenTree::Ident(id) => Some(id),
        _ => None,
    }
}

/// Whether a parameter bound is the kernel sort `Type`.
pub fn is_type_bound(bound: &TokenStream) -> bool {
    single_ident(bound).is_some_and(|id| id == names::TYPE)
}

/// Whether a single argument expression denotes a `Type`: an in-scope
/// identifier bound by `Type`, or a path whose final segment (ignoring a
/// trailing `<...>`) is `AsType`.
pub fn is_type_arg(arg: &TokenStream, scope: &[(Ident, TokenStream)]) -> bool {
    let toks: Vec<TokenTree> = arg.clone().into_iter().collect();
    if toks.len() == 1 {
        if let TokenTree::Ident(id) = &toks[0] {
            let name = id.to_string();
            if let Some((_, bound)) = scope.iter().find(|(n, _)| n == &name) {
                return is_type_bound(bound);
            }
            return false;
        }
        return false;
    }
    matches!(final_path_segment(&toks).as_deref(), Some(names::AS_TYPE))
}

/// Final identifier segment of a path with an optional trailing `<...>`
/// argument list, when `toks` has exactly that shape.
fn final_path_segment(toks: &[TokenTree]) -> Option<String> {
    let end = trailing_angle_start(toks)?;
    let path = &toks[..end];
    let mut last: Option<String> = None;
    let mut i = 0;
    while i < path.len() {
        match &path[i] {
            TokenTree::Ident(id) => {
                last = Some(id.to_string());
                i += 1;
            }
            TokenTree::Punct(p) if p.as_char() == ':' => {
                if i + 1 >= path.len() {
                    return None;
                }
                match &path[i + 1] {
                    TokenTree::Punct(q) if q.as_char() == ':' => i += 2,
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    last
}

/// Index of the `<` opening a trailing balanced `<...>` reaching the end of
/// `toks`, or `toks.len()` when there is no trailing angle group.
fn trailing_angle_start(toks: &[TokenTree]) -> Option<usize> {
    let mut depth: isize = 0;
    let mut open: Option<usize> = None;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => {
                if depth == 0 {
                    open = Some(i);
                }
                depth += 1;
            }
            TokenTree::Punct(p) if p.as_char() == '>' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    Some(open.unwrap_or(toks.len()))
}

/// Rewrite `Dom::AsTrait` / `Dom::AsType` / `Dom::Gate` self-references inside
/// a domain's own submodules into `super::` paths.
pub fn rewrite_self(ts: &TokenStream, dom: &str) -> TokenStream {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let is_dom = matches!(&toks[i], TokenTree::Ident(id) if id == dom);
        if is_dom
            && i + 3 < toks.len()
            && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i + 2], TokenTree::Punct(p) if p.as_char() == ':')
        {
            if let TokenTree::Ident(t) = &toks[i + 3] {
                if matches!(
                    t.to_string().as_str(),
                    names::AS_TRAIT | names::AS_TYPE | names::GATE
                ) {
                    out.extend(quote! { super::#t });
                    i += 4;
                    continue;
                }
            }
        }
        out.push(toks[i].clone());
        i += 1;
    }
    out.into_iter().collect()
}

/// Substitute constructor coordinate names with domain parameter names.
pub fn apply_sigma(ts: &TokenStream, sigma: &[(String, Ident)]) -> TokenStream {
    if sigma.is_empty() {
        return ts.clone();
    }
    let out: Vec<TokenTree> = ts
        .clone()
        .into_iter()
        .map(|t| match &t {
            TokenTree::Ident(i) => match sigma.iter().find(|(k, _)| *k == i.to_string()) {
                Some((_, v)) => TokenTree::Ident(v.clone()),
                None => t,
            },
            _ => t,
        })
        .collect();
    out.into_iter().collect()
}

/// Rewrite occurrences of `names` into `Self::Name` projections for the
/// `let`-bound associated types of a `ComputeBlock` (their bounds, the block's
/// result bound, and the result body of a block tail).
/// An identifier that is an associated-type binding *label* (immediately
/// followed by `=`, as in `Vec::AsTrait<T, N = ...>`) is a name, not a value,
/// and is never rewritten.
pub fn rewrite_scope(ts: &TokenStream, names_in_scope: &[Ident]) -> TokenStream {
    if names_in_scope.is_empty() {
        return ts.clone();
    }
    fn go(toks: Vec<TokenTree>, names_in_scope: &[Ident]) -> Vec<TokenTree> {
        let mut out: Vec<TokenTree> = Vec::new();
        for idx in 0..toks.len() {
            let t = &toks[idx];
            match t {
                TokenTree::Ident(id)
                    if names_in_scope.iter().any(|n| n == id)
                        && !matches!(
                            toks.get(idx + 1),
                            Some(TokenTree::Punct(p)) if p.as_char() == '='
                        ) =>
                {
                    let n = id.clone();
                    out.extend(quote! { Self::#n });
                }
                TokenTree::Group(g) => {
                    let inner = go(g.stream().into_iter().collect(), names_in_scope);
                    let mut outer = TokenTree::Group(Group::new(
                        g.delimiter(),
                        inner.into_iter().collect(),
                    ));
                    outer.set_span(g.span());
                    out.push(outer);
                }
                _ => out.push(t.clone()),
            }
        }
        out
    }
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    go(toks, names_in_scope).into_iter().collect()
}

/// Transitively substitute `let`-bound identifiers with their right-hand sides
/// for `ComputeBlock` `where`-clause obligations (avoiding `Self::LetVar` in
/// `impl ComputeBlock`'s own `where`-clause, which triggers `E0275`).
pub fn subst_lets(ts: &TokenStream, lets: &[Let]) -> TokenStream {
    if lets.is_empty() {
        return ts.clone();
    }
    let mut current: Vec<TokenTree> = ts.clone().into_iter().collect();
    for _ in 0..=lets.len() {
        let mut changed = false;
        let mut next: Vec<TokenTree> = Vec::new();
        for t in current.into_iter() {
            match &t {
                TokenTree::Ident(i) => match lets.iter().find(|l| l.name == *i) {
                    Some(l) => {
                        changed = true;
                        next.extend(l.rhs.clone().into_iter());
                    }
                    None => next.push(t),
                },
                TokenTree::Group(g) => {
                    let inner = subst_lets(&g.stream(), lets);
                    let mut outer = TokenTree::Group(Group::new(g.delimiter(), inner));
                    outer.set_span(g.span());
                    next.push(outer);
                }
                _ => next.push(t),
            }
        }
        current = next;
        if !changed {
            break;
        }
    }
    current.into_iter().collect()
}

/// Whether an identifier with `name` occurs anywhere in `ts`.
pub fn token_occurs(name: &str, ts: &TokenStream) -> bool {
    fn go(name: &str, toks: &[TokenTree]) -> bool {
        toks.iter().any(|t| match t {
            TokenTree::Ident(i) => i == name,
            TokenTree::Group(g) => go(name, &g.stream().into_iter().collect::<Vec<_>>()),
            _ => false,
        })
    }
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    go(name, &toks)
}

/// Compute the transitive closure of ambient variables mentioned in `scan`
/// (including variables mentioned inside the bounds of already-captured
/// variables), preserving ambient declaration order.
pub fn capture_closure(
    scan: &TokenStream,
    ambient: &[(Ident, TokenStream)],
) -> Vec<(Ident, TokenStream)> {
    let mut set: Vec<String> = Vec::new();
    for (n, _) in ambient {
        let n_str = n.to_string();
        if token_occurs(&n_str, scan) {
            set.push(n_str);
        }
    }
    loop {
        let mut changed = false;
        for (n, b) in ambient {
            if set.iter().any(|s| s == &n.to_string()) {
                for (m, _) in ambient {
                    let m_str = m.to_string();
                    if !set.iter().any(|x| x == &m_str) && token_occurs(&m_str, b) {
                        set.push(m_str);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    ambient
        .iter()
        .filter(|(n, _)| set.iter().any(|s| s == &n.to_string()))
        .cloned()
        .collect()
}

/// One associated-type index binding inside `Dom::AsTrait<Params..., Idx [: Bound] = Value>`.
#[derive(Clone)]
pub struct ScrutAtb {
    /// The index associated-type name (e.g. `N`).
    pub name: Ident,
    /// Optional explicit index trait bound (`: Nat::AsTrait`) written in a
    /// `match` scrutinee type.
    pub bound: Option<TokenStream>,
    /// The bound index expression (`Nat::Zero`, `V1::N`, `NPrev`, etc.).
    pub value: TokenStream,
}

/// Parsed view of `Dom::AsTrait<Params..., Idx [: Bound] = Value, ...>`.
#[derive(Clone)]
pub struct ScrutType {
    /// Domain path segments preceding `AsTrait`.
    pub dom: Vec<Ident>,
    /// Positional domain parameter arguments (arguments without top-level `=`).
    pub params: Vec<TokenStream>,
    /// Associated-type index bindings (`Idx [: Bound] = Value`).
    pub atbs: Vec<ScrutAtb>,
}

/// Render a `ScrutType` as valid Rust `Dom::AsTrait<Params..., Idx = Value, ...>`
/// with any `: Bound` annotations on ATBs stripped.
pub fn strip_scrut_atb_bounds(st: &ScrutType) -> TokenStream {
    let dom = path_ts(&st.dom);
    let mut args: Vec<TokenStream> = st.params.clone();
    for a in &st.atbs {
        let n = &a.name;
        let v = &a.value;
        args.push(quote! { #n = #v });
    }
    app(quote! { #dom::AsTrait }, &args)
}

/// Render a `ScrutType`'s base eliminator `Dom::HasElim<Params...>` without
/// index ATBs (used to qualify associated index projections like
/// `<Ctor as Dom::HasElim<Params...>>::N`).
pub fn scrut_has_elim_no_atbs(st: &ScrutType) -> TokenStream {
    let dom = path_ts(&st.dom);
    app(quote! { #dom::HasElim }, &st.params)
}

/// Collect every `Path::Call<Args...>` and `Path::Apply<TArgs..., F,
/// TermArgs...>` obligation bottom-up (inner calls first) under the
/// `Body: Eval<AllArgs...>` ABI.
pub fn collect_calls(ts: &TokenStream, scope: &[(Ident, TokenStream)]) -> Vec<Oblig> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Group(g) => {
                out.extend(collect_calls(&g.stream(), scope));
                i += 1;
            }
            TokenTree::Ident(first) => {
                let mut segs: Vec<Ident> = vec![first.clone()];
                let mut end = i + 1;
                while end + 2 < toks.len()
                    && matches!(&toks[end], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[end + 1], TokenTree::Punct(p) if p.as_char() == ':')
                {
                    if let TokenTree::Ident(next_id) = &toks[end + 2] {
                        segs.push(next_id.clone());
                        end += 3;
                    } else {
                        break;
                    }
                }
                let is_call = segs.len() >= 2 && segs.last().is_some_and(|s| s == names::CALL);
                let is_apply = segs.len() >= 2 && segs.last().is_some_and(|s| s == names::APPLY);
                if (is_call || is_apply)
                    && end < toks.len()
                    && matches!(&toks[end], TokenTree::Punct(p) if p.as_char() == '<')
                {
                    let mut depth = 1usize;
                    let mut j = end + 1;
                    while j < toks.len() && depth > 0 {
                        match &toks[j] {
                            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
                            TokenTree::Punct(p) if p.as_char() == '>' => depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    if depth == 0 {
                        let inner: TokenStream = toks[end + 1..j - 1].to_vec().into_iter().collect();
                        out.extend(collect_calls(&inner, scope));
                        let args = split_commas(&inner);
                        let callee = path_ts(&segs[..segs.len() - 1]);
                        if is_call {
                            let ev = app(quote! { #callee::Eval }, &args);
                            out.push(Oblig {
                                pred: quote! { #callee::Body: #ev },
                            });
                        } else {
                            let mut targs: Vec<TokenStream> = Vec::new();
                            let mut f_arg: Option<TokenStream> = None;
                            let mut term_args: Vec<TokenStream> = Vec::new();
                            for a in &args {
                                if f_arg.is_none() {
                                    if is_type_arg(a, scope) {
                                        targs.push(a.clone());
                                    } else {
                                        f_arg = Some(a.clone());
                                    }
                                } else {
                                    term_args.push(a.clone());
                                }
                            }
                            if let Some(f) = f_arg {
                                let ev_args: Vec<TokenStream> = targs
                                    .iter()
                                    .cloned()
                                    .chain(term_args.iter().cloned())
                                    .collect();
                                let ev = app(quote! { #callee::Eval }, &ev_args);
                                out.push(Oblig {
                                    pred: quote! { #f: #ev },
                                });
                            }
                        }
                        i = j;
                        continue;
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    dedup_obligs(out)
}

/// Whether two token streams consist of the same tokens. Punctuation is
/// compared by character only: a run such as `>>` may arrive as one joint
/// pair or as separate tokens depending on how it was written, so the string
/// form of a stream is not a reliable equality test.
pub fn same_tokens(a: &TokenStream, b: &TokenStream) -> bool {
    let mut left: Vec<TokenTree> = a.clone().into_iter().collect();
    let mut right: Vec<TokenTree> = b.clone().into_iter().collect();
    loop {
        match (left.pop(), right.pop()) {
            (None, None) => return true,
            (Some(x), Some(y)) => {
                let equal = match (&x, &y) {
                    (TokenTree::Punct(p), TokenTree::Punct(q)) => p.as_char() == q.as_char(),
                    (TokenTree::Ident(i), TokenTree::Ident(j)) => i.to_string() == j.to_string(),
                    (TokenTree::Literal(i), TokenTree::Literal(j)) => {
                        i.to_string() == j.to_string()
                    }
                    (
                        TokenTree::Group(g),
                        TokenTree::Group(h),
                    ) => {
                        g.delimiter() == h.delimiter()
                            && same_tokens(&g.stream(), &h.stream())
                    }
                    _ => false,
                };
                if !equal {
                    return false;
                }
            }
            _ => return false,
        }
    }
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

/// Collect the argument lists of every recursive self-call `SelfName::Call<Args...>`
/// (or unqualified `Call<Args...>`) appearing inside `ts`, bottom-up.
pub fn collect_self_call_args(ts: &TokenStream, self_name: &str) -> Vec<Vec<TokenStream>> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            TokenTree::Group(g) => {
                out.extend(collect_self_call_args(&g.stream(), self_name));
                i += 1;
            }
            TokenTree::Ident(first) => {
                let mut segs: Vec<Ident> = vec![first.clone()];
                let mut end = i + 1;
                while end + 2 < toks.len()
                    && matches!(&toks[end], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[end + 1], TokenTree::Punct(p) if p.as_char() == ':')
                {
                    if let TokenTree::Ident(next_id) = &toks[end + 2] {
                        segs.push(next_id.clone());
                        end += 3;
                    } else {
                        break;
                    }
                }
                let is_self_call = segs.len() >= 2
                    && segs.last().is_some_and(|s| s == names::CALL)
                    && segs[segs.len() - 2] == self_name;
                if is_self_call
                    && end < toks.len()
                    && matches!(&toks[end], TokenTree::Punct(p) if p.as_char() == '<')
                {
                    let mut depth = 1usize;
                    let mut j = end + 1;
                    while j < toks.len() && depth > 0 {
                        match &toks[j] {
                            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
                            TokenTree::Punct(p) if p.as_char() == '>' => depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    if depth == 0 {
                        let inner: TokenStream = toks[end + 1..j - 1].to_vec().into_iter().collect();
                        out.extend(collect_self_call_args(&inner, self_name));
                        out.push(split_commas(&inner));
                        i = j;
                        continue;
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    out
}

/// Substitute identifiers according to `map`, recursing into delimited groups
/// and skipping identifiers that immediately follow `::`.
pub fn subst_idents(ts: &TokenStream, map: &[(String, TokenStream)]) -> TokenStream {
    if map.is_empty() {
        return ts.clone();
    }
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let prev_colon_colon = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        match &toks[i] {
            TokenTree::Ident(id) if !prev_colon_colon => {
                if let Some((_, repl)) = map.iter().find(|(k, _)| *k == id.to_string()) {
                    out.extend(repl.clone());
                } else {
                    out.push(toks[i].clone());
                }
                i += 1;
            }
            TokenTree::Group(g) => {
                let inner = subst_idents(&g.stream(), map);
                let mut outer = TokenTree::Group(Group::new(g.delimiter(), inner));
                outer.set_span(g.span());
                out.push(outer);
                i += 1;
            }
            _ => {
                out.push(toks[i].clone());
                i += 1;
            }
        }
    }
    out.into_iter().collect()
}

/// Substitute occurrences of parameter `param` with `repl`:
/// - `param::Assoc` becomes `repl::Assoc` when `repl` is a bare identifier,
///   or `<repl as qual_trait>::Assoc` when `repl` is a compound type and
///   `qual_trait` is provided.
/// - Bare `param` becomes `repl`.
pub fn subst_param(
    ts: &TokenStream,
    param: &str,
    repl: &TokenStream,
    qual_trait: Option<&TokenStream>,
) -> TokenStream {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let repl_is_ident = single_ident(repl).is_some();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let prev_colon_colon = i >= 2
            && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
        match &toks[i] {
            TokenTree::Ident(id) if !prev_colon_colon && id == param => {
                let has_assoc = i + 3 < toks.len()
                    && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i + 2], TokenTree::Punct(p) if p.as_char() == ':')
                    && matches!(&toks[i + 3], TokenTree::Ident(_));
                if has_assoc {
                    let assoc = &toks[i + 3];
                    if repl_is_ident {
                        out.extend(quote! { #repl::#assoc });
                    } else if let Some(qt) = qual_trait {
                        out.extend(quote! { <#repl as #qt>::#assoc });
                    } else {
                        out.extend(quote! { #repl::#assoc });
                    }
                    i += 4;
                } else {
                    out.extend(repl.clone());
                    i += 1;
                }
            }
            TokenTree::Group(g) => {
                let inner = subst_param(&g.stream(), param, repl, qual_trait);
                let mut outer = TokenTree::Group(Group::new(g.delimiter(), inner));
                outer.set_span(g.span());
                out.push(outer);
                i += 1;
            }
            _ => {
                out.push(toks[i].clone());
                i += 1;
            }
        }
    }
    out.into_iter().collect()
}

/// Parse one angle-bracket argument inside `Dom::AsTrait<...>` as an ATB
/// (`Idx [: Bound] = Value`) if it contains a top-level `=`, else `None`.
fn parse_scrut_atb(frag: &TokenStream) -> Option<ScrutAtb> {
    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
    let mut depth = 0usize;
    let mut eq_pos: Option<usize> = None;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' && depth > 0 => depth -= 1,
            TokenTree::Punct(p) if p.as_char() == '=' && depth == 0 => {
                eq_pos = Some(i);
                break;
            }
            _ => {}
        }
    }
    let eq_idx = eq_pos?;
    let lhs = &toks[..eq_idx];
    let rhs: TokenStream = toks[eq_idx + 1..].to_vec().into_iter().collect();
    if lhs.is_empty() || rhs.is_empty() {
        return None;
    }
    let TokenTree::Ident(name) = &lhs[0] else {
        return None;
    };
    let bound = if lhs.len() == 1 {
        None
    } else if lhs.len() >= 3
        && matches!(&lhs[1], TokenTree::Punct(p) if p.as_char() == ':')
        && !matches!(&lhs[2], TokenTree::Punct(p) if p.as_char() == ':')
    {
        Some(lhs[2..].to_vec().into_iter().collect())
    } else {
        return None;
    };
    Some(ScrutAtb {
        name: name.clone(),
        bound,
        value: rhs,
    })
}

/// Split a scrutinee type `Path::AsTrait<Params..., Idx [: Bound] = Value, ...>`
/// into its domain path segments, positional params, and ATB index bindings.
pub fn split_scrut_type(ty: &TokenStream) -> Option<ScrutType> {
    let toks: Vec<TokenTree> = ty.clone().into_iter().collect();
    if toks.is_empty() {
        return None;
    }
    let mut segs: Vec<Ident> = Vec::new();
    let mut idx = 0;
    loop {
        match toks.get(idx) {
            Some(TokenTree::Ident(id)) => {
                segs.push(id.clone());
                idx += 1;
            }
            _ => return None,
        }
        if idx + 1 < toks.len()
            && matches!(&toks[idx], TokenTree::Punct(p) if p.as_char() == ':')
            && matches!(&toks[idx + 1], TokenTree::Punct(p) if p.as_char() == ':')
        {
            idx += 2;
        } else {
            break;
        }
    }
    if segs.len() < 2 || segs.last()? != names::AS_TRAIT {
        return None;
    }
    segs.pop();
    let mut params = Vec::new();
    let mut atbs = Vec::new();
    if idx == toks.len() {
        return Some(ScrutType {
            dom: segs,
            params,
            atbs,
        });
    }
    if idx + 2 <= toks.len()
        && matches!(&toks[idx], TokenTree::Punct(p) if p.as_char() == '<')
        && matches!(&toks[toks.len() - 1], TokenTree::Punct(p) if p.as_char() == '>')
    {
        let inner: TokenStream = toks[idx + 1..toks.len() - 1]
            .to_vec()
            .into_iter()
            .collect();
        for frag in split_commas(&inner) {
            if let Some(atb) = parse_scrut_atb(&frag) {
                atbs.push(atb);
            } else {
                params.push(frag);
            }
        }
        Some(ScrutType {
            dom: segs,
            params,
            atbs,
        })
    } else {
        None
    }
}

/// Whether a bound starts with `Dom::AsTrait`.
pub fn is_self_astrait(bound: &TokenStream, dom: &str) -> bool {
    let toks: Vec<TokenTree> = bound.clone().into_iter().collect();
    toks.len() >= 4
        && matches!(&toks[0], TokenTree::Ident(i) if i == dom)
        && matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[2], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[3], TokenTree::Ident(i) if i == names::AS_TRAIT)
}

/// Whether a bound contains an `AsTrait` segment.
pub fn has_astrait(bound: &TokenStream) -> bool {
    bound
        .clone()
        .into_iter()
        .any(|t| matches!(t, TokenTree::Ident(i) if i == names::AS_TRAIT))
}

/// Whether a bound contains an `Interface` segment (record witness parameter).
pub fn has_interface(bound: &TokenStream) -> bool {
    bound
        .clone()
        .into_iter()
        .any(|t| matches!(t, TokenTree::Ident(i) if i == names::INTERFACE))
}

/// Extract the argument of the first `TypeCheck<...>` in a bound.
pub fn find_typecheck_arg(bound: &TokenStream) -> Option<TokenStream> {
    let toks: Vec<TokenTree> = bound.clone().into_iter().collect();
    let mut i = 0;
    while i + 1 < toks.len() {
        if matches!(&toks[i], TokenTree::Ident(id) if id == names::TYPE_CHECK)
            && matches!(&toks[i + 1], TokenTree::Punct(p) if p.as_char() == '<')
        {
            let mut depth = 1usize;
            let mut j = i + 2;
            while j < toks.len() && depth > 0 {
                match &toks[j] {
                    TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
                    TokenTree::Punct(p) if p.as_char() == '>' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            if depth == 0 {
                return Some(toks[i + 2..j - 1].to_vec().into_iter().collect());
            }
        }
        i += 1;
    }
    None
}

/// Rewrite every `AsTrait` identifier in a bound into `AsType`.
pub fn astrait_to_astype(bound: &TokenStream) -> TokenStream {
    bound
        .clone()
        .into_iter()
        .map(|t| match &t {
            TokenTree::Ident(i) if i == names::AS_TRAIT => {
                TokenTree::Ident(Ident::new(names::AS_TYPE, i.span()))
            }
            _ => t,
        })
        .collect()
}

/// Split pattern arguments into bare token expressions and typed `(name,
/// bound)` pairs.
pub fn split_pat_args(args: &[Arg]) -> (Vec<TokenStream>, Vec<(Ident, TokenStream)>) {
    let mut bare = Vec::new();
    let mut typed = Vec::new();
    for a in args {
        match a {
            Arg::Bare { tokens } => bare.push(tokens.clone()),
            Arg::Typed { name, bound } => typed.push((name.clone(), bound.clone())),
        }
    }
    (bare, typed)
}

/// Extract parameter names from a `zstruct` runtime `fn` signature for
/// forwarding through `I::name(...)`.
pub fn fn_param_names(sig: &TokenStream) -> Result<Vec<TokenStream>, String> {
    for t in sig.clone() {
        if let TokenTree::Group(g) = t {
            if g.delimiter() == Delimiter::Parenthesis {
                let mut out = Vec::new();
                for frag in split_commas(&g.stream()) {
                    let toks: Vec<TokenTree> = frag.clone().into_iter().collect();
                    if toks.is_empty() {
                        continue;
                    }
                    match &toks[0] {
                        TokenTree::Ident(id) => out.push(quote! { #id }),
                        _ => {
                            return Err(
                                "du_t3::program!: fn parameters must be named for forwarding".to_string()
                            )
                        }
                    }
                }
                return Ok(out);
            }
        }
    }
    Err("du_t3::program!: fn items require a parameter list".to_string())
}

/// Flatten all tokens referenced inside a `match` (its scrutinee, type, arm
/// patterns, and arm bodies) for capture analysis; `ty` is the resolved
/// scrutinee type.
pub fn scan_match(m: &Match, ty: &TokenStream) -> TokenStream {
    let mut ts = TokenStream::new();
    ts.extend(m.scrut.clone());
    ts.extend(ty.clone());
    for arm in &m.arms {
        for a in &arm.args {
            match a {
                Arg::Bare { tokens } => ts.extend(tokens.clone()),
                Arg::Typed { name, bound } => {
                    ts.extend(quote! { #name: #bound });
                }
            }
        }
        ts.extend(scan_body(&arm.body));
    }
    ts
}

/// Flatten all tokens inside the arms and type of a `match`, excluding its
/// scrutinee expression (used when lowering an arbitrary scrutinee expression
/// into a fresh `__Scrut` slot so the child match does not needlessly capture
/// variables that only appear in the outer scrutinee expression); `ty` is the
/// resolved scrutinee type.
pub fn scan_match_arms_and_ty(m: &Match, ty: &TokenStream) -> TokenStream {
    let mut ts = TokenStream::new();
    ts.extend(ty.clone());
    for arm in &m.arms {
        for a in &arm.args {
            match a {
                Arg::Bare { tokens } => ts.extend(tokens.clone()),
                Arg::Typed { name, bound } => {
                    ts.extend(quote! { #name: #bound });
                }
            }
        }
        ts.extend(scan_body(&arm.body));
    }
    ts
}

/// Flatten all tokens referenced inside a `Body`.
pub fn scan_body(body: &Body) -> TokenStream {
    match body {
        Body::Expr(e) => e.clone(),
        Body::Match(inner) => scan_match(inner, &inner.ty.clone().unwrap_or_default()),
        Body::Lets(lets, tail) => {
            let mut ts = TokenStream::new();
            for l in lets {
                let n = &l.name;
                let b = &l.bound;
                let r = &l.rhs;
                ts.extend(quote! { #n: #b = #r; });
            }
            ts.extend(scan_body(tail));
            ts
        }
        Body::StructLit(sl) => scan_struct_lit(sl),
    }
}

/// Flatten all tokens referenced inside a `StructLit` (its type arguments and
/// items).
pub fn scan_struct_lit(sl: &StructLit) -> TokenStream {
    let mut ts = TokenStream::new();
    for ta in &sl.targs {
        ts.extend(ta.clone());
    }
    for item in &sl.items {
        match item {
            LitItem::Type { name, rhs } => ts.extend(quote! { type #name = #rhs; }),
            LitItem::Const { name, ty, rhs } => ts.extend(quote! { const #name: #ty = #rhs; }),
            LitItem::Fn { name, sig, body } => ts.extend(quote! { fn #name #sig { #body } }),
        }
    }
    ts
}

/// Emit-facing view of a `zenum` constructor.
pub struct CtorView {
    /// Every constructor arg as `(name, rewritten bound)` for the struct and
    /// impl generic lists.
    pub generics: Vec<(Ident, TokenStream)>,
    /// Uniform domain-parameter coordinate names, in order.
    pub coords: Vec<Ident>,
    /// Coordinate expressions written in the result type (`HasElim` param args).
    pub ret_coords: Vec<TokenStream>,
    /// Index expressions in `z.indices` declaration order (`(idx_name, expr)`).
    pub ret_indices: Vec<(Ident, TokenStream)>,
    /// Substitution mapping constructor coordinate names to domain param names.
    pub sigma: Vec<(String, Ident)>,
    /// Non-coordinate fields as `(name, cleaned raw bound)`.
    pub fields: Vec<(Ident, TokenStream)>,
}

/// Strip fresh index-binder ATBs (`Idx = FreshIdent`) from a constructor field
/// bound `Dom::AsTrait<Params..., Idx = Val, ...>`, recording
/// `FreshIdent ↦ field::Idx` in `binder_map`.
fn desugar_field_binders(
    field_name: &Ident,
    bound: &TokenStream,
    declared_names: &[String],
    binder_map: &mut Vec<(String, TokenStream)>,
) -> TokenStream {
    let Some(st) = split_scrut_type(bound) else {
        return subst_idents(bound, binder_map);
    };
    if st.atbs.is_empty() {
        return subst_idents(bound, binder_map);
    }
    let dom = path_ts(&st.dom);
    let mut kept_args: Vec<TokenStream> = st
        .params
        .iter()
        .map(|p| subst_idents(p, binder_map))
        .collect();
    for a in &st.atbs {
        let is_fresh_binder = a.bound.is_none()
            && single_ident(&a.value).is_some_and(|id| {
                let s = id.to_string();
                !declared_names.contains(&s) && !binder_map.iter().any(|(k, _)| *k == s)
            });
        if is_fresh_binder {
            let fresh = single_ident(&a.value).expect("checked single ident");
            let idx_name = &a.name;
            binder_map.push((fresh.to_string(), quote! { #field_name::#idx_name }));
        } else {
            let idx_name = &a.name;
            let val = subst_idents(&a.value, binder_map);
            kept_args.push(quote! { #idx_name = #val });
        }
    }
    app(quote! { #dom::AsTrait }, &kept_args)
}

/// Build the emit-facing view of a `zenum` constructor.
pub fn ctor_view(z: &Zenum, c: &Ctor) -> Option<CtorView> {
    let dom = z.name.to_string();
    let mut declared_names: Vec<String> = z.params.iter().map(|p| p.name.to_string()).collect();
    for arg in &c.args {
        match arg {
            Arg::Typed { name, .. } => declared_names.push(name.to_string()),
            Arg::Bare { tokens } => {
                if let Some(id) = single_ident(tokens) {
                    declared_names.push(id.to_string());
                }
            }
        }
    }

    let ret_parsed = match &c.ret {
        Some(ret) => {
            let st = split_scrut_type(ret)?;
            if st.dom.len() != 1 || st.dom[0] != dom {
                return None;
            }
            Some(st)
        }
        None => None,
    };

    let ret_param_idents: Vec<String> = ret_parsed
        .as_ref()
        .map(|st| {
            st.params
                .iter()
                .filter_map(|p| single_ident(p).map(|id| id.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut generics = Vec::new();
    let mut coords: Vec<Ident> = Vec::new();
    let mut fields = Vec::new();
    let mut binder_map: Vec<(String, TokenStream)> = Vec::new();
    let mut coord_slots_left = z.params.len();

    for arg in &c.args {
        match arg {
            Arg::Typed { name, bound } => {
                let is_declared_param = z
                    .params
                    .iter()
                    .any(|p| p.name == *name && p.bound.to_string() == bound.to_string());
                let is_coord = if ret_parsed.is_some() {
                    ret_param_idents.contains(&name.to_string()) && coords.len() < z.params.len()
                } else {
                    coord_slots_left > 0 && (is_type_bound(bound) || is_declared_param)
                };
                if is_coord {
                    let clean_bound = subst_idents(bound, &binder_map);
                    let rewritten = rewrite_self(&clean_bound, &dom);
                    coords.push(name.clone());
                    coord_slots_left = coord_slots_left.saturating_sub(1);
                    generics.push((name.clone(), rewritten));
                } else {
                    let clean_bound =
                        desugar_field_binders(name, bound, &declared_names, &mut binder_map);
                    let rewritten = rewrite_self(&clean_bound, &dom);
                    fields.push((name.clone(), clean_bound));
                    generics.push((name.clone(), rewritten));
                }
            }
            Arg::Bare { tokens } => {
                let name = single_ident(tokens)?;
                let param = z.params.iter().find(|p| p.name == name)?;
                coords.push(name.clone());
                coord_slots_left = coord_slots_left.saturating_sub(1);
                let rewritten = rewrite_self(&param.bound, &dom);
                generics.push((name, rewritten));
            }
        }
    }

    let mut sigma = Vec::new();
    let ret_coords: Vec<TokenStream>;
    let mut ret_indices: Vec<(Ident, TokenStream)> = Vec::new();

    match ret_parsed {
        Some(st) => {
            if st.params.len() != z.params.len() {
                return None;
            }
            ret_coords = st
                .params
                .iter()
                .map(|p| subst_idents(p, &binder_map))
                .collect();
            for (arg, param) in st.params.iter().zip(z.params.iter()) {
                let k = single_ident(arg)?.to_string();
                sigma.push((k, param.name.clone()));
            }
            for idx_param in &z.indices {
                let matching = st.atbs.iter().find(|a| a.name == idx_param.name)?;
                let val = subst_idents(&matching.value, &binder_map);
                ret_indices.push((idx_param.name.clone(), val));
            }
        }
        None => {
            if !z.indices.is_empty() || coords.len() != z.params.len() {
                return None;
            }
            for (coord, param) in coords.iter().zip(z.params.iter()) {
                sigma.push((coord.to_string(), param.name.clone()));
            }
            ret_coords = coords.iter().map(|c| quote! { #c }).collect();
        }
    }

    Some(CtorView {
        generics,
        coords,
        ret_coords,
        ret_indices,
        sigma,
        fields,
    })
}

/// Split a `::`-separated leading identifier path at the start of `toks`,
/// returning its segments and the index just past the path.
pub fn leading_path(toks: &[TokenTree]) -> Option<(Vec<Ident>, usize)> {
    let TokenTree::Ident(first) = toks.first()? else {
        return None;
    };
    let mut segs = vec![first.clone()];
    let mut idx = 1usize;
    loop {
        let sep = matches!(toks.get(idx), Some(TokenTree::Punct(p)) if p.as_char() == ':')
            && matches!(toks.get(idx + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':');
        if !sep {
            break;
        }
        let TokenTree::Ident(next) = toks.get(idx + 2)? else {
            return None;
        };
        segs.push(next.clone());
        idx += 3;
    }
    Some((segs, idx))
}

/// Index just past the `<...>` group opening at `toks[open]` (which must be
/// `<`), or `None` when the angle brackets are unbalanced.
pub fn angle_end(toks: &[TokenTree], open: usize) -> Option<usize> {
    if !matches!(toks.get(open), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let mut depth = 1usize;
    let mut j = open + 1;
    while j < toks.len() && depth > 0 {
        match &toks[j] {
            TokenTree::Punct(p) if p.as_char() == '<' => depth += 1,
            TokenTree::Punct(p) if p.as_char() == '>' => depth -= 1,
            _ => {}
        }
        j += 1;
    }
    (depth == 0).then_some(j)
}

/// An inline struct literal `Path::AsTrait [<TArgs>]? { items }` recognized
/// inside an expression token stream.
pub struct InlineStructLit {
    /// Span of the leading domain path identifier.
    pub span: Span,
    /// Domain path segments preceding `AsTrait`.
    pub dom: Vec<Ident>,
    /// Type arguments, in order.
    pub targs: Vec<TokenStream>,
    /// Inner tokens of the literal's brace group.
    pub items: TokenStream,
    /// Token index just past the literal.
    pub end: usize,
}

/// Recognize an inline struct literal `Path::AsTrait [<TArgs>]? { items }`
/// starting at `toks[i]`, without consuming anything.
pub fn recognize_inline_struct_lit(toks: &[TokenTree], i: usize) -> Option<InlineStructLit> {
    let (mut segs, mut idx) = leading_path(&toks[i..])?;
    let last = segs.last()?.to_string();
    if last != names::AS_TRAIT || segs.len() < 2 {
        return None;
    }
    let span = segs[0].span();
    segs.pop();
    let mut targs = Vec::new();
    if matches!(toks.get(i + idx), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        let end = angle_end(&toks[i..], idx)?;
        let inner: TokenStream = toks[i + idx + 1..i + end - 1].iter().cloned().collect();
        targs = split_commas(&inner);
        idx = end;
    }
    let TokenTree::Group(g) = toks.get(i + idx)? else {
        return None;
    };
    if g.delimiter() != Delimiter::Brace {
        return None;
    }
    Some(InlineStructLit {
        span,
        dom: segs,
        targs,
        items: g.stream(),
        end: i + idx + 1,
    })
}
