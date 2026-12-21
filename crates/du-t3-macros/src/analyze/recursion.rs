//! Structural recursion analysis and Recursor-First rewriting for `zfn`s.
//!
//! Classifies every top-level parameter-`match` `zfn` into one of four
//! strategies:
//! - `RecStrategy::None`: zero recursive self-calls (plain `Dom::Elim::Rec`).
//! - `RecStrategy::PureIh`: Case 1 — all recursive self-calls are 1-step
//!   structural descents with fixed non-scrutinee arguments (rewrites directly
//!   to `Eval<IH_<field>>`; zero self-calls in expanded output).
//! - `RecStrategy::BelowBRec`: Case 2 — all recursive self-calls are structural
//!   descents with fixed non-scrutinee arguments reaching depth `>= 2` (lowers
//!   outer `match` through `Dom::below::BRecOn` and rewrites every self-call to
//!   a `Dtt::BelowPairProj` projection; zero self-calls in expanded output).
//! - `RecStrategy::PiMotive`: Case 3 — 1-step structural recursion with changing
//!   extra arguments (synthesizes `_pi_motive` + `OuterMatcher`, rewriting every
//!   self-call to `__fn::_pi_motive::App<...>`; zero self-calls in expanded output).

use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};
use quote::quote;

use crate::analyze::{
    BoundMode, Oblig, ScrutType, dedup_obligs, dtt_bound_path, has_interface, index_wf_pred,
    is_recursive_arm_field, split_pat_args, split_scrut_type, subst_param_with_indices,
    translate_where_pred,
};
use crate::convention::names as abi;
use crate::ir::{DomainIndexTable, MatchKind, RetKind};
use crate::lower::SelfCallInfo;
use crate::syntax::{Body, LitItem, Match};
use crate::tokens::{
    GroupMode, Step, angle_end, app, leading_path, path_ts, rewrite_groups, same_tokens,
    single_ident, split_commas,
};

/// Lowering strategy chosen for a top-level `zfn`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RecStrategy {
    /// Zero recursive self-calls.
    None,
    /// Case 1: 1-step structural recursion via pure `IH_<field>`.
    PureIh,
    /// Case 2: multi-step (`k >= 2`) or non-structural recursion via `Dom::below::BRecOn`.
    BelowBRec,
    /// Case 3: 1-step structural recursion with changing extra arguments via a
    /// synthesized Pi-valued motive (`_pi_motive`, zero self-calls).
    PiMotive,
}

/// One pattern-bound recursive sub-term currently in scope during lowering.
#[derive(Clone)]
pub(crate) struct DescentEntry {
    /// Variable name in surface scope (`K`, `Tail`, `T2`, `LL`, `LR`, ...).
    pub var: Ident,
    /// Outer arm parameter holding its inductive hypothesis (`IH_<f>`) or
    /// below-table (`B_<f>`).
    pub root_param: Ident,
    /// Sequence of `(rec_idx, rec_count)` sibling steps in the Lean-style
    /// right-associated `Dtt::BelowPair` tree (depth-1 entry has 1 step).
    pub steps: Vec<(usize, usize)>,
    /// Whether `var` has been destructured by a nested `match` (so `var` is no
    /// longer an in-scope generic parameter of the inner arm and must project
    /// from `__Below` rather than keeping `Fn<var>` verbatim).
    pub destructured: bool,
}

