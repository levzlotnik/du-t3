//! Pi signature (`decl zfn`) emitter under the `#15 + flip_value_eq` ABI:
//! emits `formation::{AsType, Gate}`, `intro::{__Arg_k, __ApplyWhere, Interface, Intro, Lambda}`,
//! `Canonical`, `Term`, `Value`, `App`, `App__CanCall`, `App__LocalEval`, and `HasEval`.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::cancall::{bridge_param_arg, lower_cancall_expr};
use crate::analyze::{
    BoundMode, Oblig, bound_implies_has_eval, canonical_field_bound, dedup_obligs, subst_idents,
    translate_bound, translate_where_pred,
};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, life_names, life_phantoms, module_allow, phantom_tuple,
    where_ts,
};
use crate::ir::{DomainIndexTable, RetKind};
use crate::lower::ret::{index_where_preds, parse_ret_spec, ret_canon_bound_for_cancall};
use crate::syntax::DeclZfn;
use crate::tokens::{app, path_ts};

/// Substitute bare index identifiers inside a bound without clobbering
/// associated-type labels (`N = ...` or `N: ...`).
fn subst_idx_in_bound(ts: &TokenStream, map: &[(String, TokenStream)]) -> TokenStream {
    let mut cur = ts.clone();
    for (k, repl) in map {
        cur = crate::analyze::subst_param_with_indices(&cur, k, repl, None, &[]);
    }
    cur
}

