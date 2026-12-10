//! Lowering for first-class function signatures (`decl zfn` -> `PiSigSpec`)
//! and their implementations (`zfn as Sig[<Args...>]` -> `PiImplSpec`).

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::{collect_calls, dedup_obligs, partition_telescope, Oblig};
use crate::diagnostics::Error;
use crate::emit::oblig::user_where_obligs;
use crate::emit::render::life_names;
use crate::ir::{DomainIndexTable, PiImplSpec, PiSigSpec, ScopeNesting, TypeParam};
use crate::lower::precond::{
    apply_self_map, extract_ret_spec, input_preds, positional_self_map, selfify_param_bounds,
};
use crate::lower::{lower_top_body, LowerCtx, Recursion};
use crate::syntax::{DeclZfn, Param, SigRef, Zfn};
use crate::tokens::path_ts;

/// Build positional cell identifier `_i`.
fn pos_ident(i: usize) -> Ident {
    format_ident!("_{i}", span = Span::call_site())
}

/// Lower one `decl zfn` item into `PiSigSpec`.
pub fn lower_decl_zfn(d: &DeclZfn) -> Result<PiSigSpec, Error> {
    let tel_pairs = Param::telescope(&d.args);
    let (targ_idents, other_pairs) = partition_telescope(&tel_pairs);
    let type_params: Vec<TypeParam> = targ_idents
        .iter()
        .map(|n| TypeParam {
            name: n.clone(),
            bound: Some(quote! { Type }),
        })
        .collect();
    let term_params: Vec<TypeParam> = other_pairs
        .iter()
        .map(|(n, b)| TypeParam {
            name: n.clone(),
            bound: (!b.is_empty()).then(|| b.clone()),
        })
        .collect();
    let all_params: Vec<TypeParam> = tel_pairs
        .iter()
        .map(|(n, b)| TypeParam {
            name: n.clone(),
            bound: (!b.is_empty()).then(|| b.clone()),
        })
        .collect();

    let entries: Vec<(String, TokenStream, TokenStream)> = tel_pairs
        .iter()
        .enumerate()
        .map(|(i, (n, b))| {
            let cell = pos_ident(i);
            (n.to_string(), quote! { Self::#cell }, b.clone())
        })
        .collect();
    let self_map = positional_self_map(&entries);
    let self_input_bounds = selfify_param_bounds(&tel_pairs, &self_map);
    let self_ret = apply_self_map(&d.ret, &self_map);

    let mut plain_preds: Vec<Oblig> = Vec::new();
    for (_, b) in &tel_pairs {
        if !b.is_empty() {
            plain_preds.extend(collect_calls(b, &tel_pairs));
        }
    }
    plain_preds.extend(collect_calls(&d.ret, &tel_pairs));
    plain_preds.extend(user_where_obligs(&tel_pairs, &d.where_preds)?);
    let plain_preds = dedup_obligs(plain_preds);
    let self_preds: Vec<Oblig> = dedup_obligs(
        plain_preds
            .iter()
            .map(|o| Oblig {
                pred: apply_self_map(&o.pred, &self_map),
            })
            .collect(),
    );

    Ok(PiSigSpec {
        name: d.name.clone(),
        span: d.name.span(),
        lifetimes: d.lifetimes.clone(),
        type_params,
        term_params,
        all_params,
        self_input_bounds,
        self_ret,
        self_preds,
        plain_preds,
    })
}

/// Lower one `zfn as Sig[<Args...>]` item into `PiImplSpec`.
///
/// Supports both:
/// - Polymorphic `zfn as ListBinOp Concat<T: Type, L1: ..., L2: ...>` (no
///   explicit signature args; `: Type` params come from `Concat`'s telescope).
/// - Specialized `zfn as TFn<TNat::AsType, TNat::AsType> Double<X: ...>`
///   (explicit signature type arguments pinned onto `ImplCompute: Sig::Input<_0 = ..., ...>`).
pub(crate) fn lower_pi_impl(
    f: &Zfn,
    sig: &SigRef,
    nesting: ScopeNesting,
    domain_table: &DomainIndexTable,
) -> Result<PiImplSpec, Error> {
    let sig_path = path_ts(&sig.path);
    let sig_name = sig
        .path
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join("::");
    let tel_pairs = Param::telescope(&f.args);
    let user_plain_preds = user_where_obligs(&tel_pairs, &f.where_preds)?;

    let (
        iface_impl_params,
        sig_type_args,
        pinned_sig_args,
        term_params,
        input_args_params,
        sig_input_assigns,
        sig_domain_eqs,
        sig_in_domain_args,
        self_map_entries,
    ) = if sig.args.is_empty() {
        let (targ_idents, other_pairs) = partition_telescope(&tel_pairs);
        let iface_impl_params: Vec<TypeParam> = targ_idents
            .iter()
            .map(|n| TypeParam {
                name: n.clone(),
                bound: Some(quote! { Type }),
            })
            .collect();
        let mut sig_type_args: Vec<TokenStream> = life_names(&f.lifetimes);
        sig_type_args.extend(targ_idents.iter().map(|n| quote! { #n }));

        let term_params: Vec<TypeParam> = other_pairs
            .iter()
            .map(|(n, b)| TypeParam {
                name: n.clone(),
                bound: (!b.is_empty()).then(|| b.clone()),
            })
            .collect();
        let input_args_params: Vec<TypeParam> = tel_pairs
            .iter()
            .map(|(n, b)| TypeParam {
                name: n.clone(),
                bound: (!b.is_empty()).then(|| b.clone()),
            })
            .collect();
        let sig_input_assigns: Vec<(Ident, TokenStream)> = tel_pairs
            .iter()
            .enumerate()
            .map(|(i, (n, _))| (pos_ident(i), quote! { #n }))
            .collect();
        let sig_domain_eqs = sig_input_assigns.clone();
        let mut sig_in_domain_args: Vec<TokenStream> = life_names(&f.lifetimes);
        sig_in_domain_args.extend(tel_pairs.iter().map(|(n, _)| quote! { #n }));

        let entries: Vec<(String, TokenStream, TokenStream)> = tel_pairs
            .iter()
            .enumerate()
            .map(|(i, (n, b))| {
                let cell = pos_ident(i);
                (n.to_string(), quote! { Self::#cell }, b.clone())
            })
            .collect();

        (
            iface_impl_params,
            sig_type_args,
            Vec::new(),
            term_params,
            input_args_params,
            sig_input_assigns,
            sig_domain_eqs,
            sig_in_domain_args,
            entries,
        )
    } else {
        let (targ_idents, other_pairs) = partition_telescope(&tel_pairs);
        let iface_impl_params: Vec<TypeParam> = targ_idents
            .iter()
            .map(|n| TypeParam {
                name: n.clone(),
                bound: Some(quote! { Type }),
            })
            .collect();
        let mut sig_type_args: Vec<TokenStream> = life_names(&f.lifetimes);
        sig_type_args.extend(sig.args.iter().cloned());

        let pinned_sig_args: Vec<(Ident, TokenStream)> = sig
            .args
            .iter()
            .enumerate()
            .map(|(i, arg)| (pos_ident(i), arg.clone()))
            .collect();
        let k = sig.args.len();

        let term_params: Vec<TypeParam> = other_pairs
            .iter()
            .map(|(n, b)| TypeParam {
                name: n.clone(),
                bound: (!b.is_empty()).then(|| b.clone()),
            })
            .collect();
        let input_args_params: Vec<TypeParam> = tel_pairs
            .iter()
            .map(|(n, b)| TypeParam {
                name: n.clone(),
                bound: (!b.is_empty()).then(|| b.clone()),
            })
            .collect();

        let mut sig_input_assigns: Vec<(Ident, TokenStream)> = pinned_sig_args.clone();
        for (j, (n, _)) in other_pairs.iter().enumerate() {
            sig_input_assigns.push((pos_ident(k + j), quote! { #n }));
        }
        let sig_domain_eqs = sig_input_assigns.clone();

        let mut sig_in_domain_args: Vec<TokenStream> = life_names(&f.lifetimes);
        sig_in_domain_args.extend(sig.args.iter().cloned());
        sig_in_domain_args.extend(other_pairs.iter().map(|(n, _)| quote! { #n }));

        let mut entries: Vec<(String, TokenStream, TokenStream)> = Vec::new();
        for (j, (n, b)) in other_pairs.iter().enumerate() {
            let cell = pos_ident(k + j);
            entries.push((n.to_string(), quote! { Self::#cell }, b.clone()));
        }

        (
            iface_impl_params,
            sig_type_args,
            pinned_sig_args,
            term_params,
            input_args_params,
            sig_input_assigns,
            sig_domain_eqs,
            sig_in_domain_args,
            entries,
        )
    };

    let self_map = positional_self_map(&self_map_entries);
    let input_plain_preds = input_preds(&tel_pairs, &[]);
    let ret = extract_ret_spec(&f.ret, &self_map);

    let mut all_sig_obligs = input_plain_preds.clone();
    all_sig_obligs.extend(user_plain_preds.iter().cloned());
    let all_sig_obligs = dedup_obligs(all_sig_obligs);
    let recursion = Recursion::new(&f.name, &f.lifetimes, &tel_pairs, all_sig_obligs.clone());
    let mut ctx = LowerCtx::new(recursion, domain_table);

    let (body, meta) = lower_top_body(
        &f.body,
        f.name.span(),
        &f.lifetimes,
        &tel_pairs,
        &f.ret,
        &ret,
        &all_sig_obligs,
        &user_plain_preds,
        Some(&sig_name),
        &mut ctx,
    )?;

    Ok(PiImplSpec {
        attrs: f.attrs.clone(),
        name: f.name.clone(),
        span: f.name.span(),
        nesting,
        uses: f.uses.clone(),
        meta,
        sig_path,
        lifetimes: f.lifetimes.clone(),
        iface_impl_params,
        sig_type_args,
        pinned_sig_args,
        term_params,
        input_args_params,
        sig_input_assigns,
        sig_domain_eqs,
        sig_in_domain_args,
        input_plain_preds,
        user_plain_preds,
        ret,
        body,
        child_mods: ctx.child_mods,
    })
}
