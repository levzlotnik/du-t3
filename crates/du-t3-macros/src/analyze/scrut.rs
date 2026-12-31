//! Scrutinee types: parsing `Domain::Value<Params..., Idx [: Bound] = Value>`,
//! inferring the type of an unannotated `match`, and mapping match-arm field
//! bounds to both `Matcher` GAT bounds and `Arm*` impl bounds.

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::bounds::{
    BoundMode, canonical_field_bound, has_of_type_conjunct, has_value_conjunct,
    index_uses_def_eq, parse_of_type, parse_value_bound, strip_capture_atbs, strip_value_atbs,
    translate_bound,
};
use crate::analyze::rewrite::value_to_astype;
use crate::convention::names;
use crate::diagnostics::Error;
use crate::ir::DomainIndexTable;
use crate::syntax::{Arg, Match};
use crate::tokens::{
    app, first_span, path_ts, same_tokens, single_ident, split_domain_suffix, split_top_level,
};

/// One associated-type index binding inside `Dom::Value<Params..., Idx [: Bound] = Value>`.
#[derive(Clone)]
pub struct ScrutAtb {
    /// The index associated-type name (e.g. `N`, `Rows`, `Cols`).
    pub name: Ident,
    /// Optional explicit index trait bound (`: TNat::Value`) written in a
    /// `match` scrutinee type.
    pub bound: Option<TokenStream>,
    /// The bound index expression (`TNat::Zero`, `V1::N`, `K`, etc.).
    pub value: TokenStream,
    /// Whether the binding was written in the `Idx := Val` form (optionally
    /// with an explicit `: Bound`).
    pub is_defeq: bool,
}

/// Parsed view of `Dom::Value<Params..., Idx [: Bound] = Value, ...>`.
#[derive(Clone)]
pub struct ScrutType {
    /// Domain path segments preceding `Value`.
    pub dom: Vec<Ident>,
    /// Positional domain parameter arguments (lifetimes and type/domain params).
    pub params: Vec<TokenStream>,
    /// Associated-type index bindings (`Idx [: Bound] = Value`).
    pub atbs: Vec<ScrutAtb>,
}

/// A scrutinee type resolved for lowering: its surface tokens together with
/// its parsed view.
pub struct ResolvedScrut {
    /// The resolved scrutinee type tokens.
    pub ty: TokenStream,
    /// The parsed `Dom::Value<...>` view.
    pub parsed: ScrutType,
}

