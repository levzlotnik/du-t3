//! Emission for `zstruct` record domains in the MLTT + NbE hierarchy:
//! `formation`, `intro::{Interface, Intro, Data}`, `elim::{Motive, Matcher, Elim}`,
//! `conv`, `Canonical`, `Term`, `Value`, `AsDynTrait`, nominal projection
//! structs for DTT `::Value` fields, and type-alias projections for generic /
//! non-`Value` fields.

mod data;
mod dyn_trait;
mod elim;
mod items;

use proc_macro2::{Ident, Span, TokenStream, TokenTree};
use quote::{quote, quote_spanned};

use crate::analyze::{
    BoundMode, Oblig, ValuePath, parse_value_bound, split_generic_params, subst_idents,
    translate_bound,
};
use crate::convention::names as abi;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::oblig::user_where_obligs;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, life_names, life_phantoms, module_allow, phantom_tuple,
    where_ts,
};
use crate::ir::DomainIndexTable;
use crate::syntax::{LifetimeParam, StructItem, Zstruct};
use crate::tokens::app;

/// Orient `L: IsDefEq<R>` (or `L := R`) on a `zstruct` `where` clause so a
/// `Value`-bounded positional parameter (`HasEval<__NF = Self>`) sits on the
/// RHS (`R: IsDefEq<L>`), preventing duplicate `HasEval::__NF` bounds (`E0284`).
fn flip_canonical_is_def_eq(pred: &TokenStream, value_params: &[String]) -> TokenStream {
    if let Some((lhs, rhs)) = crate::analyze::bounds::split_top_level_defeq(pred) {
        if let Some(lhs_id) = crate::tokens::single_ident(&lhs) {
            if value_params.iter().any(|p| p == &lhs_id.to_string()) {
                return quote! { #rhs: IsDefEq<#lhs_id> };
            }
        }
        return pred.clone();
    }
    let Some((lhs, rhs)) = crate::analyze::split_where_pred(pred) else {
        return pred.clone();
    };
    let Some(lhs_id) = crate::tokens::single_ident(&lhs) else {
        return pred.clone();
    };
    if !value_params.iter().any(|p| p == &lhs_id.to_string()) {
        return pred.clone();
    }
    let rtoks: Vec<proc_macro2::TokenTree> = rhs.into_iter().collect();
    let Some((segs, consumed)) = crate::tokens::leading_path(&rtoks) else {
        return pred.clone();
    };
    if segs.last().is_none_or(|s| s != "IsDefEq") {
        return pred.clone();
    }
    if !matches!(rtoks.get(consumed), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == '<') {
        return pred.clone();
    }
    let Some(end) = crate::tokens::angle_end(&rtoks, consumed) else {
        return pred.clone();
    };
    if end != rtoks.len() {
        return pred.clone();
    }
    let inner: TokenStream = rtoks[consumed + 1..end - 1].iter().cloned().collect();
    quote! { #inner: IsDefEq<#lhs_id> }
}

/// Whether a bound token stream contains `?Sized`.
pub(crate) fn has_maybe_sized(ts: &TokenStream) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    toks.windows(2).any(|w| {
        matches!(&w[0], TokenTree::Punct(p) if p.as_char() == '?')
            && matches!(&w[1], TokenTree::Ident(id) if id == "Sized")
    })
}

/// Whether a token stream mentions the identifier `Self`.
fn mentions_self(ts: &TokenStream) -> bool {
    for tok in ts.clone() {
        match tok {
            TokenTree::Ident(id) if id == "Self" => return true,
            TokenTree::Group(g) if mentions_self(&g.stream()) => return true,
            _ => {}
        }
    }
    false
}

/// Rewrite `Self::` paths to `<target>::` (preserving groups).
fn rewrite_self_to(ts: &TokenStream, target: &Ident) -> TokenStream {
    let mut step = |toks: &[TokenTree], i: usize| {
        if matches!(&toks[i], TokenTree::Ident(id) if id == "Self")
            && matches!(
                (toks.get(i + 1), toks.get(i + 2)),
                (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2)))
                    if p1.as_char() == ':' && p2.as_char() == ':'
            )
        {
            return Some(crate::tokens::Step::one(vec![TokenTree::Ident(
                target.clone(),
            )]));
        }
        None
    };
    crate::tokens::rewrite_groups(ts, crate::tokens::GroupMode::All, &mut step)
}

