//! Emission for Pi signature attachments:
//! `impl[<...>] zfn SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgs...>] for TargetExpr [where ...];`

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{BoundMode, translate_bound, translate_where_pred};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::render::{decls_with_lifetimes, impl_head_spanned, where_ts};
use crate::ir::DomainIndexTable;
use crate::syntax::{Attach, ImplItem, Item};
use crate::tokens::{app, path_ts};

/// Strip an optional leading `self::` segment from a surface path.
fn strip_self_prefix(path: &[Ident]) -> &[Ident] {
    if path.len() >= 2 && path[0] == "self" {
        &path[1..]
    } else {
        path
    }
}

/// Whether `sig_path` refers to a `decl zfn` declared in the current `program!` block.
fn sig_is_local(items: &[Item], sig_path: &[Ident]) -> bool {
    let segs = strip_self_prefix(sig_path);
    if segs.len() != 1 {
        return false;
    }
    items
        .iter()
        .any(|it| matches!(it, Item::DeclZfn(d) if d.name == segs[0]))
}

/// Whether `target_path` refers to a `zfn` (top-level or `impl Dom { zfn ... }`)
/// or `zenum` constructor declared in the current `program!` block.
fn target_is_local(items: &[Item], target_path: &[Ident]) -> bool {
    let segs = strip_self_prefix(target_path);
    match segs {
        [name] => items
            .iter()
            .any(|it| matches!(it, Item::Zfn(f) if f.name == *name)),
        [dom, member] => items.iter().any(|it| match it {
            Item::Impl(block) if block.target == *dom => block
                .items
                .iter()
                .any(|ii| matches!(ii, ImplItem::Zfn(f) if f.name == *member)),
            Item::Zenum(z) if z.name == *dom => z.ctors.iter().any(|c| c.name == *member),
            _ => false,
        }),
        [dom, mid, ctor] if *mid == "intro" => items.iter().any(|it| {
            matches!(it, Item::Zenum(z) if z.name == *dom && z.ctors.iter().any(|c| c.name == *ctor))
        }),
        _ => false,
    }
}

/// Emit the `impl Sig::Interface<...> for Target__Lambda` item after enforcing
/// that at least one of `Sig` or `Target` is local to the current `program!` block.
pub fn emit_attach(a: &Attach, items: &[Item], table: &DomainIndexTable) -> TokenStream {
    let span = a.span;
    if !sig_is_local(items, &a.sig_path) && !target_is_local(items, &a.target_path) {
        let sig_str = a
            .sig_path
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("::");
        let target_str = a
            .target_path
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("::");
        return compile_error(
            span,
            &format!(
                "du_t3::program!: non-local Pi attachment `impl zfn {sig_str} ... for {target_str}`: at least one of the `decl zfn` signature `{sig_str}` or target `{target_str}` must be declared in this `du_t3::program!` block; define a local `zfn` in this block and attach it instead"
            ),
        );
    }

    let attrs = &a.attrs;
    let sig = path_ts(&a.sig_path);

    let pairs: Vec<_> = a
        .params
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                translate_bound(&p.bound, BoundMode::Canonical, Some(table)),
            )
        })
        .collect();
    let decl = decls_with_lifetimes(&a.lifetimes, &pairs);
    let head = impl_head_spanned(&decl, span);

    let targ_vals: Vec<TokenStream> = a.sig_targs.iter().map(|(_, v)| v.clone()).collect();
    let iface_ref = app(quote! { #sig::Interface }, &targ_vals);

    let mut apply_params: Vec<TokenStream> = Vec::with_capacity(a.iarg_names.len());
    let mut prev_args: Vec<TokenStream> = targ_vals.clone();
    for (k, aname) in a.iarg_names.iter().enumerate() {
        let arg_trait = format_ident!("{}{}", abi::PI_ARG_PREFIX, k);
        let arg_ref = app(quote! { #sig::intro::#arg_trait }, &prev_args);
        apply_params.push(quote! { #aname: #arg_ref });
        prev_args.push(quote! { #aname });
    }
    let aw_id = format_ident!("{}", abi::PI_APPLY_WHERE);
    let aw_ref = app(quote! { #sig::intro::#aw_id }, &prev_args);

    let idx_assigns: Vec<TokenStream> = a
        .sig_indices
        .iter()
        .map(|(k, v)| quote! { type #k = #v; })
        .collect();

    let where_obs: Vec<_> = a
        .where_preds
        .iter()
        .map(|wp| crate::analyze::Oblig {
            pred: translate_where_pred(wp, BoundMode::RawValue, Some(table)),
        })
        .collect();
    let impl_where = where_ts(&where_obs);

    let target_expr = &a.target_expr;

    let mut lam_segs = a.target_path.clone();
    let last = lam_segs.last_mut().expect("non-empty target path");
    *last = format_ident!("{}{}", last, abi::LAMBDA_SUFFIX);
    let target_lambda = path_ts(&lam_segs);

    quote_spanned! { span =>
        #attrs
        #head #iface_ref for #target_lambda #impl_where {
            #(#idx_assigns)*
            type Apply<#(#apply_params),*> = #target_expr
            where
                Dtt::Evaluator: #aw_ref;
        }
    }
}
