//! Emission for `_block_k` (`let` compute-block modules) and `_struct_k`
//! (struct-literal `Interface` carrier modules).

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{collect_calls, dedup_obligs};
use crate::convention::names;
use crate::emit::cascade::emit_child_mod;
use crate::emit::cascade::traits::{abi_ident, scope_imports};
use crate::emit::render::{
    assoc_type_decl, decls_with_lifetimes, impl_head, life_names, life_phantoms, module_allow,
    phantom_tuple, where_ts,
};
use crate::ir::{BlockSpec, CarrierSpec, ScopeNesting};
use crate::syntax::LitItem;
use crate::tokens::app;

/// Emit one `_block_k` compute-block module from `BlockSpec`.
pub(crate) fn emit_block(spec: &BlockSpec) -> TokenStream {
    let module = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, module);

    let lifetimes = &spec.captures.lifetimes;
    let caps_pairs = spec.captures.as_pairs();
    let caps_decl = decls_with_lifetimes(lifetimes, &caps_pairs);
    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(spec.captures.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let block_items: Vec<TokenStream> = spec
        .lets
        .iter()
        .map(|l| assoc_type_decl(&l.name, &l.bound, l.span))
        .collect();
    let compute_items: Vec<TokenStream> = spec
        .lets
        .iter()
        .map(|l| {
            let n = &l.name;
            let rhs = &l.rhs;
            quote_spanned! { l.span => type #n = #rhs; }
        })
        .collect();

    let capture_def = if caps_decl.is_empty() {
        quote! { Capture }
    } else {
        quote! { Capture<#caps_decl> }
    };
    let capture_ref = app(quote! { Capture }, &cap_names);
    let compute_def = if caps_decl.is_empty() {
        quote! { ComputeBlock }
    } else {
        quote! { ComputeBlock<#caps_decl> }
    };
    let compute_ref = app(quote! { ComputeBlock }, &cap_names);

    let caps_applied = app(quote! { LocalCapture }, &cap_names);
    let local_capture_decl = if caps_decl.is_empty() {
        quote! { pub struct LocalCapture; }
    } else {
        let mut caps_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        caps_phantoms.extend(spec.captures.params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let caps_tuple = phantom_tuple(&caps_phantoms);
        quote! { pub struct LocalCapture<#caps_decl>(::core::marker::PhantomData<fn() -> #caps_tuple>); }
    };

    let head = impl_head(&caps_decl);
    let where_clause = where_ts(&spec.obligs);
    let return_ident = Ident::new(names::BLOCK_RETURN, span);
    let return_decl = assoc_type_decl(&return_ident, &spec.ret, span);
    let tail_expr = &spec.tail_expr;
    let tail_item = quote_spanned! { spec.tail_span => type #return_ident = #tail_expr; };
    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();

    let fn_id = abi_ident(names::FN_ALIAS);
    let as_term_id = abi_ident(names::AS_TERM);
    let module_doc = format!(
        "The compute block {module}: captures, let telescope, and result; callee obligations ride the where-clauses."
    );
    quote_spanned! { span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        #lint
        pub mod #module {
            #imports

            #[doc = "The context of the block: every captured ambient variable rides as a generic parameter carrying its own bound."]
            pub trait #capture_def {}

            #[doc = "The block telescope: the let-bound values, then the result."]
            pub trait #compute_def: Dtt::ComputeBlock + #capture_ref {
                #(#block_items)*

                #[doc = "The block's result."]
                #return_decl
            }

            #[doc = "The local capture record."]
            #local_capture_decl

            #[doc = "The local capture record is a `Block` expression."]
            #head Dtt::Expr for #caps_applied {
                type __DttExprKind = Dtt::ExprKind::Block<#fn_id::#as_term_id>;
            }

            #[doc = "The record is a substitution for the captures."]
            #head #capture_ref for #caps_applied {}

            #[doc = "The block: earlier let names are substituted by their right-hand sides in the where-clauses; the bodies keep their Self spellings."]
            #head #compute_ref for #caps_applied #where_clause {
                #(#compute_items)*

                #tail_item
            }

            #(#child_mods)*
        }
    }
}

/// Emit one `_struct_k` struct-literal carrier module from `CarrierSpec`.
pub(crate) fn emit_carrier(spec: &CarrierSpec) -> TokenStream {
    let module = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, module);

    let lifetimes = &spec.captures.lifetimes;
    let caps_pairs = spec.captures.as_pairs();
    let decl = decls_with_lifetimes(lifetimes, &caps_pairs);
    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(spec.captures.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let carrier = app(quote! { Carrier }, &cap_names);
    let carrier_decl = if decl.is_empty() {
        quote! { pub struct Carrier; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(spec.captures.params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let tuple = phantom_tuple(&phantoms);
        quote! { pub struct Carrier<#decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let head = impl_head(&decl);
    let dom = &spec.dom_path;
    let iface = app(quote! { #dom::Interface }, &spec.targs);
    let dom_as_type = app(quote! { #dom::AsType }, &spec.targs);
    let mut targs_obligs = Vec::new();
    for targ in &spec.targs {
        targs_obligs.extend(collect_calls(targ, &caps_pairs));
    }
    let targs_where = where_ts(&dedup_obligs(targs_obligs));
    let where_clause = where_ts(&spec.obligs);
    let items: Vec<TokenStream> = spec
        .items
        .iter()
        .map(|i| match i {
            LitItem::Type {
                name,
                generics,
                rhs,
                where_clause,
            } => quote_spanned! { name.span() => type #name #generics = #rhs #where_clause; },
            LitItem::Const { name, ty, rhs } => {
                quote_spanned! { name.span() => const #name: #ty = #rhs; }
            }
            LitItem::Fn { name, sig, body } => {
                quote_spanned! { name.span() => fn #name #sig { #body } }
            }
        })
        .collect();

    let child_mods: Vec<TokenStream> = spec.child_mods.iter().map(emit_child_mod).collect();
    let dom_str = &spec.dom_str;
    let module_doc = format!(
        "The struct literal: the carrier implements the {dom_str} interface with the literal's items."
    );
    quote_spanned! { span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        #lint
        pub mod #module {
            #imports

            #[doc = "The carrier of the literal's items."]
            #carrier_decl

            #[doc = "The carrier is a `StructCarrier` expression."]
            #head Dtt::Expr for #carrier #targs_where {
                type __DttExprKind = Dtt::ExprKind::StructCarrier<#dom_as_type>;
            }

            #[doc = "The literal's items; callee obligations ride the where-clauses."]
            #head #iface for #carrier #where_clause {
                #(#items)*
            }

            #(#child_mods)*
        }
    }
}
