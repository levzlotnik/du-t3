//! `Expr` + `Eval` + `CanCall` emission for standalone `zfn`, `_match_k`,
//! `_block_k`, and `_struct_k`.

mod carrier;
mod match_;
mod traits;

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{Oblig, dedup_obligs};
use crate::convention::names;
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, impl_head_spanned, life_names, life_phantoms,
    module_allow, phantom_tuple, where_ts,
};
use crate::ir::{CascadeBody, CascadeSpec, ChildMod, HoleSpec};
use crate::tokens::app;

/// Emit one child helper module (`_match_k`, `_block_k`, or `_struct_k`).
pub(crate) fn emit_child_mod(child: &ChildMod) -> TokenStream {
    match child {
        ChildMod::Match(m) => match_::emit_match_capture(m),
        ChildMod::Block(b) => carrier::emit_block(b),
        ChildMod::Carrier(c) => carrier::emit_carrier(c),
    }
}

/// Emit one standalone `zfn` module from `CascadeSpec`, optionally embedding
/// same-block attachment adapters (`adapters`).
pub fn emit_zfn(spec: &CascadeSpec, adapters: &TokenStream) -> TokenStream {
    let attrs = &spec.attrs;
    let name = &spec.name;
    let span = spec.span;
    let lint = module_allow();
    let scope_imports = traits::scope_imports(&spec.nesting, name);
    let use_items: Vec<TokenStream> = spec.uses.iter().map(|u| quote! { use #u; }).collect();

    let lifetimes = &spec.telescope.lifetimes;
    let pairs = spec.telescope.as_pairs();
    let decl = decls_with_lifetimes(lifetimes, &pairs);
    let generics = angle(&decl);
    let head = impl_head(&decl);
    let life_args = life_names(lifetimes);

    let mut arg_names: Vec<TokenStream> = life_args.clone();
    arg_names.extend(spec.telescope.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let as_term_id = traits::abi_ident(names::AS_TERM);
    let app_id = traits::abi_ident(names::APP);
    let can_call_id = traits::abi_ident(names::CAN_CALL);
    let call_id = traits::abi_ident(names::CALL);

    let app_ref = app(quote! { #app_id }, &arg_names);
    let can_call_ref = app(quote! { #can_call_id }, &arg_names);
    let plain_where = where_ts(&spec.input_plain_preds);

    let app_decl = if arg_names.is_empty() {
        quote! { pub struct #app_id #plain_where; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(spec.telescope.params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct #app_id #generics (::core::marker::PhantomData<fn() -> #tuple>) #plain_where; }
    };

    let raw_ret = &spec.ret.raw_bound;
    let call_ret = &spec.ret.call_bound;

    let (eval_impl, return_check_items, top_match_mod) = match &spec.body {
        CascadeBody::Direct {
            span: bspan,
            expr,
            obligs,
        } => {
            let mut all_preds = spec.input_plain_preds.clone();
            all_preds.extend(obligs.iter().cloned());
            let body_where = where_ts(&dedup_obligs(all_preds));
            let bhead = impl_head_spanned(&decl, *bspan);

            let mut ret_check_trait_preds = spec.input_plain_preds.clone();
            ret_check_trait_preds.extend(spec.ret.plain_precond_obligs.iter().cloned());
            let ret_check_trait_where = where_ts(&dedup_obligs(ret_check_trait_preds));
            let ret_check_ref = app(quote! { _ReturnCheck }, &arg_names);

            let ev = quote_spanned! { *bspan =>
                #[doc = "Evaluates this application expression to its direct body."]
                #bhead Dtt::Eval for #app_ref #body_where {
                    type __DttEvalOut = #expr;
                }
            };
            let rc = quote_spanned! { *bspan =>
                #[doc(hidden)]
                pub trait _ReturnCheck #generics : Dtt::ReturnCheck #ret_check_trait_where {
                    type _Ret: #raw_ret;
                }

                #[doc(hidden)]
                #bhead #ret_check_ref for #app_ref #body_where {
                    type _Ret = #expr;
                }
            };
            (ev, rc, TokenStream::new())
        }
        CascadeBody::Match {
            span: mspan,
            scrut_expr,
            dom_has_elim,
            matcher_args,
            obligs,
            match_mod,
        } => {
            let mod_ident = &match_mod.mod_name;
            let matcher_app = app(quote! { #mod_ident::Matcher }, matcher_args);
            let elim = quote! { <#scrut_expr as #dom_has_elim>::Elim<#matcher_app> };
            let mut all_preds = spec.input_plain_preds.clone();
            all_preds.extend(spec.ret.plain_precond_obligs.iter().cloned());
            all_preds.extend(obligs.iter().cloned());
            all_preds.push(Oblig {
                pred: quote! { #elim: Dtt::Eval<__DttEvalOut: #raw_ret> },
            });
            let body_where = where_ts(&dedup_obligs(all_preds));
            let mhead = impl_head_spanned(&decl, *mspan);
            let ev = quote_spanned! { *mspan =>
                #[doc = "Evaluates this application expression through its match capture."]
                #mhead Dtt::Eval for #app_ref #body_where {
                    type __DttEvalOut = <#elim as Dtt::Eval>::__DttEvalOut;
                }
            };
            let mm = match_::emit_match_capture(match_mod);
            (ev, TokenStream::new(), mm)
        }
    };

    let type_impl = if spec.ret.returns_type {
        let mut type_preds = spec.input_plain_preds.clone();
        type_preds.push(Oblig {
            pred: quote! { Self: Dtt::Eval<__DttEvalOut: Type> },
        });
        let type_where = where_ts(&dedup_obligs(type_preds));
        quote! {
            #[doc = "A type-returning application is a `Type` whenever it evaluates to a `Type`."]
            #head Type for #app_ref #type_where {}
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
        quote! { : Dtt::CanCall }
    } else {
        quote! { : Dtt::CanCall + #(#can_call_supers)+* }
    };

    let mut impl_cc_preds = spec.input_plain_preds.clone();
    impl_cc_preds.extend(spec.ret.plain_precond_obligs.iter().cloned());
    impl_cc_preds.push(Oblig {
        pred: quote! { #app_ref: Dtt::Eval<__DttEvalOut: #raw_ret> },
    });
    let impl_cc_where = where_ts(&dedup_obligs(impl_cc_preds));

    let mut call_preds = vec![Oblig {
        pred: quote! { (): #can_call_ref },
    }];
    call_preds.extend(spec.input_plain_preds.iter().cloned());
    let call_where = where_ts(&dedup_obligs(call_preds));

    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();
    let holes_mod = emit_holes_mod(&spec.holes);
    let module_doc = format!(
        "The {name} clause-function: lowered into the Expr/Eval + CanCall ABI."
    );

    quote_spanned! { span =>
        #attrs
        #[doc = #module_doc]
        #lint
        pub mod #name {
            #scope_imports
            #(#use_items)*

            #[doc = "Zero-generic term token for attaching this function to `decl zfn` signatures."]
            pub struct #as_term_id;

            #[doc = "The function term token is an expression."]
            impl Dtt::Expr for #as_term_id {
                type __DttExprKind = Dtt::ExprKind::Zfn;
            }

            #[doc = "The unevaluated application expression."]
            #app_decl

            #[doc = "The application is an expression."]
            #head Dtt::Expr for #app_ref #plain_where {
                type __DttExprKind = Dtt::ExprKind::ZfnApp<#as_term_id>;
            }

            #eval_impl

            #return_check_items

            #type_impl

            #[doc = "The public call judgement (body-internal calls never appear here)."]
            pub trait #can_call_id #generics #can_call_super_clause #plain_where {
                #[doc = "The normalized call result."]
                type Out: #call_ret;
            }

            #[doc = "Discharges `CanCall` by evaluating `App`."]
            #head #can_call_ref for () #impl_cc_where {
                type Out = <#app_ref as Dtt::Eval>::__DttEvalOut;
            }

            #[doc = "The public call alias."]
            pub type #call_id #generics #call_where = <() as #can_call_ref>::Out;

            #top_match_mod

            #(#child_mods)*

            #holes_mod

            #adapters
        }
    }
}

/// Emit `pub mod holes { ... }` when a `zfn` contains one or more `?name` holes.
fn emit_holes_mod(holes: &[HoleSpec]) -> TokenStream {
    if holes.is_empty() {
        return TokenStream::new();
    }
    let holes_id = traits::abi_ident(names::HOLES_MOD);
    let lint = module_allow();
    let hole_mods: Vec<TokenStream> = holes.iter().map(emit_one_hole).collect();
    quote! {
        #[doc = "Named typed holes declared in this function."]
        #[doc(hidden)]
        #lint
        pub mod #holes_id {
            #(#hole_mods)*
        }
    }
}

/// Emit one `pub mod <name> { pub struct Hole<...>(...); impl Dtt::Expr ... }`
/// hole carrier inside `pub mod holes`.
fn emit_one_hole(hole: &HoleSpec) -> TokenStream {
    let name = &hole.name;
    let span = hole.span;
    let hole_id = Ident::new(names::HOLE_STRUCT, span);
    let lifetimes = &hole.captures.lifetimes;
    let pairs = hole.captures.as_pairs();
    let decl = decls_with_lifetimes(lifetimes, &pairs);
    let head = impl_head_spanned(&decl, span);
    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(hole.captures.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));
    let hole_app = app(quote! { #hole_id }, &cap_names);
    let where_clause = where_ts(&hole.obligs);
    let struct_def = if cap_names.is_empty() {
        quote_spanned! { span => pub struct #hole_id #where_clause; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(hole.captures.params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let tuple = phantom_tuple(&phantoms);
        quote_spanned! { span =>
            pub struct #hole_id<#decl>(::core::marker::PhantomData<fn() -> #tuple>) #where_clause;
        }
    };
    let doc = format!("Named typed hole `?{name}`.");
    let fn_id = traits::abi_ident(names::FN_ALIAS);
    let as_term_id = traits::abi_ident(names::AS_TERM);
    let enclosing = &hole.enclosing;
    quote_spanned! { span =>
        #[doc = #doc]
        pub mod #name {
            #[allow(unused_imports)]
            use super::super::*;
            #[allow(unused_imports)]
            use super::super as #fn_id;

            #[doc = #doc]
            #struct_def

            #[doc = "The named typed hole is an expression."]
            #head Dtt::Expr for #hole_app #where_clause {
                type __DttExprKind = Dtt::ExprKind::Hole<super::super::#as_term_id, #enclosing>;
            }
        }
    }
}
