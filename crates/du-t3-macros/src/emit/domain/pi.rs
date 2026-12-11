//! Emission for `decl zfn` first-class function signatures under the
//! `Expr` + `Eval` + `HasElim<ApplyMatcher>` + `CanCall` ABI.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{Oblig, dedup_obligs};
use crate::convention::names as abi;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, impl_head, life_decls, life_names,
    life_phantoms, module_allow, phantom_tuple, ts_decls, where_ts,
};
use crate::ir::{PiSigSpec, TypeParam};
use crate::tokens::app;

/// Project `TypeParam` slice into `(Ident, TokenStream)` pairs.
fn pairs(params: &[TypeParam]) -> Vec<(Ident, TokenStream)> {
    params
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone().unwrap_or_default()))
        .collect()
}

/// Emit one `decl zfn` signature module from its lowered `PiSigSpec`,
/// optionally embedding same-block attachment adapters (`adapters`).
pub fn emit_pi(spec: &PiSigSpec, adapters: &TokenStream) -> TokenStream {
    let dom = &spec.name;
    let dom_str = dom.to_string();
    let span = spec.span;
    let lifetimes = &spec.lifetimes;
    let life_decl = life_decls(lifetimes);
    let life_generics = angle(&life_decl);
    let life_args = life_names(lifetimes);

    let type_pairs = pairs(&spec.type_params);
    let term_pairs = pairs(&spec.term_params);

    let targ_decl = decls_with_lifetimes(lifetimes, &type_pairs);
    let targ_generics = angle(&targ_decl);
    let targ_head = impl_head(&targ_decl);
    let mut all_targs: Vec<TokenStream> = life_args.clone();
    all_targs.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let term_decl = ts_decls(&term_pairs);
    let term_generics = angle(&term_decl);
    let term_names: Vec<TokenStream> = spec
        .term_params
        .iter()
        .map(|p| {
            let n = &p.name;
            quote! { #n }
        })
        .collect();

    let mut targ_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    targ_phantoms.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let formation = emit_formation_mod(
        &dom_str,
        span,
        "lambdas",
        abi::KIND_DECL_ZFN,
        lifetimes,
        &type_pairs,
        &[],
        &targ_phantoms,
        &TokenStream::new(),
    );

    let as_type = app(quote! { AsType }, &all_targs);
    let motive = app(quote! { Motive }, &all_targs);
    let matcher = app(quote! { Matcher }, &all_targs);
    let has_elim = app(quote! { HasElim }, &all_targs);
    let as_trait = app(quote! { AsTrait }, &all_targs);
    let iface_ref = app(quote! { Interface }, &all_targs);

    let input_ref = app(quote! { Input }, &life_args);
    let return_check_id = Ident::new(abi::RETURN_CHECK, span);
    let apply_as_type_id = Ident::new(abi::APPLY_AS_TYPE, span);
    let apply_motive_id = Ident::new(abi::APPLY_MOTIVE, span);
    let apply_matcher_id = Ident::new(abi::APPLY_MATCHER, span);

    let cell_decls: Vec<TokenStream> = spec
        .all_params
        .iter()
        .zip(spec.self_input_bounds.iter())
        .map(|(p, b)| {
            let bound = b.clone().unwrap_or_default();
            assoc_type_decl(&p.name, &bound, p.name.span())
        })
        .collect();

    let mut cell_eq_args: Vec<TokenStream> = life_args.clone();
    for p in &spec.all_params {
        let n = &p.name;
        cell_eq_args.push(quote! { #n = #n });
    }
    let input_eq_ref = app(quote! { Input }, &cell_eq_args);

    let ret_self = &spec.ret.self_bound;
    let raw_ret = &spec.ret.raw_bound;
    let call_ret = &spec.ret.call_bound;

    let mut rc_extra = spec.self_user_preds.clone();
    rc_extra.extend(spec.ret.self_precond_obligs.iter().cloned());
    let return_check_decl = if rc_extra.is_empty() {
        quote! {
            #[doc = "Strictly 0-generic definition-time return-type check trait."]
            pub trait #return_check_id #life_generics : #input_ref + Dtt::Eval<__DttEvalOut: #ret_self> {}
        }
    } else {
        rc_extra.push(Oblig {
            pred: quote! { Self::__DttEvalOut: #ret_self },
        });
        let rc_where = where_ts(&dedup_obligs(rc_extra));
        quote! {
            #[doc = "Strictly 0-generic definition-time return-type check trait."]
            pub trait #return_check_id #life_generics : #input_ref + Dtt::Eval #rc_where {}
        }
    };

    let apply_as_type_unbounded: Vec<(Ident, TokenStream)> = spec
        .type_params
        .iter()
        .map(|p| (p.name.clone(), TokenStream::new()))
        .collect();
    let apply_as_type_struct_decl = decls_with_lifetimes(lifetimes, &apply_as_type_unbounded);
    let apply_as_type_struct_head = impl_head(&apply_as_type_struct_decl);
    let apply_as_type_app = app(quote! { #apply_as_type_id }, &all_targs);
    let mut apply_as_type_eval_out: Vec<TokenStream> = life_args.clone();
    apply_as_type_eval_out.extend(spec.type_params.iter().map(|p| {
        let n = &p.name;
        quote! { <#n as Dtt::Eval>::__DttEvalOut }
    }));
    let apply_as_type_eval_app = app(quote! { #apply_as_type_id }, &apply_as_type_eval_out);
    let apply_as_type_struct = if all_targs.is_empty() {
        quote! { pub struct #apply_as_type_id; }
    } else {
        let tuple = phantom_tuple(&targ_phantoms);
        quote! { pub struct #apply_as_type_id<#apply_as_type_struct_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let apply_b4_preds: Vec<Oblig> = {
        let all_pairs = pairs(&spec.all_params);
        let mut out = Vec::new();
        for (_, b) in &all_pairs {
            if !b.is_empty() {
                out.extend(crate::analyze::collect_calls(b, &all_pairs));
            }
        }
        dedup_obligs(out)
    };
    let apply_b4_where = where_ts(&apply_b4_preds);
    let plain_where = where_ts(&spec.input_plain_preds);

    let i_ident = Ident::new("I", Span::call_site());
    let mut lam_pairs = type_pairs.clone();
    lam_pairs.push((i_ident.clone(), iface_ref.clone()));
    let lam_decl = decls_with_lifetimes(lifetimes, &lam_pairs);
    let mut lam_names: Vec<TokenStream> = all_targs.clone();
    lam_names.push(quote! { #i_ident });
    let lam_app = app(quote! { Lambda }, &lam_names);
    let mut lam_phantoms = targ_phantoms.clone();
    lam_phantoms.push(quote! { #i_ident });
    let lam_tuple = phantom_tuple(&lam_phantoms);
    let lam_head = impl_head(&lam_decl);

    let intro = quote! {
        #[doc = "The introduction position: the attachment interface and the lambda carrier."]
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            #[doc = "The attachment interface: maps term arguments to an attached `Expr` carrying `Input`."]
            pub trait Interface #targ_generics {
                #[doc = "The attached expression for this signature's term arguments."]
                type Apply #term_generics : #input_eq_ref + TypeCheck<#apply_as_type_app> #apply_b4_where;
            }

            #[doc = "The lambda carrier of an attached function."]
            pub struct Lambda<#lam_decl>(::core::marker::PhantomData<fn() -> #lam_tuple>);

            #[doc = "The lambda is sealed."]
            #lam_head seal::Sealed for #lam_app {}

            #[doc = "The lambda passes the gate."]
            #lam_head Gate for #lam_app {}

            #[doc = "The lambda is a canonical DeclZfn term."]
            #lam_head Dtt::IsDttTerm<Dtt::MetaKind::DeclZfn> for #lam_app {}

            #[doc = "The lambda is an expression."]
            #lam_head Dtt::Expr for #lam_app {
                type __DttExprKind = Dtt::ExprKind::PiLambda<#as_type>;
            }

            #[doc = "The lambda is already in normal form."]
            #lam_head Dtt::Eval for #lam_app {
                type __DttEvalOut = Self;
            }

            #[doc = "The lambda infers the signature type."]
            #lam_head InferType for #lam_app {
                type Type = #as_type;
            }
        }
    };

    let elim = quote! {
        #[doc = "The elimination position: the motive, the matcher record with the inlined lambda arm, and the eliminator."]
        pub mod elim {
            use super::*;

            #[doc = "The motive family over points of the signature."]
            pub trait Motive #targ_generics {
                #[doc = "The motive's value at a point."]
                type At<P: #has_elim>: Type;
            }

            #[doc = "The match arms record: the single lambda arm, at the interface witness."]
            pub trait Matcher #targ_generics {
                #[doc = "The matcher's motive."]
                type Motive: #motive;

                #[doc = "The lambda arm."]
                type Lambda<#i_ident: #iface_ref>: TypeCheck<<Self::Motive as #motive>::At<#lam_app>>;
            }

            #[doc = "The eliminator: every point of the signature eliminates."]
            pub trait HasElim #targ_generics : Sized {
                #[doc = "The eliminator's output, checked at the motive's value on Self."]
                type Elim<__M: #matcher>: TypeCheck<<__M::Motive as #motive>::At<Self>>;
            }
        }
    };

    let term_ident = Ident::new("__T", Span::call_site());
    let mut blanket_pairs = type_pairs.clone();
    blanket_pairs.push((
        term_ident.clone(),
        quote! { formation::Gate + TypeCheck<#as_type> + #has_elim + Dtt::Eval + Dtt::IsDttTerm<Dtt::MetaKind::DeclZfn> },
    ));
    let blanket_decl = decls_with_lifetimes(lifetimes, &blanket_pairs);
    let as_trait_decl = quote_spanned! { span =>
        #[doc = "The point judgement: pure 0-method blanket over gate, checking judgement, eliminator, evaluation, and DTT term marker."]
        pub trait AsTrait #targ_generics :
            formation::Gate
            + TypeCheck<#as_type>
            + #has_elim
            + Dtt::Eval
            + Dtt::IsDttTerm<Dtt::MetaKind::DeclZfn>
        {}

        #[doc = "The blanket witness of the signature point judgement."]
        impl<#blanket_decl> #as_trait for #term_ident {}
    };

    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the lambda."]
        pub mod conv {
            use super::*;

            #[doc = "The lambda eliminates to its arm at the interface witness."]
            #lam_head #has_elim for #lam_app {
                type Elim<__M: #matcher> = __M::Lambda<#i_ident>;
            }
        }
    };

    let apply_motive_app = app(quote! { #apply_motive_id }, &all_targs);
    let apply_motive_struct = if all_targs.is_empty() {
        quote! { pub struct #apply_motive_id; }
    } else {
        let tuple = phantom_tuple(&targ_phantoms);
        quote! { pub struct #apply_motive_id<#targ_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let all_pairs = pairs(&spec.all_params);
    let all_decl = decls_with_lifetimes(lifetimes, &all_pairs);
    let all_head = impl_head(&all_decl);
    let mut all_names: Vec<TokenStream> = life_args.clone();
    all_names.extend(spec.all_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));
    let mut all_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    all_phantoms.extend(spec.all_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let apply_matcher_app = app(quote! { #apply_matcher_id }, &all_names);
    let apply_matcher_struct = if all_names.is_empty() {
        quote! { pub struct #apply_matcher_id #apply_b4_where; }
    } else {
        let tuple = phantom_tuple(&all_phantoms);
        quote! { pub struct #apply_matcher_id<#all_decl>(::core::marker::PhantomData<fn() -> #tuple>) #apply_b4_where; }
    };
    let iface_apply_rhs = app(quote! { #i_ident::Apply }, &term_names);

    let f_ident = Ident::new("F", Span::call_site());
    let mut call_pairs = type_pairs;
    call_pairs.push((f_ident.clone(), as_trait.clone()));
    call_pairs.extend(term_pairs);
    let call_decl = decls_with_lifetimes(lifetimes, &call_pairs);
    let call_generics = angle(&call_decl);
    let call_head = impl_head(&call_decl);

    let mut call_names: Vec<TokenStream> = all_targs.clone();
    call_names.push(quote! { #f_ident });
    call_names.extend(term_names);

    let mut call_phantoms = targ_phantoms;
    call_phantoms.push(quote! { #f_ident });
    call_phantoms.extend(spec.term_params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let app_ref = app(quote! { App }, &call_names);
    let app_tuple = phantom_tuple(&call_phantoms);
    let can_call_ref = app(quote! { CanCall }, &call_names);

    let f_elim = quote! { <#f_ident as #has_elim>::Elim<#apply_matcher_app> };
    let mut app_eval_preds = spec.input_plain_preds.clone();
    app_eval_preds.extend(spec.ret.plain_precond_obligs.iter().cloned());
    app_eval_preds.push(Oblig {
        pred: quote! { #f_elim: Dtt::Eval<__DttEvalOut: #raw_ret> },
    });
    let app_eval_where = where_ts(&dedup_obligs(app_eval_preds));

    let type_impl = if spec.ret.returns_type {
        let mut type_preds = spec.input_plain_preds.clone();
        type_preds.push(Oblig {
            pred: quote! { Self: Dtt::Eval<__DttEvalOut: Type> },
        });
        let type_where = where_ts(&dedup_obligs(type_preds));
        quote! {
            #[doc = "A type-returning higher-order application is a `Type` whenever it evaluates to a `Type`."]
            #call_head Type for #app_ref #type_where {}
        }
    } else {
        TokenStream::new()
    };

    let can_call_supers: Vec<TokenStream> = spec
        .ret
        .preconds
        .iter()
        .map(|p| {
            let callee = &p.callee;
            app(quote! { #callee::CanCall }, &p.can_call_args)
        })
        .collect();
    let can_call_super_clause = if can_call_supers.is_empty() {
        TokenStream::new()
    } else {
        quote! { : #(#can_call_supers)+* }
    };

    let mut impl_cc_preds = spec.input_plain_preds.clone();
    impl_cc_preds.extend(spec.ret.plain_precond_obligs.iter().cloned());
    impl_cc_preds.push(Oblig {
        pred: quote! { #app_ref: Dtt::Eval<__DttEvalOut: #raw_ret> },
    });
    let impl_cc_where = where_ts(&dedup_obligs(impl_cc_preds));

    let mut call_alias_preds = vec![Oblig {
        pred: quote! { (): #can_call_ref },
    }];
    call_alias_preds.extend(spec.input_plain_preds.iter().cloned());
    let call_alias_where = where_ts(&dedup_obligs(call_alias_preds));

    let module_allow = module_allow();
    let decl_doc = format!(
        "The {dom_str} signature: uniform domain contract plus `Expr`/`Eval` `HasElim<ApplyMatcher>` + `CanCall` ABI."
    );
    quote_spanned! { span =>
        #[doc = #decl_doc]
        #module_allow
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #[doc = "The strictly 0-generic input telescope of this signature (real parameter names)."]
            pub trait Input #life_generics {
                #(#cell_decls)*
            }

            #return_check_decl

            #[doc = "Type former for the application matcher's attached expression."]
            #apply_as_type_struct

            #apply_as_type_struct_head Dtt::Expr for #apply_as_type_app {
                type __DttExprKind = Dtt::ExprKind::InternalType;
            }
            #targ_head Dtt::Eval for #apply_as_type_app {
                type __DttEvalOut = #apply_as_type_eval_app;
            }
            #targ_head Type for #apply_as_type_app {}

            #intro

            pub use intro::{Interface, Lambda};

            #elim

            pub use elim::{HasElim, Matcher, Motive};

            #as_trait_decl

            #conv

            #[doc = "Constant motive for eliminator-driven application."]
            #apply_motive_struct

            #[doc = "The application motive is an expression."]
            #targ_head Dtt::Expr for #apply_motive_app {
                type __DttExprKind = Dtt::ExprKind::Motive<#as_type>;
            }

            #targ_head #motive for #apply_motive_app {
                type At<__P: #has_elim> = #apply_as_type_app;
            }

            #[doc = "Eliminator-driven application matcher."]
            #apply_matcher_struct

            #[doc = "The application matcher is an expression."]
            #all_head Dtt::Expr for #apply_matcher_app #apply_b4_where {
                type __DttExprKind = Dtt::ExprKind::Matcher<#as_type, #apply_motive_app>;
            }

            #all_head #matcher for #apply_matcher_app #apply_b4_where {
                type Motive = #apply_motive_app;
                type Lambda<#i_ident: #iface_ref> = #iface_apply_rhs;
            }

            #[doc = "The unevaluated higher-order application expression."]
            pub struct App #call_generics (::core::marker::PhantomData<fn() -> #app_tuple>) #plain_where;

            #[doc = "The application is an expression."]
            #call_head Dtt::Expr for #app_ref #plain_where {
                type __DttExprKind = Dtt::ExprKind::PiApp<#as_type>;
            }

            #[doc = "Evaluates the higher-order application through `HasElim::Elim<ApplyMatcher>`."]
            #call_head Dtt::Eval for #app_ref #app_eval_where {
                type __DttEvalOut = <#f_elim as Dtt::Eval>::__DttEvalOut;
            }

            #type_impl

            #[doc = "The public call judgement for this signature."]
            pub trait CanCall #call_generics #can_call_super_clause #plain_where {
                #[doc = "The normalized call result."]
                type Out: #call_ret;
            }

            #[doc = "Discharges `CanCall` by evaluating `App`."]
            #call_head #can_call_ref for () #impl_cc_where {
                type Out = <#app_ref as Dtt::Eval>::__DttEvalOut;
            }

            #[doc = "The uniform higher-order call alias."]
            pub type Call #call_generics #call_alias_where = <() as #can_call_ref>::Out;

            #adapters
        }
    }
}
