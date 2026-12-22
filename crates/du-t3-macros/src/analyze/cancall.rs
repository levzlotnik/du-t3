//! Canonical `{Expr}__CanCall` / `{Expr}__LocalEval` expression lowering for the
//! `Dtt::Evaluator` / `Dtt::CanCompute` ABI (`Axis A = Canonical`, `Axis D = LocalAll`).

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{format_ident, quote};

use crate::analyze::{
    dtt_bound_path, has_of_type_conjunct, has_value_conjunct, index_uses_def_eq,
};
use crate::convention::names as abi;
use crate::ir::DomainIndexTable;
use crate::tokens::{angle_end, app, is_lifetime, leading_path, path_ts, split_commas};

/// Whether an ambient variable with `bound` requires `Eval<X>` when bridging
/// from `Value` color into `Canonical`-headed `__CanCall` parameters.
/// Already-`Canonical` parameters need no `Eval<X>` wrapper (avoiding redundant
/// unnormalized `Eval<X>` entries in `ParamEnv`).
pub fn needs_eval_bridge(bound: &TokenStream) -> bool {
    if dtt_bound_path(bound).is_some_and(|vp| vp.last == abi::CANONICAL) {
        return false;
    }
    has_value_conjunct(bound) || has_of_type_conjunct(bound)
}

