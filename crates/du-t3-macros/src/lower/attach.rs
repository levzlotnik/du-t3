//! Lowering for ad-hoc signature attachments (`Attach` -> `AttachSpec`).

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::{Oblig, collect_calls, dedup_obligs, token_occurs};
use crate::diagnostics::Error;
use crate::emit::oblig::user_where_obligs;
use crate::ir::{AttachSpec, TypeParam};
use crate::syntax::{Attach, Param};
use crate::tokens::{app, path_ts};

/// Compute a stable 64-bit FNV-1a hash over `s` for unique local adapter names.
fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Lower one `impl<...> [Name =] Zfn<...> as Sig<...>(...) [where ...];` item.
pub fn lower_attach(a: &Attach) -> Result<AttachSpec, Error> {
    let tel_pairs = Param::telescope(&a.params);

    for tb in &a.term_bindings {
        if !tel_pairs.iter().any(|(n, _)| *n == tb.param) {
            return Err(Error::new(
                tb.param.span(),
                format!(
                    "du_t3::program!: attachment term parameter `{}` is not declared in `impl<...>`",
                    tb.param
                ),
            ));
        }
    }

    let is_term_param = |id: &Ident| a.term_bindings.iter().any(|tb| tb.param == *id);

    let iface_params: Vec<TypeParam> = tel_pairs
        .iter()
        .filter(|(n, _)| !is_term_param(n))
        .map(|(n, b)| TypeParam {
            name: n.clone(),
            bound: (!b.is_empty()).then(|| b.clone()),
        })
        .collect();

    for ip in &iface_params {
        let name_str = ip.name.to_string();
        let used_in_sig = a
            .type_bindings
            .iter()
            .any(|tb| token_occurs(&name_str, &tb.expr));
        if !used_in_sig {
            return Err(Error::new(
                ip.name.span(),
                format!(
                    "du_t3::program!: attachment parameter `{}` is not determined by any `TypeCell = Expr` binding on the signature",
                    ip.name
                ),
            ));
        }
    }

    let term_params: Vec<TypeParam> = a
        .term_bindings
        .iter()
        .map(|tb| {
            let (n, b) = tel_pairs
                .iter()
                .find(|(pn, _)| *pn == tb.param)
                .expect("checked above");
            TypeParam {
                name: n.clone(),
                bound: (!b.is_empty()).then(|| b.clone()),
            }
        })
        .collect();

    let mut all_params: Vec<TypeParam> = iface_params.clone();
    all_params.extend(term_params.iter().cloned());

    let zfn_path = path_ts(&a.zfn_path);
    let sig_path = path_ts(&a.sig_path);

    let mut sig_iface_args: Vec<TokenStream> = a.sig_lifetimes.clone();
    for tb in &a.type_bindings {
        sig_iface_args.push(tb.expr.clone());
    }

    let mut sig_input_assigns: Vec<(Ident, TokenStream)> = Vec::new();
    for tb in &a.type_bindings {
        sig_input_assigns.push((tb.cell.clone(), tb.expr.clone()));
    }
    for tb in &a.term_bindings {
        let p = &tb.param;
        sig_input_assigns.push((tb.cell.clone(), quote! { #p }));
    }

    let mut apply_preds: Vec<Oblig> = Vec::new();
    for (_, b) in &tel_pairs {
        if !b.is_empty() {
            apply_preds.extend(collect_calls(b, &tel_pairs));
        }
    }
    for tb in &a.type_bindings {
        apply_preds.extend(collect_calls(&tb.expr, &tel_pairs));
    }
    let apply_preds = dedup_obligs(apply_preds);

    let user_obligs = user_where_obligs(&tel_pairs, &a.where_preds)?;
    let mut eval_preds = apply_preds.clone();
    eval_preds.extend(user_obligs);
    for arg in &a.zfn_args {
        eval_preds.extend(collect_calls(arg, &tel_pairs));
    }
    let zfn_can_call = app(quote! { #zfn_path::CanCall }, &a.zfn_args);
    eval_preds.push(Oblig {
        pred: quote! { (): #zfn_can_call },
    });
    let eval_preds = dedup_obligs(eval_preds);

    let zfn_short = a
        .zfn_path
        .last()
        .map(|i| i.to_string())
        .unwrap_or_else(|| "Zfn".to_string());
    let sig_short = a
        .sig_path
        .last()
        .map(|i| i.to_string())
        .unwrap_or_else(|| "Sig".to_string());
    let mut hash_key = String::new();
    if let Some(h) = &a.handle {
        hash_key.push_str(&h.to_string());
        hash_key.push('=');
    }
    hash_key.push_str(&zfn_path.to_string());
    hash_key.push('<');
    for arg in &a.zfn_args {
        hash_key.push_str(&arg.to_string());
        hash_key.push(',');
    }
    hash_key.push_str(">as");
    hash_key.push_str(&sig_path.to_string());
    hash_key.push('<');
    for l in &a.sig_lifetimes {
        hash_key.push_str(&l.to_string());
        hash_key.push(',');
    }
    for tb in &a.type_bindings {
        hash_key.push_str(&tb.cell.to_string());
        hash_key.push('=');
        hash_key.push_str(&tb.expr.to_string());
        hash_key.push(',');
    }
    hash_key.push_str(">(");
    for tb in &a.term_bindings {
        hash_key.push_str(&tb.cell.to_string());
        hash_key.push('=');
        hash_key.push_str(&tb.param.to_string());
        hash_key.push(',');
    }
    hash_key.push(')');
    let adapter_name = format_ident!(
        "_Attach_{}_{}_{:016x}",
        zfn_short,
        sig_short,
        fnv1a_64(&hash_key),
        span = a.span
    );

    Ok(AttachSpec {
        attrs: a.attrs.clone(),
        span: a.span,
        adapter_name,
        handle: a.handle.clone(),
        lifetimes: a.lifetimes.clone(),
        iface_params,
        term_params,
        all_params,
        zfn_path,
        zfn_args: a.zfn_args.clone(),
        sig_path,
        sig_lifetimes: a.sig_lifetimes.clone(),
        sig_iface_args,
        sig_input_assigns,
        apply_preds,
        eval_preds,
    })
}
