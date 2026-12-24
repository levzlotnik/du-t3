//! `zenum` constructor views: separation of uniform parameter coordinates
//! from fields, fresh index-binder desugaring, result-index mapping, and the
//! coordinate substitution (`sigma`) used by the emitters.

use proc_macro2::{Ident, TokenStream};
use quote::quote;

use crate::analyze::bounds::{parse_value_bound, render_value_path};
use crate::analyze::rewrite::{rewrite_self, subst_idents};
use crate::analyze::telescope::is_type_bound;
use crate::syntax::{Arg, Ctor, Zenum};
use crate::tokens::{is_lifetime, single_ident};

/// Emit-facing view of a `zenum` constructor.
pub struct CtorView {
    /// Every constructor arg as `(name, rewritten bound)` for the struct and
    /// impl generic lists.
    pub generics: Vec<(Ident, TokenStream)>,
    /// Uniform domain-parameter coordinate names, in order.
    pub coords: Vec<Ident>,
    /// Coordinate expressions written in the result type (`Intro`/`Elim` param args).
    pub ret_coords: Vec<TokenStream>,
    /// Index expressions in `z.indices` declaration order (`(idx_name, expr)`).
    pub ret_indices: Vec<(Ident, TokenStream)>,
    /// Substitution mapping constructor coordinate names to domain param names.
    pub sigma: Vec<(String, Ident)>,
    /// Non-coordinate fields as `(name, cleaned raw bound)`.
    pub fields: Vec<(Ident, TokenStream)>,
}

/// Strip fresh index-binder ATBs (`Idx = FreshIdent`) from a constructor field
/// bound `Dom::Value<Params..., Idx = Val, ...>`, recording
/// `FreshIdent ↦ field::Idx` in `binder_map`.
fn desugar_field_binders(
    field_name: &Ident,
    bound: &TokenStream,
    declared_names: &[String],
    binder_map: &mut Vec<(String, TokenStream)>,
) -> TokenStream {
    let Some(vp) = parse_value_bound(bound) else {
        return subst_idents(bound, binder_map);
    };
    if vp.indices.is_empty() {
        return subst_idents(bound, binder_map);
    }
    let mut kept_indices = Vec::new();
    for a in &vp.indices {
        let is_fresh_binder = a.explicit_bound.is_none()
            && !a.is_defeq
            && single_ident(&a.value).is_some_and(|id| {
                let s = id.to_string();
                !declared_names.contains(&s) && !binder_map.iter().any(|(k, _)| *k == s)
            });
        if is_fresh_binder {
            let fresh = single_ident(&a.value).expect("checked single ident");
            let idx_name = &a.name;
            binder_map.push((fresh.to_string(), quote! { #field_name::#idx_name }));
        } else {
            let mut kept = a.clone();
            kept.value = subst_idents(&a.value, binder_map);
            kept_indices.push(kept);
        }
    }
    let mut out_vp = vp;
    out_vp.positional = out_vp
        .positional
        .iter()
        .map(|p| subst_idents(p, binder_map))
        .collect();
    out_vp.indices = kept_indices;
    render_value_path(&out_vp, out_vp.last.as_str(), None)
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
            let vp = parse_value_bound(ret)?;
            if vp.dom_segs.len() != 1 || vp.dom_segs[0] != dom {
                return None;
            }
            Some(vp)
        }
        None => None,
    };

    let ret_param_idents: Vec<String> = ret_parsed
        .as_ref()
        .map(|vp| {
            vp.positional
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
                if is_lifetime(tokens) {
                    continue;
                }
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
        Some(vp) => {
            let (ret_lifetimes, ret_params): (Vec<TokenStream>, Vec<TokenStream>) =
                vp.positional.iter().cloned().partition(|p| is_lifetime(p));
            if ret_params.len() != z.params.len() {
                return None;
            }
            let mut coords_out: Vec<TokenStream> = if ret_lifetimes.is_empty() {
                z.lifetimes.iter().map(|l| l.name_ts()).collect()
            } else {
                ret_lifetimes
                    .iter()
                    .map(|p| subst_idents(p, &binder_map))
                    .collect()
            };
            coords_out.extend(ret_params.iter().map(|p| subst_idents(p, &binder_map)));
            ret_coords = coords_out;
            for (arg, param) in ret_params.iter().zip(z.params.iter()) {
                let k = single_ident(arg)?.to_string();
                sigma.push((k, param.name.clone()));
            }
            for idx_param in &z.indices {
                let matching = vp.indices.iter().find(|a| a.name == idx_param.name)?;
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
            let mut coords_out: Vec<TokenStream> =
                z.lifetimes.iter().map(|l| l.name_ts()).collect();
            coords_out.extend(coords.iter().map(|c| quote! { #c }));
            ret_coords = coords_out;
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