/// Bridge one parameter identifier `name` (with surface bound `bound`) from
/// `Value` color to `Canonical` color (`Eval<name>` or `name`).
pub fn bridge_param_arg(name: &Ident, bound: &TokenStream) -> TokenStream {
    if needs_eval_bridge(bound) {
        quote! { Eval<#name> }
    } else {
        quote! { #name }
    }
}

/// Push `pred` into `out` if no token-identical predicate is already present.
pub fn push_unique_ts(out: &mut Vec<TokenStream>, pred: TokenStream) {
    let key = pred.to_string();
    if !out.iter().any(|p| p.to_string() == key) {
        out.push(pred);
    }
}

/// Whether `toks` is a qualified `<Inner as Trait>::Assoc` projection.
fn is_qualified_proj(toks: &[TokenTree]) -> bool {
    if !matches!(toks.first(), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return false;
    }
    let Some(end) = angle_end(toks, 0) else {
        return false;
    };
    end + 3 == toks.len()
        && matches!(toks.get(end), Some(TokenTree::Punct(p)) if p.as_char() == ':')
        && matches!(toks.get(end + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':')
        && matches!(toks.get(end + 2), Some(TokenTree::Ident(_)))
}

/// Lower `expr` into its canonical `__LocalEval` form while collecting all
/// bottom-up `{Fn}__CanCall<...>` supertrait / obligation predicates into
/// `out_cancalls`.
///
/// - `eval_subject`: `Self` (inside `pub trait __CanCall` / `impl __CanCall`)
///   or `Dtt::Evaluator` (inside `InferType` / `Intro` / `HasEval` `where` clauses).
/// - `in_canon_scope`: `true` when `Value` / `OfType` ambient variables are
///   already in `Canonical` color (`X`), `false` when they are in `Value` color
///   (`Eval<X>`).
#[allow(clippy::too_many_arguments)]
pub fn lower_cancall_expr(
    expr: &TokenStream,
    eval_subject: &TokenStream,
    in_canon_scope: bool,
    ambient: &[(Ident, TokenStream)],
    current_dom: Option<&Ident>,
    table: &DomainIndexTable,
    out_cancalls: &mut Vec<TokenStream>,
) -> TokenStream {
    let toks: Vec<TokenTree> = expr.clone().into_iter().collect();
    if toks.is_empty() {
        return TokenStream::new();
    }
    if is_lifetime(expr) {
        return expr.clone();
    }

    if is_qualified_proj(&toks) {
        if matches!(toks.get(1), Some(TokenTree::Ident(id)) if id == "Self") {
            return expr.clone();
        }
        return quote! { Eval<#expr> };
    }

    let Some((segs, consumed)) = leading_path(&toks) else {
        return expr.clone();
    };

    if consumed == toks.len() {
        if segs.len() == 1 {
            let id = &segs[0];
            if let Some((_, bound)) = ambient.iter().find(|(n, _)| n == id) {
                if !in_canon_scope && needs_eval_bridge(bound) {
                    return quote! { Eval<#id> };
                }
                return quote! { #id };
            }
            if table.is_zfn(&segs, current_dom) {
                let cc = format_ident!("{}{}", id, abi::CAN_CALL_SUFFIX);
                let le = format_ident!("{}{}", id, abi::LOCAL_EVAL_SUFFIX);
                push_unique_ts(out_cancalls, quote! { #cc });
                return quote! { #le<#eval_subject> };
            }
            return quote! { #id };
        }

        if segs.len() == 2 {
            let base = &segs[0];
            let assoc = &segs[1];
            if let Some((_, bound)) = ambient.iter().find(|(n, _)| n == base) {
                if let Some(vp) = dtt_bound_path(bound) {
                    let dummy_idx = crate::analyze::bounds::IndexArg {
                        name: assoc.clone(),
                        explicit_bound: None,
                        value: TokenStream::new(),
                    };
                    if index_uses_def_eq(&vp, &dummy_idx, Some(table)) {
                        return quote! { Eval<#base::#assoc> };
                    }
                    return quote! { #base::#assoc };
                }
                return quote! { Eval<#base::#assoc> };
            }
            if table.is_zfn(&segs, current_dom) {
                let cc = format_ident!("{}{}", assoc, abi::CAN_CALL_SUFFIX);
                let le = format_ident!("{}{}", assoc, abi::LOCAL_EVAL_SUFFIX);
                push_unique_ts(out_cancalls, quote! { #base::#cc });
                return quote! { #base::#le<#eval_subject> };
            }
            return expr.clone();
        }

        if table.is_zfn(&segs, current_dom) {
            let mut prefix = segs.clone();
            let last = prefix.pop().expect("non-empty segs");
            let p = path_ts(&prefix);
            let cc = format_ident!("{}{}", last, abi::CAN_CALL_SUFFIX);
            let le = format_ident!("{}{}", last, abi::LOCAL_EVAL_SUFFIX);
            push_unique_ts(out_cancalls, quote! { #p::#cc });
            return quote! { #p::#le<#eval_subject> };
        }

        return expr.clone();
    }

    if !matches!(toks.get(consumed), Some(TokenTree::Punct(p)) if p.as_char() == '<') {
        return expr.clone();
    }
    let Some(end) = angle_end(&toks, consumed) else {
        return expr.clone();
    };
    if end != toks.len() {
        return expr.clone();
    }

    let inner: TokenStream = toks[consumed + 1..end - 1].iter().cloned().collect();
    let raw_args = split_commas(&inner);

    let last = segs.last().expect("non-empty segs");
    let last_str = last.to_string();

    if segs.len() == 1 && last_str == "Eval" && raw_args.len() == 1 {
        let arg0 = &raw_args[0];
        let mut inner_calls = Vec::new();
        let lowered = lower_cancall_expr(
            arg0,
            eval_subject,
            in_canon_scope,
            ambient,
            current_dom,
            table,
            &mut inner_calls,
        );
        for c in inner_calls {
            push_unique_ts(out_cancalls, c);
        }
        let ltoks: Vec<TokenTree> = lowered.clone().into_iter().collect();
        let already_eval = matches!(ltoks.first(), Some(TokenTree::Ident(i)) if i == "Eval")
            || leading_path(&ltoks).is_some_and(|(s, _)| {
                s.last()
                    .is_some_and(|i| i.to_string().ends_with(abi::LOCAL_EVAL_SUFFIX))
            });
        if already_eval {
            return lowered;
        }
        if let Some(id) = crate::tokens::single_ident(&lowered) {
            if in_canon_scope
                && ambient
                    .iter()
                    .find(|(n, _)| *n == id)
                    .is_some_and(|(_, b)| needs_eval_bridge(b))
            {
                return lowered;
            }
        }
        return quote! { Eval<#lowered> };
    }

    if last_str == abi::HOLE_STRUCT
        || last_str.ends_with(abi::LOCAL_EVAL_SUFFIX)
        || last_str.ends_with(abi::CAN_CALL_SUFFIX)
    {
        return expr.clone();
    }

    if last_str == abi::AS_TYPE {
        for a in &raw_args {
            let _ = lower_cancall_expr(
                a,
                eval_subject,
                in_canon_scope,
                ambient,
                current_dom,
                table,
                out_cancalls,
            );
        }
        return expr.clone();
    }

    let c_args: Vec<TokenStream> = raw_args
        .iter()
        .map(|a| {
            lower_cancall_expr(
                a,
                eval_subject,
                in_canon_scope,
                ambient,
                current_dom,
                table,
                out_cancalls,
            )
        })
        .collect();

    if table.is_zfn(&segs, current_dom) {
        let mut prefix = segs.clone();
        let head = prefix.pop().expect("non-empty segs");
        let cc_id = format_ident!("{}{}", head, abi::CAN_CALL_SUFFIX);
        let le_id = format_ident!("{}{}", head, abi::LOCAL_EVAL_SUFFIX);
        let (cc_head, le_head) = if prefix.is_empty() {
            (quote! { #cc_id }, quote! { #le_id })
        } else {
            let p = path_ts(&prefix);
            (quote! { #p::#cc_id }, quote! { #p::#le_id })
        };
        push_unique_ts(out_cancalls, app(cc_head, &c_args));
        let mut le_args: Vec<TokenStream> = Vec::with_capacity(c_args.len() + 1);
        let mut inserted_eval = false;
        for ca in c_args {
            if !inserted_eval && !is_lifetime(&ca) {
                le_args.push(eval_subject.clone());
                inserted_eval = true;
            }
            le_args.push(ca);
        }
        if !inserted_eval {
            le_args.push(eval_subject.clone());
        }
        return app(le_head, &le_args);
    }

    let head = path_ts(&segs);
    if table.is_projection(&segs, current_dom) {
        if let Some((r_canon, targs)) = c_args.split_last() {
            let dom_path = path_ts(&segs[..segs.len() - 1]);
            let field = segs.last().expect("non-empty segs");
            let canon_trait = app(quote! { #dom_path::Canonical }, targs);
            return quote! { Eval<<#r_canon as #canon_trait>::#field> };
        }
    }
    app(head, &c_args)
}