/// Active structural-recursion context threaded through `LowerCtx`.
#[derive(Clone)]
pub(crate) struct RecContext {
    /// Chosen strategy for the enclosing top-level `zfn`.
    pub strategy: RecStrategy,
    /// 0-based index of the outer scrutinee parameter in `self_call.params`.
    pub scrut_pos: usize,
    /// Domain module path of the outer scrutinee (`TNat`, `TList`, `Tree`, ...).
    pub dom_path: TokenStream,
    /// Short domain name (`TNat`, `TList`, `Tree`, ...).
    pub dom_short: String,
    /// Positional domain arguments of the outer scrutinee (`[T]`, `[Nat::AsType]`, ...).
    pub dom_params: Vec<TokenStream>,
    /// Index names of the outer scrutinee domain (empty for non-indexed domains).
    pub scrut_indices: Vec<Ident>,
    /// When `Some(ret_as_type)`, `Eval<MatchAsType> == ret_as_type`, so
    /// `PureIh` / `BelowBRec` pass raw `IH` / `BelowPairProj::Fst` without
    /// inner `Eval` or separate `NormalForm` obligations.
    pub raw_ih_type: Option<TokenStream>,
    /// Enclosing top-level match kind (`Small`, `SmallBelow`, `Large`, or `LargeBelow`).
    pub match_kind: MatchKind,
    /// Active structural descent bindings in the current arm scope.
    pub entries: Vec<DescentEntry>,
    /// For `RecStrategy::PiMotive`: fixed outer parameter names passed to `_pi_motive::App`.
    pub pi_fixed_args: Vec<TokenStream>,
    /// For `RecStrategy::PiMotive`: 0-based positions of changing outer parameters in `self_call.params`.
    pub pi_changing_pos: Vec<usize>,
}

impl RecContext {
    /// Default context for non-match `zfn`s (`RecStrategy::None`).
    pub fn none() -> Self {
        Self {
            strategy: RecStrategy::None,
            scrut_pos: 0,
            dom_path: TokenStream::new(),
            dom_short: String::new(),
            dom_params: Vec::new(),
            scrut_indices: Vec::new(),
            raw_ih_type: None,
            match_kind: MatchKind::Small,
            entries: Vec::new(),
            pi_fixed_args: Vec::new(),
            pi_changing_pos: Vec::new(),
        }
    }

    /// Whether the active strategy rewrites structural self-calls to `IH` (on
    /// `Large`), `Below`, or `_pi_motive::App`.
    ///
    /// Note: on `MatchKind::Small` `PureIh`, structural 1-step recursion keeps
    /// `Fn__CanCall<Child, ...>` evaluation (matching `SmallBelow`) so 1-step
    /// symbolic index reduction (`Add<Succ<K>, M> ↦ Succ<Add<K, M>>`) succeeds
    /// for generic `K` under `ParamEnv` `Dtt::Evaluator: Add__CanCall<K, M>`.
    pub fn is_recursor_first(&self) -> bool {
        match self.strategy {
            RecStrategy::BelowBRec | RecStrategy::PiMotive => true,
            RecStrategy::PureIh => self.match_kind == MatchKind::Large,
            RecStrategy::None => false,
        }
    }
}

/// Index of the `{ ... }` body group of a runtime `fn name ... { ... }` item.
fn fn_item_end(toks: &[TokenTree], i: usize) -> Option<usize> {
    if !matches!(&toks[i], TokenTree::Ident(id) if id == "fn")
        || !matches!(toks.get(i + 1), Some(TokenTree::Ident(_)))
    {
        return None;
    }
    toks[i + 2..]
        .iter()
        .position(|t| matches!(t, TokenTree::Group(g) if g.delimiter() == Delimiter::Brace))
        .map(|offset| i + 2 + offset)
}

/// Match a self-call at `toks[i..]` and return `(end_idx, all_args, type_args)`.
fn match_self_call<'a>(
    toks: &[TokenTree],
    i: usize,
    sc: &SelfCallInfo,
) -> Option<(usize, Vec<TokenStream>, Vec<TokenStream>)> {
    let prev_cc = i >= 2
        && matches!(&toks[i - 2], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[i - 1], TokenTree::Punct(p) if p.as_char() == ':');
    if prev_cc {
        return None;
    }
    let (segs, consumed) = leading_path(&toks[i..])?;
    if segs.last()? != &sc.name {
        return None;
    }
    let accepted = match segs.len() {
        1 => true,
        2 => sc.dom.as_ref().is_some_and(|d| segs[0] == *d) || segs[0] == "super",
        _ => false,
    };
    if !accepted {
        return None;
    }
    let idx = i + consumed;
    if !matches!(toks.get(idx), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return None;
    }
    let end = angle_end(toks, idx)?;
    let inner: TokenStream = toks[idx + 1..end - 1].iter().cloned().collect();
    let all_args = split_commas(&inner);
    let type_args = if all_args.len() == sc.lifetimes_count + sc.params.len() {
        all_args[sc.lifetimes_count..].to_vec()
    } else if all_args.len() == sc.params.len() {
        all_args.clone()
    } else {
        return None;
    };
    Some((end, all_args, type_args))
}

