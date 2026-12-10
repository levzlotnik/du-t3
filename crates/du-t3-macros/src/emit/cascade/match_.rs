//! `_match_k` emission: stripped input telescope, `ImplCompute`, `Domain`,
//! `InDomain`, zero-generic `DomainAsType`, unbounded `Arm*` carriers, `Motive`,
//! `Matcher` (providing real `E0046` exhaustiveness directly on computation),
//! `=> !` impossible arms, optional definition-time ATB check, and `Call`.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{dedup_obligs, Oblig};
use crate::convention::names;
use crate::emit::cascade::emit_child_mod;
use crate::emit::cascade::traits::{abi_ident, pin_decls, pin_eqs, pin_wf_obligs, scope_imports};
use crate::emit::meta::meta_const;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, impl_head, impl_head_spanned, life_decls,
    life_names, life_phantoms, module_allow, phantom_tuple, ts_decls, where_ts,
};
use crate::ir::{ArmBody, MatchCaptureSpec, ScopeNesting, ScrutAtbCheck};
use crate::tokens::app;

/// Emit one `_match_k` capture module from `MatchCaptureSpec`.
pub(crate) fn emit_match_capture(spec: &MatchCaptureSpec) -> TokenStream {
    let mod_name = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, mod_name);
    let meta = meta_const(span, &spec.meta);

    let lifetimes = &spec.input_telescope.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let input_pairs = spec.input_telescope.as_pairs();
    let input_decl = decls_with_lifetimes(lifetimes, &input_pairs);
    let input_generics = angle(&input_decl);

    let mut all_names: Vec<TokenStream> = life_args.clone();
    all_names.extend(spec.input_telescope.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let mut dom_eqs: Vec<TokenStream> = life_args.clone();
    dom_eqs.extend(spec.input_telescope.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n = #n }
    }));
    dom_eqs.extend(pin_eqs(&spec.ret.preconds));

    let input_ref = app(quote! { Input }, &life_args);
    let impl_compute_ref = app(quote! { ImplCompute }, &life_args);
    let domain_ref = app(quote! { Domain }, &life_args);
    let domain_eq_ref = app(quote! { Domain }, &dom_eqs);
    let in_domain_ref = app(quote! { InDomain }, &all_names);

    let input_types: Vec<TokenStream> = spec
        .input_telescope
        .params
        .iter()
        .zip(spec.self_input_bounds.iter())
        .map(|(p, b)| {
            let bound = b.clone().unwrap_or_default();
            assoc_type_decl(&p.name, &bound, p.name.span())
        })
        .collect();

    let plain_where = where_ts(&spec.input_plain_preds);

    let mut in_domain_obligs = spec.input_plain_preds.clone();
    in_domain_obligs.extend(pin_wf_obligs(&spec.ret.preconds));
    let in_domain_where = where_ts(&dedup_obligs(in_domain_obligs));

    let d_ident = Ident::new("__D", Span::call_site());
    let mut in_domain_impl_pairs = input_pairs.clone();
    in_domain_impl_pairs.push((d_ident.clone(), domain_eq_ref.clone()));
    let in_domain_impl_head = impl_head(&decls_with_lifetimes(lifetimes, &in_domain_impl_pairs));

    let domain_as_type_id = abi_ident(names::DOMAIN_AS_TYPE);
    let pins = pin_decls(&spec.ret.preconds);
    let ret_self = &spec.ret.self_bound;

    let mut arm_items = TokenStream::new();
    let mut matcher_arms = TokenStream::new();

    for arm in &spec.arms {
        let arm_struct = &arm.arm_struct_name;

        let mut struct_unbounded: Vec<(Ident, TokenStream)> = Vec::new();
        for c in &arm.arm_captures {
            struct_unbounded.push((c.name.clone(), TokenStream::new()));
        }
        for (fname, _) in &arm.fields {
            struct_unbounded.push((fname.clone(), TokenStream::new()));
        }
        for ih in &arm.ih_names {
            struct_unbounded.push((ih.clone(), TokenStream::new()));
        }
        let struct_decl = decls_with_lifetimes(lifetimes, &struct_unbounded);
        let struct_head = impl_head_spanned(&struct_decl, arm.span);

        let mut arm_arg_names: Vec<TokenStream> = life_args.clone();
        arm_arg_names.extend(struct_unbounded.iter().map(|(n, _)| quote! { #n }));
        let arm_app = app(quote! { #arm_struct }, &arm_arg_names);

        let mut impl_pairs: Vec<(Ident, TokenStream)> = Vec::new();
        for c in &arm.arm_captures {
            impl_pairs.push((c.name.clone(), c.bound.clone().unwrap_or_default()));
        }
        for (fname, fbound) in &arm.fields {
            impl_pairs.push((fname.clone(), fbound.clone()));
        }
        for ih in &arm.ih_names {
            impl_pairs.push((ih.clone(), quote! { TypeCheck<DomainAsType> }));
        }
        let impl_decl = decls_with_lifetimes(lifetimes, &impl_pairs);
        let arm_impl_head = impl_head_spanned(&impl_decl, arm.span);

        if arm.first_for_ctor {
            let struct_def = if arm_arg_names.is_empty() {
                quote_spanned! { arm.span => pub struct #arm_struct; }
            } else {
                let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
                phantoms.extend(struct_unbounded.iter().map(|(n, _)| quote! { #n }));
                let tuple = phantom_tuple(&phantoms);
                quote_spanned! { arm.span =>
                    pub struct #arm_struct<#struct_decl>(::core::marker::PhantomData<fn() -> #tuple>);
                }
            };
            arm_items.extend(quote_spanned! { arm.span =>
                #[doc = "The arm carrier record."]
                #struct_def

                #struct_head InferType for #arm_app {
                    type Type = DomainAsType;
                }
            });

            let mut gat_params: Vec<TokenStream> = arm
                .matcher_fields
                .iter()
                .map(|(n, b)| quote! { #n: #b })
                .collect();
            for ih in &arm.ih_names {
                gat_params.push(quote! { #ih: TypeCheck<DomainAsType> });
            }
            let gat_decl = if gat_params.is_empty() {
                TokenStream::new()
            } else {
                quote! { <#(#gat_params),*> }
            };
            let ctor_name = &arm.ctor_name;
            matcher_arms.extend(quote_spanned! { arm.span =>
                type #ctor_name #gat_decl = #arm_app;
            });
        }

        let input_assigns: Vec<TokenStream> = arm
            .input_assigns
            .iter()
            .map(|(n, expr)| quote! { type #n = #expr; })
            .collect();
        let mut input_obligs = spec.input_plain_preds.clone();
        input_obligs.extend(arm.restored_where.iter().cloned());
        let arm_input_where = where_ts(&dedup_obligs(input_obligs.clone()));

        arm_items.extend(quote_spanned! { arm.span =>
            #arm_impl_head #input_ref for #arm_app #arm_input_where {
                #(#input_assigns)*
            }
        });

        if let ArmBody::Compute {
            rhs_span,
            expr,
            obligs,
            precond_assigns,
        } = &arm.body
        {
            let mut compute_obligs = input_obligs.clone();
            compute_obligs.extend(obligs.iter().cloned());
            let compute_where = where_ts(&dedup_obligs(compute_obligs));
            let pin_items: Vec<TokenStream> = precond_assigns
                .iter()
                .map(|(n, b)| quote! { type #n = #b; })
                .collect();
            let ret_item = quote_spanned! { *rhs_span => type _Ret = #expr; };

            let mut dom_obligs = input_obligs;
            dom_obligs.push(Oblig {
                pred: quote! { Self: #impl_compute_ref },
            });
            let dom_where = where_ts(&dedup_obligs(dom_obligs));
            let dom_pins: Vec<TokenStream> = spec
                .ret
                .preconds
                .iter()
                .map(|p| {
                    let pn = &p.name;
                    quote! { type #pn = <Self as #impl_compute_ref>::#pn; }
                })
                .collect();

            arm_items.extend(quote_spanned! { arm.span =>
                #arm_impl_head #impl_compute_ref for #arm_app #compute_where {
                    #(#pin_items)*
                    #ret_item
                }

                #arm_impl_head #domain_ref for #arm_app #dom_where {
                    #(#dom_pins)*
                    type Out = <Self as #impl_compute_ref>::_Ret;
                }
            });
        }
    }

    let cap_pairs: Vec<(Ident, TokenStream)> = spec
        .captures
        .iter()
        .map(|c| (c.name.clone(), c.bound.clone().unwrap_or_default()))
        .collect();
    let cap_unbounded: Vec<(Ident, TokenStream)> = spec
        .captures
        .iter()
        .map(|c| (c.name.clone(), TokenStream::new()))
        .collect();
    let cap_impl_decl = decls_with_lifetimes(lifetimes, &cap_pairs);
    let cap_impl_head = impl_head(&cap_impl_decl);
    let cap_struct_decl = decls_with_lifetimes(lifetimes, &cap_unbounded);
    let mut cap_names: Vec<TokenStream> = life_args.clone();
    cap_names.extend(spec.captures.iter().map(|c| {
        let n = &c.name;
        quote! { #n }
    }));
    let matcher_app = app(quote! { Matcher }, &cap_names);

    let idx_params: Vec<(Ident, Ident, TokenStream)> = spec
        .dom_indices
        .iter()
        .map(|idx| {
            let collides = spec.captures.iter().any(|c| c.name == idx.name);
            let gen_name = if collides {
                format_ident!("__Idx_{}", idx.name)
            } else {
                idx.name.clone()
            };
            (idx.name.clone(), gen_name, idx.bound.clone().unwrap_or_default())
        })
        .collect();

    let mut motive_struct_pairs = cap_unbounded.clone();
    for (_, gen_name, _) in &idx_params {
        motive_struct_pairs.push((gen_name.clone(), TokenStream::new()));
    }
    let motive_struct_decl = decls_with_lifetimes(lifetimes, &motive_struct_pairs);
    let mut motive_impl_pairs = cap_pairs;
    for (_, gen_name, bound) in &idx_params {
        motive_impl_pairs.push((gen_name.clone(), bound.clone()));
    }
    let motive_impl_decl = decls_with_lifetimes(lifetimes, &motive_impl_pairs);
    let motive_impl_head = impl_head(&motive_impl_decl);
    let mut motive_names: Vec<TokenStream> = cap_names.clone();
    motive_names.extend(idx_params.iter().map(|(_, g, _)| quote! { #g }));
    let motive_app = app(quote! { Motive }, &motive_names);

    let motive_struct_def = if motive_names.is_empty() {
        quote! { pub struct Motive; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(motive_struct_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct Motive<#motive_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let matcher_struct_def = if cap_names.is_empty() {
        quote! { pub struct Matcher; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(cap_unbounded.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct Matcher<#cap_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let dom_path = &spec.dom_path;
    let dom_motive = app(quote! { #dom_path::Motive }, &spec.dom_params);
    let dom_matcher = app(quote! { #dom_path::Matcher }, &spec.dom_params);
    let dom_has_elim_base = app(quote! { #dom_path::HasElim }, &spec.dom_params);

    let has_elim_at_self_idx = if idx_params.is_empty() {
        dom_has_elim_base.clone()
    } else {
        let mut args = spec.dom_params.clone();
        for (orig_name, _, _) in &idx_params {
            args.push(quote! { #orig_name = Self::#orig_name });
        }
        app(quote! { #dom_path::HasElim }, &args)
    };

    let motive_idx_items: Vec<TokenStream> = idx_params
        .iter()
        .map(|(orig_name, gen_name, _)| quote! { type #orig_name = #gen_name; })
        .collect();

    let at_binder = {
        let mut s = String::from("__At");
        while motive_impl_pairs.iter().any(|(n, _)| n == &s) {
            s.push('_');
        }
        Ident::new(&s, span)
    };

    let matcher_motive_item = if idx_params.is_empty() {
        quote! { type Motive = #motive_app; }
    } else {
        let idx_decl_pairs: Vec<(Ident, TokenStream)> = idx_params
            .iter()
            .map(|(_, g, b)| (g.clone(), b.clone()))
            .collect();
        let idx_decl_ts = ts_decls(&idx_decl_pairs);
        quote! { type Motive<#idx_decl_ts> = #motive_app; }
    };

    let scrut = &spec.scrut_param;
    let elim_expr = quote! { <#scrut as #dom_has_elim_base>::Elim<#matcher_app> };
    let mut call_obligs = vec![Oblig {
        pred: quote! { #elim_expr: #domain_ref },
    }];
    call_obligs.extend(spec.input_plain_preds.iter().cloned());
    let call_where = where_ts(&dedup_obligs(call_obligs));

    let scrut_atb_check = spec
        .scrut_atb_check
        .as_ref()
        .map(emit_scrut_atb_check)
        .unwrap_or_default();

    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();

    quote_spanned! { span =>
        #[doc = "The match capture module: arms, motive, complete matcher, and call alias."]
        #[doc(hidden)]
        #lint
        pub mod #mod_name {
            #imports

            #meta

            #[doc = "The stripped capture telescope."]
            pub trait Input #life_generics {
                #(#input_types)*
            }

            #[doc = "The arm computation trait."]
            pub trait ImplCompute #life_generics : #input_ref {
                #pins
                #[doc = "The arm's computed result."]
                type _Ret: #ret_self;
            }

            #[doc = "The arm domain trait."]
            pub trait Domain #life_generics : #input_ref {
                #pins
                #[doc = "The arm's result."]
                type Out: #ret_self;
            }

            #[doc = "The positional arm domain judgement."]
            pub trait InDomain #input_generics : #domain_eq_ref #in_domain_where {}

            #in_domain_impl_head #in_domain_ref for #d_ident #in_domain_where {}

            #[doc = "The constant motive result type former."]
            pub struct #domain_as_type_id;

            impl Type for #domain_as_type_id {}

            #arm_items

            #[doc = "The motive family."]
            #motive_struct_def

            #motive_impl_head #dom_motive for #motive_app #plain_where {
                #(#motive_idx_items)*
                type At<#at_binder: #has_elim_at_self_idx> = DomainAsType;
            }

            #[doc = "The match-arms record; omitting any constructor fails here with E0046."]
            #matcher_struct_def

            #cap_impl_head #dom_matcher for #matcher_app #plain_where {
                #matcher_motive_item
                #matcher_arms
            }

            #[doc = "The match call alias."]
            pub type Call #input_generics #call_where = <#elim_expr as #domain_ref>::Out;

            #scrut_atb_check

            #(#child_mods)*
        }
    }
}

/// Emit the definition-time scrutinee ATB check helper.
fn emit_scrut_atb_check(chk: &ScrutAtbCheck) -> TokenStream {
    let assert_pairs = chk.assert_telescope.as_pairs();
    let assert_decl = decls_with_lifetimes(&chk.assert_telescope.lifetimes, &assert_pairs);
    let check_pairs = chk.check_telescope.as_pairs();
    let check_decl = decls_with_lifetimes(&chk.check_telescope.lifetimes, &check_pairs);
    let check_where = where_ts(&chk.check_where);
    let call_args = &chk.check_call_args;
    quote! {
        #[doc(hidden)]
        pub fn _assert_scrut<#assert_decl>() {}

        #[doc(hidden)]
        pub fn _scrut_atb_check<#check_decl>() #check_where {
            _assert_scrut::<#(#call_args),*>();
        }
    }
}
