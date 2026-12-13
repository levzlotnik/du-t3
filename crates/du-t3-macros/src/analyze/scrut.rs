//! Scrutinee types: parsing `Domain::AsTrait<Params..., Idx [: Bound] = Value>`,
//! inferring the type of an unannotated `match`, and mapping a match-arm field
//! bound to the bound an exhaustiveness witness restates.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::rewrite::astrait_to_astype;
use crate::convention::names;
use crate::diagnostics::Error;
use crate::syntax::Match;
use crate::tokens::{
    app, first_span, path_ts, same_tokens, single_ident, split_commas, split_top_level,
};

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

/// A scrutinee type resolved for lowering: its surface tokens together with
/// its parsed view, so a caller parses it once.
pub struct ResolvedScrut {
    /// The resolved scrutinee type tokens.
    pub ty: TokenStream,
    /// The parsed `Dom::AsTrait<...>` view.
    pub parsed: ScrutType,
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

/// Strip associated-type bindings (`Idx = Value`) whose `Value` mentions any
/// identifier in `capture_names` from every `AsTrait<...>` occurrence in
/// `bound`, preserving positional parameters, lifetimes, concrete/field-bound
/// ATBs (such as `T = Nat::AsType` or `In = A::Out`), and `+` conjuncts.
pub fn strip_capture_atbs(bound: &TokenStream, capture_names: &[String]) -> TokenStream {
    use proc_macro2::Group;
    if capture_names.is_empty() {
        return bound.clone();
    }
    let toks: Vec<TokenTree> = bound.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if matches!(&toks[i], TokenTree::Ident(id) if id == names::AS_TRAIT) {
            if let Some(close) = crate::tokens::angle_end(&toks, i + 1) {
                let inner: TokenStream = toks[i + 2..close - 1].to_vec().into_iter().collect();
                let kept: Vec<TokenStream> = split_commas(&inner)
                    .into_iter()
                    .filter(|frag| match parse_scrut_atb(frag) {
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

/// Strip every associated-type binding (`Idx = ...` or `Idx: Bound = ...`) from
/// every `AsTrait<...>` occurrence in `bound`, preserving positional parameters
/// and lifetimes as well as any surrounding `+` conjuncts.
pub fn strip_astrait_atbs(bound: &TokenStream) -> TokenStream {
    use proc_macro2::Group;
    let toks: Vec<TokenTree> = bound.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if matches!(&toks[i], TokenTree::Ident(id) if id == names::AS_TRAIT) {
            if let Some(close) = crate::tokens::angle_end(&toks, i + 1) {
                let inner: TokenStream = toks[i + 2..close - 1].to_vec().into_iter().collect();
                let kept: Vec<TokenStream> = split_commas(&inner)
                    .into_iter()
                    .filter(|frag| parse_scrut_atb(frag).is_none())
                    .collect();
                out.push(toks[i].clone());
                if !kept.is_empty() {
                    out.extend(quote! { <#(#kept),*> });
                }
                i = close;
                continue;
            }
        }
        match &toks[i] {
            TokenTree::Group(g) => {
                let inner = strip_astrait_atbs(&g.stream());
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

/// Extract the qualifying trait path for projecting associated items of a
/// parameter with `bound` (used to turn `Param::Assoc` into
/// `<Self::Param as QualTrait>::Assoc`): for a point-judgement bound
/// `Dom::AsTrait<Params..., ...>`, projects through `Dom::HasElim<Params...>`
/// (the trait that declares ATB indices on `zenum`s); falls back to the first
/// non-`Type`/`TypeCheck` conjunct otherwise.
pub fn qual_trait_of_bound(bound: &TokenStream) -> Option<TokenStream> {
    if bound.is_empty() {
        return None;
    }
    if let Some(c) = astrait_conjunct(bound) {
        if let Some(st) = split_scrut_type(&c) {
            return Some(scrut_has_elim_no_atbs(&st));
        }
        return Some(strip_astrait_atbs(&c));
    }
    if single_ident(bound).is_some_and(|id| id == names::TYPE) {
        return None;
    }
    if find_typecheck_arg(bound).is_some() {
        return None;
    }
    split_top_level(bound, '+').into_iter().next()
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

/// Whether a field bound refers recursively to the same domain and positional
/// parameters as `scrut` (ignoring index ATBs on either side).
pub fn is_recursive_arm_field(field_bound: &TokenStream, scrut: &ScrutType) -> bool {
    let Some(fb) = split_scrut_type(field_bound) else {
        return false;
    };
    if fb.dom.len() != scrut.dom.len()
        || !fb
            .dom
            .iter()
            .zip(scrut.dom.iter())
            .all(|(a, b)| a == b)
    {
        return false;
    }
    if fb.params.len() != scrut.params.len() {
        return false;
    }
    fb.params
        .iter()
        .zip(scrut.params.iter())
        .all(|(a, b)| same_tokens(a, b))
}

/// The `Dom::AsTrait<...>` conjunct of a bound, which may be a top-level `+`
/// conjunction (`Dom::AsTrait<...> + ExtraBound`); `None` when no conjunct is
/// a point judgement. ATB-bound `Type` indices are recognized too, since the
/// point judgement lives in the conjunct's ATB values.
pub fn astrait_conjunct(bound: &TokenStream) -> Option<TokenStream> {
    if split_scrut_type(bound).is_some() {
        return Some(bound.clone());
    }
    split_top_level(bound, '+')
        .into_iter()
        .find(|c| split_scrut_type(c).is_some())
}

/// The bound an exhaustiveness witness restates for one arm field: the
/// domain's `Matcher` GAT bound, with a legitimate narrowing mapped back to
/// its checking form and ambient-capture index ATBs stripped (since `Matcher`
/// GAT impl bounds must not reference enclosing captures absent from the
/// domain's `Matcher` trait; the arm's `Input`/`Eval`/`ArmCheck` impls retain
/// the user's full ATB-refined bound).
pub fn arm_field_bound(
    bound: &TokenStream,
    scrut: &ScrutType,
    capture_names: &[String],
) -> TokenStream {
    if has_interface(bound) {
        return bound.clone();
    }
    if is_recursive_arm_field(bound, scrut) {
        return strip_capture_atbs(bound, capture_names);
    }
    if let Some(tc) = find_typecheck_arg(bound) {
        return quote! { TypeCheck<#tc> };
    }
    if let Some(conj) = astrait_conjunct(bound) {
        let as_t = astrait_to_astype(&conj);
        let narrows_scrutinee = scrut
            .params
            .iter()
            .any(|p| same_tokens(p, &as_t))
            || scrut
                .atbs
                .iter()
                .any(|a| same_tokens(&a.value, &as_t));
        if narrows_scrutinee {
            return quote! { TypeCheck<#as_t> };
        }
        return strip_capture_atbs(bound, capture_names);
    }
    bound.clone()
}

/// Resolve the scrutinee type of a `match`: the explicit `as ...` type, or
/// the ambient bound of a bare scrutinee variable when `as ...` is omitted.
/// A compound ambient bound (`Self: Dom::AsTrait<...> + ExtraBound`) resolves
/// to its `Dom::AsTrait<...>` conjunct.
pub fn resolve_match_ty(
    m: &Match,
    ambient: &[(Ident, TokenStream)],
) -> Result<TokenStream, Error> {
    if let Some(ty) = &m.ty {
        return Ok(ty.clone());
    }
    let Some(id) = single_ident(&m.scrut) else {
        return Err(Error::new(
            first_span(&m.scrut).unwrap_or(m.span),
            "du_t3::program!: `match` on an expression requires an explicit scrutinee type: write `match <expr> as Dom::AsTrait<...>`",
        ));
    };
    let Some((_, bound)) = ambient.iter().find(|(n, _)| n == &id) else {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer the scrutinee type of `{id}` (it is not an in-scope variable); write `match {id} as Dom::AsTrait<...>`"
            ),
        ));
    };
    if bound.is_empty() {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer match scrutinee type for unbounded variable `{id}`; write `match {id} as Dom::AsTrait<...>`"
            ),
        ));
    }
    match astrait_conjunct(bound) {
        Some(ty) => Ok(ty),
        None => Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer the scrutinee type of `{id}` from its bound `{}`, which is not `Domain::AsTrait<...>`; write `match {id} as Dom::AsTrait<...>`",
                bound.to_string()
            ),
        )),
    }
}

/// Resolve a match's scrutinee type and parse it once into its `ScrutType`.
pub fn resolve_scrut(
    m: &Match,
    ambient: &[(Ident, TokenStream)],
) -> Result<ResolvedScrut, Error> {
    let ty = resolve_match_ty(m, ambient)?;
    let parsed = split_scrut_type(&ty).ok_or_else(|| {
        Error::new(
            m.span,
            "du_t3::program!: scrutinee type must be `Domain::AsTrait<...>`",
        )
    })?;
    Ok(ResolvedScrut { ty, parsed })
}