/// Check whether a self-call's non-scrutinee arguments are all identically fixed
/// to the enclosing `zfn`'s own parameters and its scrutinee argument is a bare
/// identifier.
fn fixed_args_scrut_var(
    type_args: &[TokenStream],
    sc: &SelfCallInfo,
    scrut_pos: usize,
) -> Option<Ident> {
    if type_args.len() != sc.params.len() {
        return None;
    }
    for (j, (arg, (pname, _))) in type_args.iter().zip(sc.params.iter()).enumerate() {
        if j == scrut_pos {
            continue;
        }
        let id = single_ident(arg)?;
        if id != *pname {
            return None;
        }
    }
    single_ident(&type_args[scrut_pos])
}

/// Whether two `ScrutType`s refer to the same domain and positional arguments.
pub(crate) fn same_scrut_domain(a: &ScrutType, dom_short: &str, dom_params: &[TokenStream]) -> bool {
    let a_short = a.dom.last().map(|i| i.to_string()).unwrap_or_default();
    if a_short != dom_short || a.params.len() != dom_params.len() {
        return false;
    }
    a.params
        .iter()
        .zip(dom_params.iter())
        .all(|(x, y)| same_tokens(x, y))
}

/// Classify a top-level parameter `match` `zfn` into `None`, `PureIh`,
/// `BelowBRec`, or `Direct`.
pub(crate) fn classify_top_match(
    m: &Match,
    st: &ScrutType,
    sc: &SelfCallInfo,
    scrut_pos: usize,
) -> RecStrategy {
    if matches!(sc.ret.kind, RetKind::Other) {
        return RecStrategy::None;
    }
    let dom_short = st.dom.last().map(|i| i.to_string()).unwrap_or_default();
    let mut saw_call = false;
    let mut max_depth = 0usize;
    let mut has_non_structural = false;
    let mut has_changing_args = false;

    for arm in &m.arms {
        let (_, typed) = split_pat_args(&arm.args);
        let mut entries: Vec<(Ident, usize)> = Vec::new();
        for (n, b) in &typed {
            if !has_interface(b) && is_recursive_arm_field(b, st) {
                entries.push((n.clone(), 1));
            }
        }
        scan_body_rec(
            &arm.body,
            st,
            &dom_short,
            sc,
            scrut_pos,
            &entries,
            &mut saw_call,
            &mut max_depth,
            &mut has_non_structural,
            &mut has_changing_args,
        );
    }

    if !saw_call {
        RecStrategy::None
    } else if has_non_structural {
        RecStrategy::BelowBRec
    } else if has_changing_args && max_depth == 1 {
        RecStrategy::PiMotive
    } else if has_changing_args {
        RecStrategy::BelowBRec
    } else if max_depth == 1 {
        RecStrategy::PureIh
    } else {
        RecStrategy::BelowBRec
    }
}