/// Emit the full Pi signature module for one `decl zfn` item.
pub fn emit_decl_zfn(d: &DeclZfn, table: &DomainIndexTable) -> TokenStream {
    let attrs = &d.attrs;
    let name = &d.name;
    let span = name.span();
    let lint = module_allow();

    let dom_str = name.to_string();
    let canon_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Canonical`: not a canonical Pi point of the `{dom_str}` signature"
    );
    let canon_diag_label = format!("`{{Self}}` is not a canonical `{dom_str}` Pi point");
    let canon_diag_note = format!(
        "canonical `{dom_str}` points are exactly the sealed lambda carriers of the `{dom_str}` signature"
    );
    let term_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Term`: not a syntactically well-typed `{dom_str}` Pi term"
    );
    let term_diag_label = format!("`{{Self}}` is not a syntactic `{dom_str}` Pi term");
    let term_diag_note = format!(
        "a `{dom_str}` Pi term is an `Expr`-color witness inferring the `{dom_str}` `AsType` former"
    );
    let value_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Value`: not a computable `{dom_str}` Pi term"
    );
    let value_diag_label = format!("`{{Self}}` is not a computable `{dom_str}` Pi point");
    let value_diag_note = format!(
        "a `{dom_str}` value evaluates to a canonical Pi point encapsulating its interface witness"
    );
    let seal_diag_msg = format!(
        "`{{Self}}` cannot implement the `Sealed` trait of the `{dom_str}` domain: DTT domains are closed to external implementors"
    );
    let seal_diag_label = format!("`Sealed` is closed to types outside the `{dom_str}` domain");
    let seal_diag_note = format!(
        "only the `{dom_str}` signature's own lambda carriers are `Sealed`, preserving the DTT closed-world invariant"
    );

    let lifetimes = &d.lifetimes;
    let life_args = life_names(lifetimes);
    let targ_raw: Vec<(Ident, TokenStream)> = d
        .targs
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let idx_raw: Vec<(Ident, TokenStream)> = d
        .indices
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let iarg_raw: Vec<(Ident, TokenStream)> = d
        .iargs
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();

    let targ_unb: Vec<(Ident, TokenStream)> = targ_raw
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let targ_typed: Vec<(Ident, TokenStream)> = targ_raw
        .iter()
        .map(|(n, b)| (n.clone(), translate_bound(b, BoundMode::Verbatim, Some(table))))
        .collect();
    let targ_nf: Vec<(Ident, TokenStream)> = targ_raw
        .iter()
        .map(|(n, _)| (n.clone(), quote! { HasEval }))
        .collect();

    let targ_unb_decl = decls_with_lifetimes(lifetimes, &targ_unb);
    let targ_typed_decl = decls_with_lifetimes(lifetimes, &targ_typed);
    let targ_generics = angle(&targ_typed_decl);
    let _ = targ_unb_decl;

    let mut targ_names: Vec<TokenStream> = life_args.clone();
    targ_names.extend(targ_raw.iter().map(|(n, _)| quote! { #n }));

    let mut all_unb = targ_unb.clone();
    let mut all_typed = targ_typed.clone();
    let mut all_nf = targ_nf.clone();
    for (n, b) in &idx_raw {
        all_unb.push((n.clone(), TokenStream::new()));
        all_typed.push((n.clone(), translate_bound(b, BoundMode::Verbatim, Some(table))));
        all_nf.push((n.clone(), quote! { HasEval }));
    }
    let all_unb_decl = decls_with_lifetimes(lifetimes, &all_unb);
    let all_typed_decl = decls_with_lifetimes(lifetimes, &all_typed);
    let all_nf_decl = decls_with_lifetimes(lifetimes, &all_nf);
    let all_unb_head = impl_head(&all_unb_decl);
    let all_typed_head = impl_head(&all_typed_decl);
    let all_nf_head = impl_head(&all_nf_decl);

    let mut all_names: Vec<TokenStream> = life_args.clone();
    all_names.extend(all_unb.iter().map(|(n, _)| quote! { #n }));
    let mut all_nf_args: Vec<TokenStream> = life_args.clone();
    all_nf_args.extend(all_unb.iter().map(|(n, _)| quote! { Eval<#n> }));

    let as_type_app = app(quote! { AsType }, &all_names);
    let as_type_nf = app(quote! { AsType }, &all_nf_args);
    let as_type_def = if all_unb_decl.is_empty() {
        quote! { pub struct AsType; }
    } else {
        let mut ph = life_phantoms(lifetimes);
        ph.extend(all_unb.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { pub struct AsType<#all_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let mut as_type_self_args = targ_names.clone();
    for (n, _) in &idx_raw {
        as_type_self_args.push(quote! { Self::#n });
    }
    let as_type_self = app(quote! { AsType }, &as_type_self_args);

    let mut unit_args: Vec<TokenStream> = Vec::new();
    for _ in lifetimes {
        unit_args.push(quote! { 'static });
    }
    for _ in &all_unb {
        unit_args.push(quote! { Unit::AsType });
    }
    let as_type_unit = app(quote! { AsType }, &unit_args);

    let user_where_val: Vec<Oblig> = d
        .where_preds
        .iter()
        .map(|wp| Oblig {
            pred: translate_where_pred(wp, BoundMode::Verbatim, Some(table)),
        })
        .collect();
    let user_where_ts = where_ts(&dedup_obligs(user_where_val.clone()));

    let mut all_ambient: Vec<(Ident, TokenStream)> = targ_raw.clone();
    all_ambient.extend(idx_raw.clone());
    all_ambient.extend(iarg_raw.clone());

    let idx_self_map: Vec<(String, TokenStream)> = idx_raw
        .iter()
        .map(|(n, _)| (n.to_string(), quote! { Self::#n }))
        .collect();

    let ret_spec = parse_ret_spec(&d.ret, table);
    if matches!(ret_spec.kind, RetKind::Other) {
        return compile_error(span, "du_t3::program!: unsupported `decl zfn` return bound");
    }

    let eval_subj = quote! { Dtt::Evaluator };

    let mut apply_where_ccs: Vec<TokenStream> = Vec::new();
    let apply_out_bound = match &ret_spec.kind {
        RetKind::Value(info) => {
            let dp = &info.dom_path;
            let mut args: Vec<TokenStream> = info
                .positional
                .iter()
                .map(|p| subst_idents(p, &idx_self_map))
                .collect();
            for idx in &info.indices {
                let iname = &idx.name;
                let iv = subst_idents(&idx.value, &idx_self_map);
                if idx.uses_def_eq {
                    let _ = lower_cancall_expr(
                        &iv,
                        &eval_subj,
                        true,
                        &all_ambient,
                        None,
                        table,
                        &mut apply_where_ccs,
                    );
                    args.push(quote! { #iname: IsDefEq<#iv> });
                } else {
                    args.push(quote! { #iname = #iv });
                }
            }
            app(quote! { #dp::Term }, &args)
        }
        RetKind::OfType(t) => {
            let t_self = subst_idents(t, &idx_self_map);
            let _ = lower_cancall_expr(
                &t_self,
                &eval_subj,
                true,
                &all_ambient,
                None,
                table,
                &mut apply_where_ccs,
            );
            quote! { InferType<Type: IsDefEq<#t_self>> }
        }
        RetKind::Type => quote! { Type },
        RetKind::Other => unreachable!(),
    };

    let self_id = Ident::new("Self", span);
    let iarg_canon_for_carrier: Vec<(Ident, TokenStream)> = iarg_raw
        .iter()
        .map(|(n, b)| {
            let bs = subst_idx_in_bound(b, &idx_self_map);
            (n.clone(), canonical_field_bound(&self_id, &bs, Some(table)))
        })
        .collect();
    let iarg_canon_pairs: Vec<(Ident, TokenStream)> = iarg_raw
        .iter()
        .map(|(n, b)| {
            let bs = subst_idx_in_bound(b, &idx_self_map);
            (n.clone(), canonical_field_bound(n, &bs, Some(table)))
        })
        .collect();

    let mut arg_carrier_items: Vec<TokenStream> = Vec::new();
    let mut apply_gat_params: Vec<TokenStream> = Vec::new();
    let mut apply_where_params: Vec<(Ident, TokenStream)> = targ_typed.clone();
    let mut apply_where_args: Vec<TokenStream> = targ_names.clone();

    if idx_raw.is_empty() {
        let mut prev_arg_decls: Vec<(Ident, TokenStream)> = targ_typed.clone();
        let mut prev_arg_names: Vec<TokenStream> = targ_names.clone();
        for (k, (aname, abound_self)) in iarg_canon_for_carrier.iter().enumerate() {
            let carrier_id = format_ident!("{}{}", abi::PI_ARG_PREFIX, k);
            let carrier_decl = decls_with_lifetimes(lifetimes, &prev_arg_decls);
            let carrier_gen = angle(&carrier_decl);
            let carrier_ref = app(quote! { #carrier_id }, &prev_arg_names);

            let mut blank_pairs = prev_arg_decls.clone();
            let x_id = Ident::new("__X", Span::call_site());
            let x_bound = canonical_field_bound(&x_id, &subst_idents(&iarg_raw[k].1, &idx_self_map), Some(table));
            blank_pairs.push((x_id.clone(), x_bound));
            let blank_decl = decls_with_lifetimes(lifetimes, &blank_pairs);
            let blank_head = impl_head(&blank_decl);

            let super_clause = if abound_self.is_empty() {
                quote! { : Dtt::PiArg }
            } else {
                quote! { : Dtt::PiArg + #abound_self }
            };
            arg_carrier_items.push(quote! {
                #[doc = "Uniform argument bound carrier for cross-crate `impl zfn` attachments."]
                pub trait #carrier_id #carrier_gen #super_clause {}
                #blank_head #carrier_ref for #x_id {}
            });

            apply_gat_params.push(quote! { #aname: #carrier_ref });
            prev_arg_decls.push((aname.clone(), carrier_ref.clone()));
            prev_arg_names.push(quote! { #aname });
            apply_where_params.push((aname.clone(), carrier_ref));
            apply_where_args.push(quote! { #aname });
        }

        let aw_id = Ident::new(abi::PI_APPLY_WHERE, span);
        let aw_decl = decls_with_lifetimes(lifetimes, &apply_where_params);
        let aw_gen = angle(&aw_decl);
        let aw_head = impl_head(&aw_decl);
        let aw_ref = app(quote! { #aw_id }, &apply_where_args);
        let aw_supers = if apply_where_ccs.is_empty() {
            quote! { Dtt::PiApplyWhere }
        } else {
            quote! { Dtt::PiApplyWhere #(+ #apply_where_ccs)* }
        };
        let aw_impl_where = if apply_where_ccs.is_empty() {
            user_where_ts.clone()
        } else {
            let mut obs = user_where_val.clone();
            obs.push(Oblig {
                pred: quote! { Self: #(#apply_where_ccs)+* },
            });
            where_ts(&dedup_obligs(obs))
        };
        arg_carrier_items.push(quote! {
            #[doc = "Uniform `Apply` precondition carrier for cross-crate `impl zfn` attachments."]
            pub trait #aw_id #aw_gen : #aw_supers #user_where_ts {}
            #aw_head #aw_ref for Dtt::Evaluator #aw_impl_where {}
        });
    } else {
        for (aname, abound) in &iarg_canon_pairs {
            if abound.is_empty() {
                apply_gat_params.push(quote! { #aname });
            } else {
                apply_gat_params.push(quote! { #aname: #abound });
            }
        }
    }

    let apply_where_clause = if idx_raw.is_empty() {
        let aw_id = Ident::new(abi::PI_APPLY_WHERE, span);
        let aw_ref = app(quote! { #aw_id }, &apply_where_args);
        quote! { where Dtt::Evaluator: #aw_ref }
    } else if apply_where_ccs.is_empty() {
        TokenStream::new()
    } else {
        quote! { where Dtt::Evaluator: #(#apply_where_ccs)+* }
    };

    let idx_assoc_decls: Vec<TokenStream> = idx_raw
        .iter()
        .map(|(n, b)| {
            let vb = translate_bound(b, BoundMode::Verbatim, Some(table));
            if vb.is_empty() {
                quote! { type #n; }
            } else {
                quote! { type #n: #vb; }
            }
        })
        .collect();

    let iface_ref = app(quote! { Interface }, &targ_names);
    let intro_ref = app(quote! { Intro }, &targ_names);
    let canon_ref = app(quote! { Canonical }, &targ_names);
    let term_ref = app(quote! { Term }, &targ_names);
    let value_ref = app(quote! { Value }, &targ_names);

    let i_id = Ident::new("__I", span);
    let mut lam_unb = targ_unb.clone();
    lam_unb.push((i_id.clone(), TokenStream::new()));
    let lam_unb_decl = decls_with_lifetimes(lifetimes, &lam_unb);
    let lam_unb_head = impl_head(&lam_unb_decl);
    let mut lam_typed = targ_typed.clone();
    lam_typed.push((i_id.clone(), iface_ref.clone()));
    let lam_typed_decl = decls_with_lifetimes(lifetimes, &lam_typed);
    let lam_typed_head = impl_head(&lam_typed_decl);
    let mut lam_names = targ_names.clone();
    lam_names.push(quote! { #i_id });
    let lam_id = Ident::new(abi::PI_LAMBDA, span);
    let apply_id = Ident::new(abi::PI_APPLY, span);
    let pi_iface_assoc_id = Ident::new(abi::PI_INTERFACE_ASSOC, span);
    let lam_app = app(quote! { #lam_id }, &lam_names);
    let mut lam_ph = life_phantoms(lifetimes);
    lam_ph.extend(lam_unb.iter().map(|(n, _)| quote! { #n }));
    let lam_tuple = phantom_tuple(&lam_ph);

    let mut lam_as_type_args = targ_names.clone();
    let mut lam_intro_assigns = Vec::new();
    for (n, _) in &idx_raw {
        lam_as_type_args.push(quote! { #i_id::#n });
        lam_intro_assigns.push(quote! { type #n = #i_id::#n; });
    }
    let lam_as_type = app(quote! { AsType }, &lam_as_type_args);

    let mut pi_iface_args = targ_names.clone();
    for (n, _) in &idx_raw {
        pi_iface_args.push(quote! { #n = Self::#n });
    }
    let pi_iface_bound = app(quote! { Interface }, &pi_iface_args);

    let x_id = Ident::new("__X", span);
    let mut x_as_type_args = targ_names.clone();
    for (n, _) in &idx_raw {
        x_as_type_args.push(quote! { <#x_id as #intro_ref>::#n });
    }
    let x_as_type = app(quote! { AsType }, &x_as_type_args);

    let (term_items, value_items) = if idx_raw.is_empty() {
        let mut t_blank = targ_typed.clone();
        t_blank.push((x_id.clone(), quote! { InferType<Type: IsDefEq<#as_type_app>> }));
        let t_blank_head = impl_head(&decls_with_lifetimes(lifetimes, &t_blank));

        let mut v_blank = targ_typed.clone();
        v_blank.push((
            x_id.clone(),
            quote! { #term_ref + HasEval<__NF: #canon_ref> },
        ));
        let v_blank_head = impl_head(&decls_with_lifetimes(lifetimes, &v_blank));

        (
            quote! {
                #[doc = "`Expr`-color Pi term judgement."]
                #[diagnostic::on_unimplemented(
                    message = #term_diag_msg,
                    label = #term_diag_label,
                    note = #term_diag_note
                )]
                pub trait Term #targ_generics : Dtt::Term + InferType<Type: IsDefEq<#as_type_app>> {}
                #t_blank_head #term_ref for #x_id {}
            },
            quote! {
                #[doc = "`Value`-color Pi judgement."]
                #[diagnostic::on_unimplemented(
                    message = #value_diag_msg,
                    label = #value_diag_label,
                    note = #value_diag_note
                )]
                pub trait Value #targ_generics : Dtt::Value + #term_ref + HasEval<__NF: #canon_ref> {}
                #v_blank_head #value_ref for #x_id {}
            },
        )
    } else {
        let mut t_blank = targ_typed.clone();
        t_blank.push((
            x_id.clone(),
            quote! { #intro_ref + InferType<Type: IsDefEq<#x_as_type>> },
        ));
        let t_blank_head = impl_head(&decls_with_lifetimes(lifetimes, &t_blank));

        let mut term_flipped_self = targ_names.clone();
        let mut term_flipped_x = targ_names.clone();
        let mut canon_eq_self = targ_names.clone();
        let mut canon_eq_x = targ_names.clone();
        for (n, b) in &idx_raw {
            if bound_implies_has_eval(b) {
                term_flipped_self.push(quote! { #n: IsDefEq<<Eval<Self> as #intro_ref>::#n> });
                term_flipped_x.push(quote! { #n: IsDefEq<<Eval<#x_id> as #intro_ref>::#n> });
            } else {
                canon_eq_self.push(quote! { #n = Self::#n });
                canon_eq_x.push(quote! { #n = #x_id::#n });
            }
        }
        let term_f_self = app(quote! { Term }, &term_flipped_self);
        let term_f_x = app(quote! { Term }, &term_flipped_x);
        let canon_e_self = app(quote! { Canonical }, &canon_eq_self);
        let canon_e_x = app(quote! { Canonical }, &canon_eq_x);

        let mut v_blank = targ_typed.clone();
        v_blank.push((x_id.clone(), quote! { #term_f_x + HasEval<__NF: #canon_e_x> }));
        let v_blank_head = impl_head(&decls_with_lifetimes(lifetimes, &v_blank));

        (
            quote! {
                #[doc = "`Expr`-color indexed Pi term judgement."]
                #[diagnostic::on_unimplemented(
                    message = #term_diag_msg,
                    label = #term_diag_label,
                    note = #term_diag_note
                )]
                pub trait Term #targ_generics : Dtt::Term + #intro_ref + InferType<Type: IsDefEq<#as_type_self>> {}
                #t_blank_head #term_ref for #x_id {}
            },
            quote! {
                #[doc = "`Value`-color indexed Pi judgement (`flip_value_eq`)."]
                #[diagnostic::on_unimplemented(
                    message = #value_diag_msg,
                    label = #value_diag_label,
                    note = #value_diag_note
                )]
                pub trait Value #targ_generics : Dtt::Value + #term_f_self + HasEval<__NF: #canon_e_self> {}
                #v_blank_head #value_ref for #x_id {}
            },
        )
    };

    let f_id = Ident::new("__F", span);
    let idx_f_map: Vec<(String, TokenStream)> = idx_raw
        .iter()
        .map(|(n, _)| (n.to_string(), quote! { #f_id::#n }))
        .collect();
    let idx_eval_f_map: Vec<(String, TokenStream)> = idx_raw
        .iter()
        .map(|(n, _)| (n.to_string(), quote! { <Eval<#f_id> as #intro_ref>::#n }))
        .collect();

    let mut app_unb = targ_unb.clone();
    app_unb.push((f_id.clone(), TokenStream::new()));
    for (n, _) in &iarg_raw {
        app_unb.push((n.clone(), TokenStream::new()));
    }
    let app_unb_decl = decls_with_lifetimes(lifetimes, &app_unb);
    let app_unb_head = impl_head(&app_unb_decl);
    let mut app_names = targ_names.clone();
    app_names.push(quote! { #f_id });
    app_names.extend(iarg_raw.iter().map(|(n, _)| quote! { #n }));
    let app_struct_app = app(quote! { App }, &app_names);
    let mut app_ph = life_phantoms(lifetimes);
    app_ph.extend(app_unb.iter().map(|(n, _)| quote! { #n }));
    let app_tuple = phantom_tuple(&app_ph);

    let mut app_weak = targ_typed.clone();
    app_weak.push((f_id.clone(), term_ref.clone()));
    for (n, b) in &iarg_raw {
        let bf = subst_idx_in_bound(b, &idx_f_map);
        let mode = if matches!(&ret_spec.kind, RetKind::OfType(t) if crate::analyze::token_occurs(&n.to_string(), t)) {
            BoundMode::Verbatim
        } else {
            BoundMode::Weak
        };
        app_weak.push((n.clone(), translate_bound(&bf, mode, Some(table))));
    }
    let app_weak_head = impl_head(&decls_with_lifetimes(lifetimes, &app_weak));

    let mut app_infer_obligs = Vec::new();
    let ret_f_ts = subst_idx_in_bound(&d.ret, &idx_f_map);
    let ret_spec_f = parse_ret_spec(&ret_f_ts, table);
    let mut infer_ambient = targ_raw.clone();
    infer_ambient.push((f_id.clone(), term_ref.clone()));
    infer_ambient.extend(iarg_raw.clone());
    if let RetKind::Value(info) = &ret_spec_f.kind {
        app_infer_obligs.extend(index_where_preds(info, &infer_ambient, false, None, table));
    }
    let app_infer_where = where_ts(&dedup_obligs(app_infer_obligs));

    let app_infer_and_intro = match &ret_spec_f.kind {
        RetKind::Value(info) => {
            let dp = &info.dom_path;
            let as_type = app(quote! { #dp::AsType }, &info.as_type_args);
            let intro_impl = if info.is_indexed {
                let ip = app(quote! { #dp::Intro }, &info.positional);
                let assigns: Vec<TokenStream> = info
                    .indices
                    .iter()
                    .map(|idx| {
                        let iname = &idx.name;
                        let iv = &idx.value;
                        quote! { type #iname = #iv; }
                    })
                    .collect();
                quote! {
                    #app_weak_head #ip for #app_struct_app #app_infer_where {
                        #(#assigns)*
                    }
                }
            } else {
                TokenStream::new()
            };
            quote! {
                #app_weak_head InferType for #app_struct_app #app_infer_where {
                    type Type = #as_type;
                }
                #intro_impl
            }
        }
        RetKind::OfType(t) => quote! {
            #app_weak_head InferType for #app_struct_app #app_infer_where {
                type Type = #t;
            }
        },
        RetKind::Type => TokenStream::new(),
        RetKind::Other => unreachable!(),
    };

    let mut cc_pairs = targ_typed.clone();
    cc_pairs.push((f_id.clone(), canon_ref.clone()));
    for (n, b) in &iarg_raw {
        let bf = subst_idx_in_bound(b, &idx_f_map);
        cc_pairs.push((n.clone(), canonical_field_bound(n, &bf, Some(table))));
    }
    let cc_decl = decls_with_lifetimes(lifetimes, &cc_pairs);
    let cc_generics = angle(&cc_decl);
    let cc_head = impl_head(&cc_decl);
    let cc_ref = app(quote! { App__CanCall }, &app_names);

    let out_id = Ident::new(abi::OUT_ASSOC, span);
    let out_self_proj = quote! { <Self as #cc_ref>::#out_id };
    let mut cc_supers: Vec<TokenStream> = Vec::new();
    let cc_out_bound = ret_canon_bound_for_cancall(
        &ret_spec_f,
        &out_self_proj,
        &infer_ambient,
        None,
        table,
        &mut cc_supers,
    );
    let cc_super_chain = if cc_supers.is_empty() {
        quote! { Dtt::CanCompute }
    } else {
        quote! { Dtt::CanCompute #(+ #cc_supers)* }
    };

    let iarg_names_ts: Vec<TokenStream> = iarg_raw.iter().map(|(n, _)| quote! { #n }).collect();
    let apply_proj = quote! {
        <<#f_id as #canon_ref>::#pi_iface_assoc_id as #iface_ref>::#apply_id<#(#iarg_names_ts),*>
    };

    let mut cc_impl_obligs: Vec<Oblig> = Vec::new();
    if !cc_supers.is_empty() {
        cc_impl_obligs.push(Oblig {
            pred: quote! { Self: #(#cc_supers)+* },
        });
    }
    match &ret_spec_f.kind {
        RetKind::OfType(t) => {
            cc_impl_obligs.push(Oblig {
                pred: quote! { #apply_proj: HasEval },
            });
            cc_impl_obligs.push(Oblig {
                pred: quote! { Eval<#apply_proj>: OfType<#t> + HasEval<__NF = Eval<#apply_proj>> },
            });
        }
        RetKind::Value(_) => {
            cc_impl_obligs.push(Oblig {
                pred: quote! { #apply_proj: HasEval<__NF: #cc_out_bound> },
            });
        }
        RetKind::Type => {
            cc_impl_obligs.push(Oblig {
                pred: quote! { #apply_proj: HasEval<__NF: Type> },
            });
        }
        RetKind::Other => unreachable!(),
    }
    let cc_impl_where = where_ts(&dedup_obligs(cc_impl_obligs));

    let mut le_params: Vec<TokenStream> = life_args.clone();
    le_params.push(quote! { __E: #cc_ref });
    for (n, b) in &cc_pairs {
        if b.is_empty() {
            le_params.push(quote! { #n });
        } else {
            le_params.push(quote! { #n: #b });
        }
    }

    let mut val_pairs = targ_typed.clone();
    val_pairs.push((f_id.clone(), value_ref.clone()));
    for (n, b) in &iarg_raw {
        let bf = subst_idx_in_bound(b, &idx_eval_f_map);
        val_pairs.push((n.clone(), translate_bound(&bf, BoundMode::Verbatim, Some(table))));
    }
    let val_head = impl_head(&decls_with_lifetimes(lifetimes, &val_pairs));
    let mut bridged_app_args = targ_names.clone();
    bridged_app_args.push(quote! { Eval<#f_id> });
    for (n, b) in &iarg_raw {
        bridged_app_args.push(bridge_param_arg(n, b));
    }
    let cc_bridged = app(quote! { App__CanCall }, &bridged_app_args);

    let out_decl = if cc_out_bound.is_empty() {
        quote! { type #out_id; }
    } else {
        quote! { type #out_id: #cc_out_bound; }
    };

    let type_impl_for_app = if matches!(ret_spec_f.kind, RetKind::Type) {
        quote! {
            #val_head Type for #app_struct_app
            where
                Dtt::Evaluator: #cc_bridged,
            {}
        }
    } else {
        TokenStream::new()
    };

    let _ = path_ts;
    quote_spanned! { span =>
        #attrs
        #lint
        pub mod #name {
            #[allow(unused_imports)]
            use super::*;

            #[doc = "Formation position: `AsType` and private seal `Gate`."]
            pub mod formation {
                #[allow(unused_imports)]
                use super::*;

                pub(super) mod seal {
                    #[doc = "Private seal preventing external forging of `Canonical`."]
                    #[diagnostic::on_unimplemented(
                        message = #seal_diag_msg,
                        label = #seal_diag_label,
                        note = #seal_diag_note
                    )]
                    pub trait Sealed {}
                }

                #[doc = "Sealed gate required by `Canonical`."]
                pub trait Gate: seal::Sealed {}
                impl<__T: seal::Sealed> Gate for __T {}

                #[doc = "The Pi type former."]
                #as_type_def

                #all_unb_head Dtt::Expr for #as_type_app {
                    type __DttExprKind = Dtt::ExprKind::Pi;
                }
                #all_nf_head HasEval for #as_type_app {
                    type __NF = #as_type_nf;
                }
                #all_typed_head Type for #as_type_app #user_where_ts {}
            }
            pub use formation::{AsType, Gate};

            #[doc = "Introduction position: `Interface`, `Intro`, and sealed `Lambda`."]
            pub mod intro {
                #[allow(unused_imports)]
                use super::formation::seal;
                #[allow(unused_imports)]
                use super::*;

                #(#arg_carrier_items)*

                #[doc = "Open Pi witness trait (`Canonical` inputs, `Expr`-color output)."]
                pub trait Interface #targ_generics : Dtt::PiInterface + Dtt::Expr #user_where_ts {
                    #(#idx_assoc_decls)*

                    #[doc = "Apply this Pi witness to canonical arguments."]
                    type #apply_id<#(#apply_gat_params),*>: #apply_out_bound #apply_where_clause;
                }

                #[doc = "Syntactic introduction judgement."]
                pub trait Intro #targ_generics : Dtt::Intro + InferType<Type = #as_type_self> #user_where_ts {
                    #(#idx_assoc_decls)*
                }

                #[doc = "Sealed canonical lambda carrier."]
                pub struct #lam_id<#lam_unb_decl>(::core::marker::PhantomData<fn() -> #lam_tuple>);

                #lam_unb_head Dtt::Expr for #lam_app {
                    type __DttExprKind = Dtt::ExprKind::PiLambda<#as_type_unit>;
                }
                #lam_typed_head InferType for #lam_app #user_where_ts {
                    type Type = #lam_as_type;
                }
                #lam_typed_head #intro_ref for #lam_app #user_where_ts {
                    #(#lam_intro_assigns)*
                }
                #lam_typed_head HasEval for #lam_app #user_where_ts {
                    type __NF = Self;
                }
                #lam_typed_head seal::Sealed for #lam_app #user_where_ts {}
            }
            pub use intro::{Interface, Intro, #lam_id};

            #[doc = "Sealed canonical Pi point encapsulating its `Interface` witness."]
            #[diagnostic::on_unimplemented(
                message = #canon_diag_msg,
                label = #canon_diag_label,
                note = #canon_diag_note
            )]
            pub trait Canonical #targ_generics :
                Dtt::Canonical + #intro_ref + HasEval<__NF = Self> + Gate #user_where_ts
            {
                #[doc = "The underlying `Interface` witness of this canonical lambda."]
                type #pi_iface_assoc_id: #pi_iface_bound;
            }
            #lam_typed_head #canon_ref for #lam_app #user_where_ts {
                type #pi_iface_assoc_id = #i_id;
            }

            #term_items

            #value_items

            #[doc = "Positive `Expr`: Pi application."]
            pub struct App<#app_unb_decl>(::core::marker::PhantomData<fn() -> #app_tuple>);

            #app_unb_head Dtt::Expr for #app_struct_app {
                type __DttExprKind = Dtt::ExprKind::PiApp<#as_type_unit>;
            }

            #app_infer_and_intro

            #[doc = "Canonical-headed computation trait for Pi application."]
            #[diagnostic::on_unimplemented(
                message = "cannot evaluate Pi application",
                label = "`{Self}` does not satisfy `App__CanCall`",
                note = "check that the function argument is a canonical Pi point and that every argument inhabits its declared bound"
            )]
            pub trait App__CanCall #cc_generics : #cc_super_chain #user_where_ts {
                #[doc = "Evaluated canonical output of Pi application."]
                #out_decl
            }

            #[doc = "Local projection alias for Pi application."]
            pub type App__LocalEval<#(#le_params),*> = <__E as #cc_ref>::#out_id;

            #cc_head #cc_ref for Dtt::Evaluator #cc_impl_where {
                type #out_id = Eval<#apply_proj>;
            }

            #val_head HasEval for #app_struct_app
            where
                Dtt::Evaluator: #cc_bridged,
            {
                type __NF = <Dtt::Evaluator as #cc_bridged>::#out_id;
            }

            #type_impl_for_app
        }
    }
}