/// Render a `ScrutType` as `Dom::Value<Params...>` with all index bindings stripped.
pub fn scrut_value_no_atbs(st: &ScrutType) -> TokenStream {
    let dom = path_ts(&st.dom);
    app(quote! { #dom::Value }, &st.params)
}

/// Render a `ScrutType` as valid Rust `Dom::Expr<Params..., __NF: Dom::Value<..., Idx: IsDefEq<Value>>>`
/// (or `Idx = Value` for non-`Normalizes` indices) with any `: Bound` annotations stripped.
pub fn strip_scrut_atb_bounds(st: &ScrutType, table: Option<&DomainIndexTable>) -> TokenStream {
    let dom = path_ts(&st.dom);
    let vp = crate::analyze::bounds::ValuePath {
        dom_path: dom.clone(),
        dom_segs: st.dom.clone(),
        positional: st.params.clone(),
        indices: st
            .atbs
            .iter()
            .map(|a| crate::analyze::bounds::IndexArg {
                name: a.name.clone(),
                explicit_bound: a.bound.clone(),
                value: a.value.clone(),
                is_defeq: a.is_defeq,
            })
            .collect(),
        last: names::DOMAIN_EXPR.to_string(),
    };
    crate::analyze::bounds::render_value_path(&vp, names::DOMAIN_EXPR, table)
}

/// Render a `ScrutType` as `Dom::Value<Params..., Idx: IsDefEq<Value>, ...>`
/// (or `Idx = Value` for non-`Normalizes` indices).
pub fn scrut_canonical_bound(st: &ScrutType, table: Option<&DomainIndexTable>) -> TokenStream {
    let dom = path_ts(&st.dom);
    let vp = crate::analyze::bounds::ValuePath {
        dom_path: dom.clone(),
        dom_segs: st.dom.clone(),
        positional: st.params.clone(),
        indices: st
            .atbs
            .iter()
            .map(|a| crate::analyze::bounds::IndexArg {
                name: a.name.clone(),
                explicit_bound: a.bound.clone(),
                value: a.value.clone(),
                is_defeq: a.is_defeq,
            })
            .collect(),
        last: names::VALUE.to_string(),
    };
    let mut args: Vec<TokenStream> = st.params.clone();
    for (a, ia) in st.atbs.iter().zip(vp.indices.iter()) {
        let n = &a.name;
        let v = &a.value;
        if index_uses_def_eq(&vp, ia, table) {
            args.push(quote! { #n: IsDefEq<#v> });
        } else {
            args.push(quote! { #n = #v });
        }
    }
    app(quote! { #dom::Value }, &args)
}

/// Render a `ScrutType`'s base eliminator `Dom::Elim<Params...>` without index ATBs.
pub fn scrut_elim_no_atbs(st: &ScrutType) -> TokenStream {
    let dom = path_ts(&st.dom);
    app(quote! { #dom::Elim }, &st.params)
}

/// Render a `ScrutType`'s base intro trait `Dom::Intro<Params...>` without index ATBs.
pub fn scrut_intro_no_atbs(st: &ScrutType) -> TokenStream {
    let dom = path_ts(&st.dom);
    app(quote! { #dom::Intro }, &st.params)
}

/// Extract the qualifying trait path for projecting associated items of a
/// parameter with `bound`: for a DTT value bound `Dom::Value<Params..., ...>`,
/// projects through `Dom::Intro<Params...>` (which declares ATB indices on
/// `zenum`s); falls back to the first non-`Type`/`OfType` conjunct otherwise.
pub fn qual_trait_of_bound(bound: &TokenStream) -> Option<TokenStream> {
    if bound.is_empty() {
        return None;
    }
    if let Some(c) = value_conjunct(bound) {
        if let Some(st) = split_scrut_type(&c) {
            return Some(scrut_intro_no_atbs(&st));
        }
        return Some(strip_value_atbs(&c));
    }
    if single_ident(bound).is_some_and(|id| id == names::TYPE) {
        return None;
    }
    if parse_of_type(bound).is_some() {
        return None;
    }
    split_top_level(bound, '+').into_iter().next()
}

/// Split a scrutinee type `Path::Value<Params..., Idx [: Bound] = Value, ...>`
/// into its domain path segments, positional params, and ATB index bindings.
pub fn split_scrut_type(ty: &TokenStream) -> Option<ScrutType> {
    let vp = parse_value_bound(ty)?;
    Some(ScrutType {
        dom: vp.dom_segs,
        params: vp.positional,
        atbs: vp
            .indices
            .into_iter()
            .map(|i| ScrutAtb {
                name: i.name,
                bound: i.explicit_bound,
                value: i.value,
                is_defeq: i.is_defeq,
            })
            .collect(),
    })
}

/// Whether a bound refers to the inductive domain `dom` itself (for IH emission).
pub fn is_self_value(bound: &TokenStream, dom: &str) -> bool {
    split_top_level(bound, '+').iter().any(|c| {
        parse_value_bound(c).is_some_and(|vp| vp.dom_segs.last().is_some_and(|s| s == dom))
    })
}

/// Whether a bound contains an `Interface` segment (record witness parameter).
pub fn has_interface(bound: &TokenStream) -> bool {
    bound
        .clone()
        .into_iter()
        .any(|t| matches!(t, TokenTree::Ident(i) if i == names::INTERFACE))
}

/// Whether a field bound refers recursively to the same domain and positional
/// parameters as `scrut` (ignoring index ATBs on either side).
pub fn is_recursive_arm_field(field_bound: &TokenStream, scrut: &ScrutType) -> bool {
    let Some(fb) = split_scrut_type(field_bound) else {
        return false;
    };
    if fb.dom.len() != scrut.dom.len()
        || !fb.dom.iter().zip(scrut.dom.iter()).all(|(a, b)| a == b)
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

/// The `Dom::Value<...>` conjunct of a bound (which may be a `+` conjunction).
pub fn value_conjunct(bound: &TokenStream) -> Option<TokenStream> {
    if split_scrut_type(bound).is_some() {
        return Some(bound.clone());
    }
    split_top_level(bound, '+')
        .into_iter()
        .find(|c| split_scrut_type(c).is_some())
}

/// Compute `(matcher_bound, arm_bound)` for one match-arm field:
/// - `matcher_bound` is restated on `impl Dom::Matcher` (ambient-capture ATBs
///   stripped; legitimate `OfType<T>` narrowings mapped back to `OfType<T>`;
///   real DTT value fields canonicalized via `BoundMode::Canonical`).
/// - `arm_bound` rides on `Arm*`'s `Input` / `NormalForm` / `ArmCheck` impls
///   (preserving user ATB refinements; keeping `Value` rather than `Canonical`
///   for narrowed `OfType<T>` fields because polymorphic containers do not
///   force `Eval` on `OfType<T>` payloads).
pub fn arm_field_bounds(
    fname: &Ident,
    bound: &TokenStream,
    scrut: &ScrutType,
    capture_names: &[String],
    table: Option<&DomainIndexTable>,
) -> (TokenStream, TokenStream) {
    if has_interface(bound) {
        let v = translate_bound(bound, BoundMode::RawValue, table);
        return (v.clone(), v);
    }
    if is_recursive_arm_field(bound, scrut) {
        let stripped = strip_capture_atbs(bound, capture_names);
        return (
            translate_bound(&stripped, BoundMode::Canonical, table),
            translate_bound(bound, BoundMode::Canonical, table),
        );
    }
    if !has_value_conjunct(bound) && has_of_type_conjunct(bound) {
        let t = canonical_field_bound(fname, bound, table);
        return (t.clone(), t);
    }
    if let Some(conj) = value_conjunct(bound) {
        let as_t = value_to_astype(&conj);
        let narrows_scrutinee = scrut.params.iter().any(|p| same_tokens(p, &as_t))
            || scrut.atbs.iter().any(|a| same_tokens(&a.value, &as_t));
        if narrows_scrutinee {
            return (
                quote! { OfType<#as_t> + HasEval<__NF = #fname> },
                translate_bound(bound, BoundMode::Canonical, table),
            );
        }
        let stripped = strip_capture_atbs(bound, capture_names);
        return (
            translate_bound(&stripped, BoundMode::Canonical, table),
            translate_bound(bound, BoundMode::Canonical, table),
        );
    }
    let v = translate_bound(bound, BoundMode::RawValue, table);
    (v.clone(), v)
}

/// Resolve the scrutinee type of a `match`: the explicit `as ...` type, the
/// `{Dom}::Value` inferred from a `{literal}_{Dom}` literal scrutinee, or the
/// ambient bound of a bare scrutinee variable when `as ...` is omitted.
pub fn resolve_match_ty(
    m: &Match,
    ambient: &[(Ident, TokenStream)],
) -> Result<TokenStream, Error> {
    if let Some(ty) = &m.ty {
        return Ok(ty.clone());
    }
    {
        let mut iter = m.scrut.clone().into_iter();
        if let (Some(TokenTree::Literal(lit)), None) = (iter.next(), iter.next()) {
            let s = lit.to_string();
            if let Some((_, dom)) = split_domain_suffix(&s) {
                let dom_ident = Ident::new(dom, lit.span());
                return Ok(quote! { #dom_ident::Value });
            }
        }
    }
    let Some(id) = single_ident(&m.scrut) else {
        return Err(Error::new(
            first_span(&m.scrut).unwrap_or(m.span),
            "du_t3::program!: `match` on an expression requires an explicit scrutinee type: write `match <expr> as Dom::Value<...>`",
        ));
    };
    let Some((_, bound)) = ambient.iter().find(|(n, _)| n == &id) else {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer the scrutinee type of `{id}` (it is not an in-scope variable); write `match {id} as Dom::Value<...>`"
            ),
        ));
    };
    if bound.is_empty() {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer match scrutinee type for unbounded variable `{id}`; write `match {id} as Dom::Value<...>`"
            ),
        ));
    }
    match value_conjunct(bound) {
        Some(ty) => Ok(ty),
        None => Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer the scrutinee type of `{id}` from its bound `{bound}`, which is not `Domain::Value<...>`; write `match {id} as Dom::Value<...>`"
            ),
        )),
    }
}

/// Reject a bare uppercase identifier in a constructor pattern when it is not
/// an ambient parameter in scope, catching omitted `Name: Bound` binders with a
/// single clear spanned error instead of leaking downstream `E0425`s.
fn validate_arm_binders(m: &Match, ambient: &[(Ident, TokenStream)]) -> Result<(), Error> {
    for arm in &m.arms {
        for arg in &arm.args {
            let Arg::Bare { tokens } = arg else {
                continue;
            };
            let mut toks = tokens.clone().into_iter();
            let (Some(TokenTree::Ident(id)), None) = (toks.next(), toks.next()) else {
                continue;
            };
            let name = id.to_string();
            let uppercase = name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase());
            let ambient_param = ambient.iter().any(|(n, _)| *n == id) || name == "Self";
            if uppercase && !ambient_param {
                return Err(Error::new(
                    id.span(),
                    format!(
                        "du_t3::program!: match arm field binder `{name}` requires an explicit bound: write `{name}: Dom::Value`"
                    ),
                ));
            }
        }
    }
    Ok(())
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
            "du_t3::program!: scrutinee type must be `Domain::Value<...>`",
        )
    })?;
    validate_arm_binders(m, ambient)?;
    Ok(ResolvedScrut { ty, parsed })
}