/// Partition non-scrutinee outer parameters of a `RecStrategy::PiMotive` `zfn`
/// into `(fixed_positions, changing_positions)`.
///
/// A parameter is `changing` if any recursive self-call passes an argument other
/// than the parameter itself, OR if its bound mentions the scrutinee or another
/// changing parameter.
pub(crate) fn classify_pi_motive_params(
    m: &Match,
    sc: &SelfCallInfo,
    scrut_pos: usize,
) -> (Vec<usize>, Vec<usize>) {
    let n = sc.params.len();
    let mut is_changing = vec![false; n];
    let mut scan = TokenStream::new();
    for arm in &m.arms {
        scan.extend(crate::analyze::scan_body(&arm.body));
    }
    let mut visit = |toks: &[TokenTree], i: usize| -> Option<Step> {
        if let Some(last) = fn_item_end(toks, i) {
            return Some(Step::verbatim(last - i + 1, toks[i..=last].to_vec()));
        }
        let (end, _all, type_args) = match_self_call(toks, i, sc)?;
        for (j, (pname, _)) in sc.params.iter().enumerate() {
            if j == scrut_pos {
                continue;
            }
            if let Some(arg) = type_args.get(j) {
                if !same_tokens(arg, &quote! { #pname }) {
                    is_changing[j] = true;
                }
            }
        }
        Some(Step::verbatim(end - i, toks[i..end].to_vec()))
    };
    let _ = rewrite_groups(&scan, GroupMode::All, &mut visit);

    let scrut_name = sc.params[scrut_pos].0.to_string();
    loop {
        let mut changed = false;
        for j in 0..n {
            if j == scrut_pos || is_changing[j] {
                continue;
            }
            let b = &sc.params[j].1;
            if crate::analyze::token_occurs(&scrut_name, b) {
                is_changing[j] = true;
                changed = true;
                continue;
            }
            for k in 0..n {
                if is_changing[k] && crate::analyze::token_occurs(&sc.params[k].0.to_string(), b) {
                    is_changing[j] = true;
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut fixed = Vec::new();
    let mut changing = Vec::new();
    for j in 0..n {
        if j == scrut_pos {
            continue;
        }
        if is_changing[j] {
            changing.push(j);
        } else {
            fixed.push(j);
        }
    }
    (fixed, changing)
}

/// Scan a token stream for self-calls during classification.
#[allow(clippy::too_many_arguments)]
fn scan_ts_rec(
    ts: &TokenStream,
    sc: &SelfCallInfo,
    scrut_pos: usize,
    entries: &[(Ident, usize)],
    saw_call: &mut bool,
    max_depth: &mut usize,
    has_non_structural: &mut bool,
    has_changing_args: &mut bool,
) {
    let mut visit = |toks: &[TokenTree], i: usize| -> Option<Step> {
        if let Some(last) = fn_item_end(toks, i) {
            return Some(Step::verbatim(last - i + 1, toks[i..=last].to_vec()));
        }
        let (end, _all, type_args) = match_self_call(toks, i, sc)?;
        *saw_call = true;
        if let Some(var) = fixed_args_scrut_var(&type_args, sc, scrut_pos) {
            if let Some((_, depth)) = entries.iter().find(|(v, _)| *v == var) {
                *max_depth = (*max_depth).max(*depth);
                return Some(Step::verbatim(end - i, toks[i..end].to_vec()));
            }
        }
        let subterm_depth = type_args
            .get(scrut_pos)
            .and_then(single_ident)
            .and_then(|v| entries.iter().find(|(e, _)| *e == v).map(|(_, d)| *d));
        if let Some(depth) = subterm_depth {
            *max_depth = (*max_depth).max(depth);
            *has_changing_args = true;
        } else {
            *has_non_structural = true;
        }
        Some(Step::verbatim(end - i, toks[i..end].to_vec()))
    };
    let _ = rewrite_groups(ts, GroupMode::All, &mut visit);
}

/// Recursively scan a `Body` for self-calls while tracking structural descent depth.
#[allow(clippy::too_many_arguments)]
fn scan_body_rec(
    body: &Body,
    outer_st: &ScrutType,
    dom_short: &str,
    sc: &SelfCallInfo,
    scrut_pos: usize,
    entries: &[(Ident, usize)],
    saw_call: &mut bool,
    max_depth: &mut usize,
    has_non_structural: &mut bool,
    has_changing_args: &mut bool,
) {
    match body {
        Body::Impossible(_) => {}
        Body::Expr(ts) => {
            scan_ts_rec(
                ts,
                sc,
                scrut_pos,
                entries,
                saw_call,
                max_depth,
                has_non_structural,
                has_changing_args,
            );
        }
        Body::Match(inner) => {
            scan_ts_rec(
                &inner.scrut,
                sc,
                scrut_pos,
                entries,
                saw_call,
                max_depth,
                has_non_structural,
                has_changing_args,
            );
            let parent_depth = single_ident(&inner.scrut).and_then(|id| {
                let (_, d) = entries.iter().find(|(v, _)| *v == id)?;
                let same_dom = match &inner.ty {
                    None => true,
                    Some(ty) => split_scrut_type(ty)
                        .is_some_and(|ist| same_scrut_domain(&ist, dom_short, &outer_st.params)),
                };
                same_dom.then_some(*d)
            });
            for arm in &inner.arms {
                let (_, typed) = split_pat_args(&arm.args);
                let mut child_entries: Vec<(Ident, usize)> = entries
                    .iter()
                    .filter(|(v, _)| !typed.iter().any(|(n, _)| n == v))
                    .cloned()
                    .collect();
                if let Some(pd) = parent_depth {
                    for (n, b) in &typed {
                        if !has_interface(b) && is_recursive_arm_field(b, outer_st) {
                            child_entries.push((n.clone(), pd + 1));
                        }
                    }
                }
                scan_body_rec(
                    &arm.body,
                    outer_st,
                    dom_short,
                    sc,
                    scrut_pos,
                    &child_entries,
                    saw_call,
                    max_depth,
                    has_non_structural,
                    has_changing_args,
                );
            }
        }
        Body::Lets(lets, tail) => {
            let mut cur_entries = entries.to_vec();
            for l in lets {
                scan_ts_rec(
                    &l.rhs,
                    sc,
                    scrut_pos,
                    &cur_entries,
                    saw_call,
                    max_depth,
                    has_non_structural,
                    has_changing_args,
                );
                cur_entries.retain(|(v, _)| *v != l.name);
            }
            scan_body_rec(
                tail,
                outer_st,
                dom_short,
                sc,
                scrut_pos,
                &cur_entries,
                saw_call,
                max_depth,
                has_non_structural,
                has_changing_args,
            );
        }
        Body::StructLit(sl) => {
            for t in &sl.targs {
                scan_ts_rec(
                    t,
                    sc,
                    scrut_pos,
                    entries,
                    saw_call,
                    max_depth,
                    has_non_structural,
                    has_changing_args,
                );
            }
            for item in &sl.items {
                match item {
                    LitItem::Type { rhs, .. } | LitItem::Const { rhs, .. } => {
                        scan_ts_rec(
                            rhs,
                            sc,
                            scrut_pos,
                            entries,
                            saw_call,
                            max_depth,
                            has_non_structural,
                            has_changing_args,
                        );
                    }
                    LitItem::Fn { body, .. } => {
                        scan_ts_rec(
                            body,
                            sc,
                            scrut_pos,
                            entries,
                            saw_call,
                            max_depth,
                            has_non_structural,
                            has_changing_args,
                        );
                    }
                }
            }
        }
    }
}

/// Collect the outer `IH_<f>` / `B_<f>` root parameter identifiers needed by any
/// structural self-calls inside `scan_ts`, so `capture_closure` always captures
/// them into nested `_match_k`, `_block_k`, and `_struct_k` modules.
pub(crate) fn collect_needed_root_params(
    scan_ts: &TokenStream,
    sc: &SelfCallInfo,
    rec: &RecContext,
) -> TokenStream {
    if !rec.is_recursor_first() || rec.entries.is_empty() {
        return TokenStream::new();
    }
    let mut needed: Vec<Ident> = Vec::new();
    let mut visit = |toks: &[TokenTree], i: usize| -> Option<Step> {
        if let Some(last) = fn_item_end(toks, i) {
            return Some(Step::verbatim(last - i + 1, toks[i..=last].to_vec()));
        }
        let (end, _all, type_args) = match_self_call(toks, i, sc)?;
        let var_opt = if rec.strategy == RecStrategy::PiMotive {
            type_args.get(rec.scrut_pos).and_then(single_ident)
        } else {
            fixed_args_scrut_var(&type_args, sc, rec.scrut_pos)
        };
        if let Some(var) = var_opt {
            if let Some(entry) = rec.entries.iter().find(|e| e.var == var) {
                if !needed.contains(&entry.root_param) {
                    needed.push(entry.root_param.clone());
                }
            }
        }
        Some(Step::verbatim(end - i, toks[i..end].to_vec()))
    };
    let _ = rewrite_groups(scan_ts, GroupMode::All, &mut visit);
    let mut out = TokenStream::new();
    for id in needed {
        out.extend(quote! { #id });
    }
    out
}

/// Also include every active `root_param` referenced by a nested `match` on a
/// tracked structural descent variable (since inner arms may recurse on fields
/// derived from that variable!).
pub(crate) fn collect_needed_roots_for_match(
    m: &Match,
    sc: &SelfCallInfo,
    rec: &RecContext,
) -> TokenStream {
    if !rec.is_recursor_first() || rec.entries.is_empty() {
        return TokenStream::new();
    }
    let mut out = collect_needed_root_params(&crate::analyze::scan_body(&Body::Match(m.clone())), sc, rec);
    if let Some(scrut_id) = single_ident(&m.scrut) {
        if let Some(entry) = rec.entries.iter().find(|e| e.var == scrut_id) {
            let rp = &entry.root_param;
            out.extend(quote! { #rp });
        }
    }
    out
}

/// Qualifying `Dom::Intro<...>` trait for substituting `Param::Idx` in a self-call.
fn qual_of_param(bound: &TokenStream) -> Option<TokenStream> {
    let vp = dtt_bound_path(bound)?;
    let dp = &vp.dom_path;
    Some(app(quote! { #dp::Intro }, &vp.positional))
}

/// Substitute `SelfCallInfo`'s parameters across `ts` using concrete call arguments.
fn subst_call_args(
    ts: &TokenStream,
    params: &[(Ident, TokenStream)],
    args: &[TokenStream],
) -> TokenStream {
    let mut cur = ts.clone();
    for ((pname, pbound), arg) in params.iter().zip(args.iter()) {
        let qual = qual_of_param(pbound);
        cur = subst_param_with_indices(&cur, &pname.to_string(), arg, qual.as_ref(), &[]);
    }
    cur
}

/// Whether `ts` is a bare `Field::Idx` projection.
fn is_bare_field_proj(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    toks.len() == 4
        && matches!(&toks[0], TokenTree::Ident(_))
        && matches!(&toks[1], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[2], TokenTree::Punct(p) if p.as_char() == ':')
        && matches!(&toks[3], TokenTree::Ident(_))
}

/// Rewrite every structural self-call in `ts` into `IH_<f>` (Case 1) or
/// a `Dtt::BelowPairProj` projection (Case 2), returning `(rewritten_ts, obligs)`.
///
/// For Case 3 (`Direct`) or `None`, returns `(ts.clone(), vec![])`.
pub(crate) fn rewrite_structural_self_calls(
    ts: &TokenStream,
    sc: &SelfCallInfo,
    rec: &RecContext,
    table: &DomainIndexTable,
) -> (TokenStream, Vec<Oblig>) {
    if !rec.is_recursor_first() {
        return (ts.clone(), Vec::new());
    }
    let mut obligs: Vec<Oblig> = Vec::new();
    let mut visit = |toks: &[TokenTree], i: usize| -> Option<Step> {
        if let Some(last) = fn_item_end(toks, i) {
            return Some(Step::verbatim(last - i + 1, toks[i..=last].to_vec()));
        }
        let (end, _all, type_args) = match_self_call(toks, i, sc)?;
        if rec.strategy == RecStrategy::PiMotive {
            let var = type_args.get(rec.scrut_pos).and_then(single_ident)?;
            let entry = rec.entries.iter().find(|e| e.var == var)?;
            let root = &entry.root_param;
            let mut app_args: Vec<TokenStream> = rec.pi_fixed_args.clone();
            app_args.push(quote! { #root });
            for &pos in &rec.pi_changing_pos {
                let raw_arg = type_args
                    .get(pos)
                    .cloned()
                    .unwrap_or_else(|| quote! { Unit::Tt });
                let (rewritten_arg, arg_obs) =
                    rewrite_structural_self_calls(&raw_arg, sc, rec, table);
                obligs.extend(arg_obs);
                app_args.push(rewritten_arg);
            }
            let replacement = app(quote! { __fn::_pi_motive::App }, &app_args);
            return Some(Step::verbatim(end - i, replacement.into_iter().collect()));
        }
        let matched = fixed_args_scrut_var(&type_args, sc, rec.scrut_pos)
            .and_then(|var| rec.entries.iter().find(|e| e.var == var).map(|e| (var, e)));
        let Some((var, entry)) = matched else {
            if rec.strategy == RecStrategy::BelowBRec {
                let bad_arg = type_args
                    .get(rec.scrut_pos)
                    .cloned()
                    .unwrap_or_else(|| quote! { Unit::Tt });
                let replacement = quote! { <__Below as Dtt::BelowLookup<#bad_arg>>::Ans };
                return Some(Step::verbatim(end - i, replacement.into_iter().collect()));
            }
            return None;
        };

        let root = &entry.root_param;
        if rec.match_kind == MatchKind::Large && rec.strategy == RecStrategy::PureIh {
            let replacement = quote! { #root::__DttUnwrap };
            return Some(Step::verbatim(end - i, replacement.into_iter().collect()));
        }

        let (head_expr, leaf_pair_cur) = match rec.strategy {
            RecStrategy::PureIh => (quote! { #root }, None),
            RecStrategy::BelowBRec => {
                let mut cur = quote! { #root };
                for (step_pos, &(rec_idx, rec_count)) in entry.steps.iter().enumerate() {
                    if step_pos > 0 {
                        obligs.push(Oblig {
                            pred: quote! { #cur: Dtt::BelowPairProj },
                        });
                        cur = quote! { <#cur as Dtt::BelowPairProj>::Snd };
                    }
                    if rec_count >= 2 {
                        for _ in 0..rec_idx {
                            obligs.push(Oblig {
                                pred: quote! { #cur: Dtt::BelowPairProj },
                            });
                            cur = quote! { <#cur as Dtt::BelowPairProj>::Snd };
                        }
                        if rec_idx + 1 < rec_count {
                            obligs.push(Oblig {
                                pred: quote! { #cur: Dtt::BelowPairProj },
                            });
                            cur = quote! { <#cur as Dtt::BelowPairProj>::Fst };
                        }
                    }
                }
                (quote! { <#cur as Dtt::BelowPairProj>::Fst }, Some(cur))
            }
            _ => return None,
        };

        for wp in &sc.user_where {
            let wp_sub = subst_call_args(wp, &sc.params, &type_args);
            let wp_tr = translate_where_pred(&wp_sub, BoundMode::Verbatim, Some(table));
            obligs.push(Oblig { pred: wp_tr });
        }

        if rec.match_kind == MatchKind::SmallBelow && !entry.destructured {
            return Some(Step::verbatim(end - i, toks[i..end].to_vec()));
        }

        if rec.match_kind == MatchKind::LargeBelow {
            let dp = &rec.dom_path;
            let mut sort_args = rec.dom_params.clone();
            for iname in &rec.scrut_indices {
                sort_args.push(quote! { #var::#iname });
            }
            let sort_bump = app(quote! { #dp::elim::large::SortBump }, &sort_args);
            let mut li_args = rec.dom_params.clone();
            li_args.push(sort_bump);
            let large_infer = app(quote! { #dp::elim::large::LargeInfer }, &li_args);
            if let Some(cur) = leaf_pair_cur {
                obligs.push(Oblig {
                    pred: quote! { #cur: Dtt::BelowPairProj<Fst: #large_infer> },
                });
            }
            let replacement = quote! { <#head_expr as #large_infer>::__DttUnwrap };
            return Some(Step::verbatim(end - i, replacement.into_iter().collect()));
        }

        if let Some(raw_ty) = &rec.raw_ih_type {
            if let Some(cur) = leaf_pair_cur {
                if let RetKind::Value(info) = &sc.ret.kind {
                    let mut canon_segs = info.dom_segs.clone();
                    canon_segs.push(Ident::new(abi::CANONICAL, Span::call_site()));
                    let canon_args: Vec<TokenStream> = info
                        .positional
                        .iter()
                        .map(|p| subst_call_args(p, &sc.params, &type_args))
                        .collect();
                    let canon = app(path_ts(&canon_segs), &canon_args);
                    obligs.push(Oblig {
                        pred: quote! { #cur: HasEval<__NF: #canon> },
                    });
                    let replacement = quote! { Eval<#cur> };
                    return Some(Step::verbatim(end - i, replacement.into_iter().collect()));
                }
                obligs.push(Oblig {
                    pred: quote! { #cur: Dtt::BelowPairProj<FstTy: IsDefEq<#raw_ty>> },
                });
            }
            return Some(Step::verbatim(end - i, head_expr.into_iter().collect()));
        }

        if let Some(cur) = leaf_pair_cur {
            obligs.push(Oblig {
                pred: quote! { #cur: Dtt::BelowPairProj },
            });
        }

        match &sc.ret.kind {
            RetKind::Value(info) => {
                let mut canon_segs = info.dom_segs.clone();
                canon_segs.push(Ident::new(abi::CANONICAL, Span::call_site()));
                let mut canon_args: Vec<TokenStream> = info
                    .positional
                    .iter()
                    .map(|p| subst_call_args(p, &sc.params, &type_args))
                    .collect();
                for idx_arg in &info.indices {
                    let n = &idx_arg.name;
                    let val = subst_call_args(&idx_arg.value, &sc.params, &type_args);
                    if idx_arg.uses_def_eq {
                        canon_args.push(quote! { #n: IsDefEq<#val> });
                        if !is_bare_field_proj(&val) {
                            let eval_subj = quote! { Dtt::Evaluator };
                            let mut ext_amb = sc.params.clone();
                            let scrut_bound = sc
                                .params
                                .get(rec.scrut_pos)
                                .map(|(_, b)| b.clone())
                                .unwrap_or_default();
                            ext_amb.push((var.clone(), scrut_bound));
                            let mut ccs = Vec::new();
                            let _ = crate::analyze::cancall::lower_cancall_expr(
                                &val,
                                &eval_subj,
                                true,
                                &ext_amb,
                                sc.dom.as_ref(),
                                table,
                                &mut ccs,
                            );
                            if !ccs.is_empty() {
                                for cc in ccs {
                                    obligs.push(Oblig {
                                        pred: quote! { Dtt::Evaluator: #cc },
                                    });
                                }
                            } else {
                                let b_sub = idx_arg
                                    .bound
                                    .as_ref()
                                    .map(|b| subst_call_args(b, &sc.params, &type_args));
                                let wf = match &b_sub {
                                    Some(b) => index_wf_pred(&val, b, Some(table)),
                                    None => quote! { #val: HasEval },
                                };
                                obligs.push(Oblig { pred: wf });
                            }
                        }
                    } else {
                        canon_args.push(quote! { #n = #val });
                    }
                }
                let canon = app(path_ts(&canon_segs), &canon_args);
                obligs.push(Oblig {
                    pred: quote! { #head_expr: HasEval<__NF: #canon> },
                });
            }
            RetKind::TypeCheck(t) => {
                let t_sub = subst_call_args(t, &sc.params, &type_args);
                obligs.push(Oblig {
                    pred: quote! { #head_expr: HasEval<__NF: OfType<#t_sub>> },
                });
            }
            RetKind::Type => {
                obligs.push(Oblig {
                    pred: quote! { #head_expr: HasEval<__NF: Type> },
                });
            }
            RetKind::Other => {}
        }

        let replacement = quote! { Eval<#head_expr> };
        Some(Step::verbatim(end - i, replacement.into_iter().collect()))
    };
    let rewritten = rewrite_groups(ts, GroupMode::All, &mut visit);
    (rewritten, dedup_obligs(obligs))
}