/// Emit one `zstruct` module, followed by the lowered items of the
/// `impl Dom { ... }` blocks attached to it (`attached`).
pub fn emit_zstruct(
    s: &Zstruct,
    attached: &TokenStream,
    table: &DomainIndexTable,
) -> TokenStream {
    let dom = &s.name;
    let dom_str = dom.to_string();

    let canon_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Value`: not an evaluated canonical record of the `{dom_str}` domain"
    );
    let canon_diag_label = format!("`{{Self}}` is not an evaluated `{dom_str}` record");
    let canon_diag_note = format!(
        "evaluated `{dom_str}` records are exactly the domain's data carriers with well-formed record items"
    );
    let term_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Term`: not a syntactically well-typed `{dom_str}` record term"
    );
    let term_diag_label = format!("`{{Self}}` is not a syntactic `{dom_str}` record term");
    let term_diag_note = format!(
        "a `{dom_str}` record term is a syntactic carrier whose inferred type is the `{dom_str}` `AsType` former"
    );
    let value_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Expr`: not a normalizable `{dom_str}` record expression"
    );
    let value_diag_label = format!("`{{Self}}` is not a normalizable `{dom_str}` expression");
    let value_diag_note = format!(
        "a `{dom_str}` expression evaluates to a canonical `{dom_str}::Value` whose items forward through the normal form"
    );

    let lifetimes = &s.lifetimes;
    let value_param_names: Vec<String> = s
        .params
        .iter()
        .filter(|p| crate::analyze::has_value_conjunct(&p.bound))
        .map(|p| p.name.to_string())
        .collect();
    let params: Vec<(Ident, TokenStream)> = s
        .params
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                translate_bound(&p.bound, BoundMode::Canonical, Some(table)),
            )
        })
        .collect();
    let decl = decls_with_lifetimes(lifetimes, &params);
    let mut names: Vec<TokenStream> = life_names(lifetimes);
    names.extend(params.iter().map(|(n, _)| quote! { #n }));
    let generics = angle(&decl);

    let as_type = app(quote! { AsType }, &names);
    let motive = app(quote! { Motive }, &names);
    let matcher = app(quote! { Matcher }, &names);
    let intro_trait = app(quote! { Intro }, &names);
    let elim_trait = app(quote! { Elim }, &names);
    let canonical_trait = app(quote! { Value }, &names);
    let term_trait = app(quote! { Term }, &names);
    let value_trait = app(quote! { Expr }, &names);
    let iface_ref = app(quote! { Interface }, &names);

    let oriented_where_preds: Vec<TokenStream> = s
        .where_preds
        .iter()
        .map(|wp| flip_canonical_is_def_eq(wp, &value_param_names))
        .collect();
    let user_obligs: Vec<Oblig> =
        match user_where_obligs(&oriented_where_preds, BoundMode::RawValue, Some(table)) {
            Ok(obligs) => obligs,
            Err(e) => return e.into_compile_error(),
        };
    let user_where = where_ts(&user_obligs);

    let i_ident = Ident::new("I", Span::call_site());
    let mut data_unbounded_pairs: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, b)| {
            let ub = if has_maybe_sized(b) {
                quote! { ?Sized }
            } else {
                TokenStream::new()
            };
            (n.clone(), ub)
        })
        .collect();
    data_unbounded_pairs.push((i_ident.clone(), TokenStream::new()));
    let data_unbounded_decl = decls_with_lifetimes(lifetimes, &data_unbounded_pairs);
    let data_unbounded_head = impl_head(&data_unbounded_decl);

    let mut data_unbounded_i_pairs = params.clone();
    data_unbounded_i_pairs.push((i_ident.clone(), TokenStream::new()));
    let data_unbounded_i_decl = decls_with_lifetimes(lifetimes, &data_unbounded_i_pairs);
    let data_unbounded_i_head = impl_head(&data_unbounded_i_decl);

    let mut iface_value_args: Vec<TokenStream> = names.clone();
    for item in &s.items {
        if let StructItem::Type {
            name: iname,
            generics: igen,
            bound,
            ..
        } = item
        {
            if igen.is_empty()
                && !bound.is_empty()
                && (crate::analyze::has_value_conjunct(bound)
                    || crate::analyze::has_of_type_conjunct(bound))
            {
                let strong_b =
                    rewrite_self_to(&translate_bound(bound, BoundMode::RawValue, Some(table)), &i_ident);
                iface_value_args.push(quote! { #iname: #strong_b });
            }
        }
    }
    let iface_value_ref = app(quote! { Interface }, &iface_value_args);

    let mut data_weak_iface_pairs = params.clone();
    data_weak_iface_pairs.push((i_ident.clone(), iface_ref.clone()));
    let data_weak_iface_decl = decls_with_lifetimes(lifetimes, &data_weak_iface_pairs);
    let data_weak_iface_head = impl_head(&data_weak_iface_decl);

    let mut data_iface_pairs = params.clone();
    data_iface_pairs.push((i_ident.clone(), iface_value_ref));
    let data_iface_decl = decls_with_lifetimes(lifetimes, &data_iface_pairs);
    let data_iface_head = impl_head(&data_iface_decl);

    let mut data_names: Vec<TokenStream> = names.clone();
    data_names.push(quote! { #i_ident });
    let data_app = app(quote! { Data }, &data_names);
    let data_phantom = if lifetimes.is_empty() && params.is_empty() {
        TokenStream::new()
    } else {
        let mut phantom_names: Vec<TokenStream> = life_phantoms(lifetimes);
        phantom_names.extend(params.iter().map(|(n, _)| quote! { #n }));
        phantom_names.push(quote! { #i_ident });
        quote! { , ::core::marker::PhantomData<(#(::core::marker::PhantomData<fn() -> #phantom_names>),*)> }
    };

    let mut formation_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    formation_phantoms.extend(params.iter().map(|(n, _)| quote! { #n }));
    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "data carriers",
        abi::EXPR_KIND_ZSTRUCT,
        lifetimes,
        &params,
        &[],
        &formation_phantoms,
        &user_where,
        table,
    );

    let config = data::DataConfig {
        dom_span: dom.span(),
        generics: &generics,
        decl: &decl,
        names: &names,
        data_unbounded_decl: &data_unbounded_decl,
        data_app: &data_app,
        data_phantom: &data_phantom,
        data_unbounded_head: &data_unbounded_head,
        data_unbounded_i_head: &data_unbounded_i_head,
        data_weak_iface_head: &data_weak_iface_head,
        data_iface_head: &data_iface_head,
        as_type: &as_type,
        intro_trait: &intro_trait,
        canonical_trait: &canonical_trait,
        user_where: &user_where,
        items: &s.items,
        table,
    };
    let intro = data::emit_intro_mod(&config);
    let elim = elim::emit_elim_mod(&elim::ElimConfig {
        dom_str: &dom_str,
        lifetimes,
        params: &params,
        generics: &generics,
        motive: &motive,
        matcher: &matcher,
        intro_trait: &intro_trait,
        elim_trait: &elim_trait,
        iface_ref: &iface_ref,
        data_app: &data_app,
        as_type: &as_type,
        user_where: &user_where,
    });
    let conv = data::emit_conv_mod(&config);

    let canon_items: Vec<TokenStream> = s
        .items
        .iter()
        .map(|i| items::struct_item_decl(i, table))
        .collect();
    let canonical_decl = quote_spanned! { dom.span() =>
        #[doc = "Evaluated canonical normal-form records, carrying all record items and runtime methods."]
        #[diagnostic::on_unimplemented(
            message = #canon_diag_msg,
            label = #canon_diag_label,
            note = #canon_diag_note
        )]
        pub trait Value #generics :
            Dtt::Value + #elim_trait + HasEval<__NF = Self> + formation::Gate #user_where
        {
            #(#canon_items)*
        }
    };
    let forward = data::emit_forward_impl(&config);

    let term_id = Ident::new("__Term", Span::call_site());
    let term_blanket_entries: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((
            term_id.clone(),
            quote! { InferType<Type: IsDefEq<#as_type>> },
        )))
        .collect();
    let term_blanket_decl = decls_with_lifetimes(lifetimes, &term_blanket_entries);

    let value_items: Vec<TokenStream> = s
        .items
        .iter()
        .filter(|i| items::is_value_item(i))
        .map(|i| items::struct_item_decl(i, table))
        .collect();
    let mut value_forward_items: Vec<TokenStream> = Vec::new();
    for i in &s.items {
        match items::struct_item_value_forward(i, &canonical_trait) {
            Ok(t) => value_forward_items.push(t),
            Err((span, msg)) => return crate::diagnostics::compile_error(span, &msg),
        }
    }

    let value_blanket_entries: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((
            term_id.clone(),
            quote! { #term_trait + HasEval<__NF: #canonical_trait> },
        )))
        .collect();
    let value_blanket_decl = decls_with_lifetimes(lifetimes, &value_blanket_entries);

    let term_value = quote_spanned! { dom.span() =>
        #[doc = "Pure syntactic well-typed record terms (no evaluation bound on `Self`)."]
        #[diagnostic::on_unimplemented(
            message = #term_diag_msg,
            label = #term_diag_label,
            note = #term_diag_note
        )]
        pub trait Term #generics : Dtt::Term + InferType<Type: IsDefEq<#as_type>> #user_where {}

        #[doc = "The blanket witness of the syntactic record term judgement."]
        impl<#term_blanket_decl> #term_trait for #term_id #user_where {}

        #[doc = "Normalizable record expressions (forwarding items through the evaluated `Value` normal form)."]
        #[diagnostic::on_unimplemented(
            message = #value_diag_msg,
            label = #value_diag_label,
            note = #value_diag_note
        )]
        pub trait Expr #generics :
            Dtt::Expr + #term_trait + HasEval<__NF: #canonical_trait> #user_where
        {
            #(#value_items)*
        }

        #[doc = "The blanket witness of the normalizable record expression judgement."]
        impl<#value_blanket_decl> #value_trait for #term_id #user_where {
            #(#value_forward_items)*
        }
    };

    let as_dyn = dyn_trait::emit_dyn_trait(&config);

    let projections = emit_projections(
        s,
        lifetimes,
        &params,
        &names,
        &as_type,
        &term_trait,
        &value_trait,
        &canonical_trait,
        &user_where,
    );

    let module_allow = module_allow();
    let zstruct_doc = format!(
        "The {dom_str} record domain: formation, introduction, elimination, conversion, `Term`/`Expr`/`Value`, `AsDynTrait`, and field projections."
    );
    quote! {
        #[doc = #zstruct_doc]
        #module_allow
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #intro

            pub use intro::{Data, Data__CanCall, Interface, Intro};

            #elim

            pub use elim::{Elim, Matcher, Motive};

            #conv

            #canonical_decl

            #forward

            #term_value

            #as_dyn

            #(#projections)*

            #attached
        }
    }
}

/// Emit field projections for every `type` item of `s`:
/// - Non-GAT, non-`where`, non-indexed `Path::Value<...>` items get nominal
///   unbounded projection structs (`struct Field<..., R>`) implementing `Expr`,
///   `InferType` (weak on `R: Term`), and `NormalForm` (on `R: Value`).
/// - All other `type` items (unbounded, `OfType<T>`, Rust-trait-bounded, or
///   GATs) get top-level projection type aliases `pub type Field<..., D: Value, ...>`.
#[allow(clippy::too_many_arguments)]
fn emit_projections(
    s: &Zstruct,
    lifetimes: &[LifetimeParam],
    params: &[(Ident, TokenStream)],
    names: &[TokenStream],
    as_type: &TokenStream,
    term_trait: &TokenStream,
    value_trait: &TokenStream,
    canonical_trait: &TokenStream,
    user_where: &TokenStream,
) -> Vec<TokenStream> {
    let mut projections: Vec<TokenStream> = Vec::new();
    for i in &s.items {
        let StructItem::Type {
            name,
            generics: gat_generics,
            generic_args: gat_args,
            bound,
            where_clause: gat_where,
            ..
        } = i
        else {
            continue;
        };
        if gat_args.is_empty() && gat_where.is_empty() {
            if let Some(vp) = parse_value_bound(bound) {
                if vp.indices.is_empty() && !vp.positional.iter().any(mentions_self) {
                    projections.push(emit_nominal_projection(
                        name,
                        &vp,
                        lifetimes,
                        params,
                        names,
                        as_type,
                        term_trait,
                        value_trait,
                        canonical_trait,
                        user_where,
                    ));
                    continue;
                }
            }
        }
        let d_ident = Ident::new("D", Span::call_site());
        let mut proj_generics: Vec<(Ident, TokenStream)> = params.to_vec();
        let proj_doc = format!("The {name} projection.");
        if gat_args.is_empty() && gat_where.is_empty() {
            let (d_bound, rhs) = if crate::analyze::has_of_type_conjunct(bound) {
                (
                    value_trait.clone(),
                    quote! { <Eval<#d_ident> as #canonical_trait>::#name },
                )
            } else {
                (
                    canonical_trait.clone(),
                    quote! { <#d_ident as #canonical_trait>::#name },
                )
            };
            proj_generics.push((d_ident.clone(), d_bound));
            let proj_decl = decls_with_lifetimes(lifetimes, &proj_generics);
            projections.push(quote! {
                #[doc = #proj_doc]
                pub type #name<#proj_decl> #user_where = #rhs;
            });
        } else {
            proj_generics.push((d_ident.clone(), value_trait.clone()));
            let (gat_lives, gat_others) = split_generic_params(gat_generics);
            let dom_lives: Vec<TokenStream> = lifetimes
                .iter()
                .map(|l| {
                    let lt = &l.name;
                    match &l.bound {
                        None => quote! { #lt },
                        Some(b) => quote! { #lt: #b },
                    }
                })
                .collect();
            let dom_tys: Vec<TokenStream> = proj_generics
                .iter()
                .map(|(n, b)| {
                    if b.is_empty() {
                        quote! { #n }
                    } else {
                        quote! { #n: #b }
                    }
                })
                .collect();
            let d_ts = quote! { #d_ident };
            let self_map = [("Self".to_string(), d_ts)];
            let gat_others: Vec<TokenStream> = gat_others
                .into_iter()
                .map(|p| subst_idents(&p, &self_map))
                .collect();
            let mut all_params: Vec<TokenStream> = Vec::new();
            all_params.extend(dom_lives);
            all_params.extend(gat_lives);
            all_params.extend(dom_tys);
            all_params.extend(gat_others);
            let gat_arg_angle = if gat_args.is_empty() {
                TokenStream::new()
            } else {
                quote! { <#(#gat_args),*> }
            };
            let gat_where_rw = subst_idents(gat_where, &self_map);
            let merged_where = if gat_where_rw.is_empty() {
                user_where.clone()
            } else if user_where.is_empty() {
                gat_where_rw
            } else {
                let gat_preds: TokenStream = gat_where_rw.into_iter().skip(1).collect();
                quote! { #user_where, #gat_preds }
            };
            projections.push(quote! {
                #[doc = #proj_doc]
                pub type #name<#(#all_params),*> #merged_where = <#d_ident as #value_trait>::#name #gat_arg_angle;
            });
        }
    }
    projections
}

/// Emit one nominal unbounded field projection struct for a DTT `::Value` field.
#[allow(clippy::too_many_arguments)]
fn emit_nominal_projection(
    field: &Ident,
    vp: &ValuePath,
    lifetimes: &[LifetimeParam],
    params: &[(Ident, TokenStream)],
    names: &[TokenStream],
    as_type: &TokenStream,
    term_trait: &TokenStream,
    value_trait: &TokenStream,
    canonical_trait: &TokenStream,
    user_where: &TokenStream,
) -> TokenStream {
    let r_ident = Ident::new("R", Span::call_site());
    let mut unb_pairs: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    unb_pairs.push((r_ident.clone(), TokenStream::new()));
    let unb_decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let unb_head = impl_head(&unb_decl);

    let mut gen_names: Vec<TokenStream> = names.to_vec();
    gen_names.push(quote! { #r_ident });
    let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    phantoms.extend(params.iter().map(|(n, _)| quote! { #n }));
    phantoms.push(quote! { #r_ident });
    let tuple = phantom_tuple(&phantoms);
    let applied = app(quote! { #field }, &gen_names);

    let expr_params: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, b)| (n.clone(), translate_bound(b, BoundMode::RawValue, None)))
        .collect();
    let val_param_subst: Vec<(String, TokenStream)> = params
        .iter()
        .filter(|(_, b)| crate::analyze::has_value_conjunct(b))
        .map(|(n, _)| (n.to_string(), quote! { Eval<#n> }))
        .collect();
    let eval_term_trait = subst_idents(term_trait, &val_param_subst);
    let eval_value_trait = subst_idents(value_trait, &val_param_subst);
    let eval_canonical_trait = subst_idents(canonical_trait, &val_param_subst);
    let eval_user_where = subst_idents(user_where, &val_param_subst);

    let mut infer_pairs = expr_params.clone();
    infer_pairs.push((r_ident.clone(), eval_term_trait));
    let infer_decl = decls_with_lifetimes(lifetimes, &infer_pairs);
    let infer_head = impl_head(&infer_decl);

    let mut eval_pairs = expr_params;
    eval_pairs.push((r_ident.clone(), eval_value_trait));
    let eval_decl = decls_with_lifetimes(lifetimes, &eval_pairs);
    let eval_head = impl_head(&eval_decl);

    let field_dom = &vp.dom_path;
    let field_as_type = app(quote! { #field_dom::AsType }, &vp.positional);
    let proj_doc = format!("Nominal field projection `{field}`.");

    quote! {
        #[doc = #proj_doc]
        pub struct #field<#unb_decl>(::core::marker::PhantomData<fn() -> #tuple>);

        #[doc = "The nominal projection is an expression."]
        #unb_head Dtt::Expr for #applied {
            type __DttExprKind = Dtt::ExprKind::ZstructData<#as_type>;
        }

        #[doc = "Syntactic type inference on the nominal projection (no evaluation on `R`)."]
        #infer_head InferType for #applied #eval_user_where {
            type Type = #field_as_type;
        }

        #[doc = "Unconditional deep NbE evaluation of the nominal projection."]
        #eval_head HasEval for #applied #eval_user_where {
            type __NF = Eval<<Eval<#r_ident> as #eval_canonical_trait>::#field>;
        }
    }
}
