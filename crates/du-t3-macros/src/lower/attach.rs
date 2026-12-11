//! Lowering for ad-hoc signature attachments (`Attach` -> `AttachSpec`).

use proc_macro2::{Ident, TokenStream, TokenTree};
use quote::{format_ident, quote};

use crate::analyze::{Oblig, collect_calls, dedup_obligs, token_occurs};
use crate::diagnostics::Error;
use crate::emit::oblig::user_where_obligs;
use crate::ir::{AttachSpec, TypeParam};
use crate::syntax::{Attach, Param};
use crate::tokens::{app, path_ts};

/// Whether `t` is the punctuation character `ch`.
fn is_punct(t: &TokenTree, ch: char) -> bool {
    matches!(t, TokenTree::Punct(p) if p.as_char() == ch)
}

/// Compute a stable 64-bit FNV-1a hash over `s` for unique `pi_<hash>` names.
fn fnv1a_64(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Strip a leading `r#` raw-identifier prefix for hashing and formatting.
fn strip_raw(id: &Ident) -> String {
    let s = id.to_string();
    s.strip_prefix("r#").unwrap_or(&s).to_string()
}

/// Find the index of the `>` matching the `<` at `open` in `toks`, skipping
/// `->` / `=>` arrows.
fn matching_angle_tok(toks: &[TokenTree], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open;
    while i < toks.len() {
        if is_punct(&toks[i], '<') {
            depth += 1;
        } else if is_punct(&toks[i], '>') {
            let is_arrow = i > 0 && (is_punct(&toks[i - 1], '-') || is_punct(&toks[i - 1], '='));
            if !is_arrow {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

/// Whether `toks[i]` and `toks[i + 1]` form a `::` path separator.
fn is_double_colon(toks: &[TokenTree], i: usize) -> bool {
    i + 1 < toks.len() && is_punct(&toks[i], ':') && is_punct(&toks[i + 1], ':')
}

/// Whether `toks` contains the keyword `as` at angle-bracket depth 0 (indicating
/// a qualified path `<Self as Trait>::Assoc`).
fn has_top_level_as(toks: &[TokenTree]) -> bool {
    let mut depth = 0usize;
    for (i, t) in toks.iter().enumerate() {
        if is_punct(t, '<') {
            depth += 1;
        } else if is_punct(t, '>') {
            let is_arrow = i > 0 && (is_punct(&toks[i - 1], '-') || is_punct(&toks[i - 1], '='));
            if !is_arrow {
                depth = depth.saturating_sub(1);
            }
        } else if depth == 0 {
            if let TokenTree::Ident(id) = t {
                if id == "as" {
                    return true;
                }
            }
        }
    }
    false
}

/// Skip a trailing projection suffix (`(:: Ident (<...>)?)*`) starting at `i`.
fn skip_projection_tail(toks: &[TokenTree], mut i: usize) -> usize {
    while is_double_colon(toks, i) {
        i += 2;
        if i < toks.len() && matches!(toks[i], TokenTree::Ident(_)) {
            i += 1;
        }
        if i < toks.len() && is_punct(&toks[i], '<') {
            if let Some(close) = matching_angle_tok(toks, i) {
                i = close + 1;
            }
        }
    }
    i
}

/// Whether type parameter `name` occurs in a constraining (non-projection)
/// position inside `ts`.
///
/// Qualified paths (`<... as ...>::...`), `...::Call<...>` aliases (which
/// expand to `<() as ...::CanCall<...>>::Out`), associated-type projections on
/// `name` (`name::Assoc`), and `Foo<...>::Assoc` projections do not constrain
/// type parameters in Rust (`E0207`).
fn occurs_in_constraining_pos(name: &str, ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut i = 0;
    while i < toks.len() {
        if is_punct(&toks[i], '<') {
            if let Some(close) = matching_angle_tok(&toks, i) {
                if has_top_level_as(&toks[i + 1..close]) {
                    i = skip_projection_tail(&toks, close + 1);
                    continue;
                }
            }
            i += 1;
            continue;
        }

        if let TokenTree::Group(g) = &toks[i] {
            if occurs_in_constraining_pos(name, &g.stream()) {
                return true;
            }
            i += 1;
            continue;
        }

        let start_with_dc = is_double_colon(&toks, i);
        if start_with_dc || matches!(toks[i], TokenTree::Ident(_)) {
            let mut j = i;
            if start_with_dc {
                j += 2;
            }
            let mut segs: Vec<String> = Vec::new();
            while j < toks.len() {
                if let TokenTree::Ident(id) = &toks[j] {
                    segs.push(id.to_string());
                    j += 1;
                    if is_double_colon(&toks, j) {
                        j += 2;
                        continue;
                    }
                }
                break;
            }

            if segs.is_empty() {
                i = j.max(i + 1);
                continue;
            }

            let has_angles = j < toks.len() && is_punct(&toks[j], '<');
            if segs.len() == 1 && !start_with_dc && segs[0] == name && !has_angles {
                return true;
            }

            if !start_with_dc && segs.len() >= 2 && segs[0] == name {
                if has_angles {
                    if let Some(close) = matching_angle_tok(&toks, j) {
                        j = skip_projection_tail(&toks, close + 1);
                    }
                }
                i = j;
                continue;
            }

            if segs.last().map(String::as_str) == Some("Call") {
                if has_angles {
                    if let Some(close) = matching_angle_tok(&toks, j) {
                        j = skip_projection_tail(&toks, close + 1);
                    }
                }
                i = j;
                continue;
            }

            if has_angles {
                if let Some(close) = matching_angle_tok(&toks, j) {
                    let after = close + 1;
                    if is_double_colon(&toks, after) {
                        i = skip_projection_tail(&toks, after);
                        continue;
                    }
                    let inner: TokenStream = toks[j + 1..close].iter().cloned().collect();
                    if occurs_in_constraining_pos(name, &inner) {
                        return true;
                    }
                    i = after;
                    continue;
                }
            }

            i = j;
            continue;
        }

        i += 1;
    }
    false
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
        let constrained_in_sig = a
            .type_bindings
            .iter()
            .any(|tb| occurs_in_constraining_pos(&name_str, &tb.expr));
        if !constrained_in_sig {
            return Err(Error::new(
                ip.name.span(),
                format!(
                    "du_t3::program!: attachment parameter `{}` appears only inside an associated-type projection (such as `Fam::Call<...>` or `<... as ...>::...`) and is unconstrained in `Sig::Interface`; bind it in a non-projection `TypeCell = Expr` argument or use a concrete type",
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

    let mut iface_preds: Vec<Oblig> = Vec::new();
    for ip in &iface_params {
        if let Some(b) = &ip.bound {
            iface_preds.extend(collect_calls(b, &tel_pairs));
        }
    }
    for tb in &a.type_bindings {
        iface_preds.extend(collect_calls(&tb.expr, &tel_pairs));
    }
    let iface_preds = dedup_obligs(iface_preds);

    let mut apply_preds: Vec<Oblig> = iface_preds.clone();
    for tp in &term_params {
        if let Some(b) = &tp.bound {
            apply_preds.extend(collect_calls(b, &tel_pairs));
        }
    }
    let apply_preds = dedup_obligs(apply_preds);

    let iface_pred_keys: Vec<String> = iface_preds.iter().map(|o| o.pred.to_string()).collect();
    let gat_apply_preds: Vec<Oblig> = apply_preds
        .iter()
        .filter(|o| !iface_pred_keys.contains(&o.pred.to_string()))
        .cloned()
        .collect();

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

    let mut hash_key = String::new();
    if let Some(h) = &a.handle {
        hash_key.push_str(&strip_raw(h));
        hash_key.push('=');
    }
    hash_key.push_str("impl<");
    for lt in &a.lifetimes {
        hash_key.push_str(&strip_raw(&lt.name));
        if let Some(b) = &lt.bound {
            hash_key.push(':');
            hash_key.push_str(&b.to_string());
        }
        hash_key.push(',');
    }
    for (n, b) in &tel_pairs {
        hash_key.push_str(&strip_raw(n));
        if !b.is_empty() {
            hash_key.push(':');
            hash_key.push_str(&b.to_string());
        }
        hash_key.push(',');
    }
    hash_key.push('>');
    for seg in &a.zfn_path {
        hash_key.push_str(&strip_raw(seg));
        hash_key.push_str("::");
    }
    hash_key.push('<');
    for arg in &a.zfn_args {
        hash_key.push_str(&arg.to_string());
        hash_key.push(',');
    }
    hash_key.push_str(">as");
    for seg in &a.sig_path {
        hash_key.push_str(&strip_raw(seg));
        hash_key.push_str("::");
    }
    hash_key.push('<');
    for l in &a.sig_lifetimes {
        hash_key.push_str(&l.to_string());
        hash_key.push(',');
    }
    for tb in &a.type_bindings {
        hash_key.push_str(&strip_raw(&tb.cell));
        hash_key.push('=');
        hash_key.push_str(&tb.expr.to_string());
        hash_key.push(',');
    }
    hash_key.push_str(">(");
    for tb in &a.term_bindings {
        hash_key.push_str(&strip_raw(&tb.cell));
        hash_key.push('=');
        hash_key.push_str(&strip_raw(&tb.param));
        hash_key.push(',');
    }
    hash_key.push_str(")where{");
    for wp in &a.where_preds {
        hash_key.push_str(&wp.to_string());
        hash_key.push(',');
    }
    hash_key.push('}');
    let pi_mod_name = format_ident!("pi_{:016x}", fnv1a_64(&hash_key), span = a.span);

    Ok(AttachSpec {
        attrs: a.attrs.clone(),
        span: a.span,
        pi_mod_name,
        handle: a.handle.clone(),
        lifetimes: a.lifetimes.clone(),
        iface_params,
        term_params,
        all_params,
        zfn_segments: a.zfn_path.clone(),
        zfn_path,
        zfn_args: a.zfn_args.clone(),
        sig_segments: a.sig_path.clone(),
        sig_path,
        sig_lifetimes: a.sig_lifetimes.clone(),
        sig_iface_args,
        sig_input_assigns,
        iface_preds,
        apply_preds,
        gat_apply_preds,
        eval_preds,
    })
}
