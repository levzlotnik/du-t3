//! Emission for `_block_k` (`Block` + `Block__CanCall` + `Block__LocalEval`)
//! and `_struct_k` (struct-literal `Interface` carrier modules).

use proc_macro2::{Ident, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::cancall::bridge_param_arg;
use crate::analyze::{BoundMode, Oblig, canonical_field_bound, dedup_obligs, translate_bound};
use crate::convention::names;
use crate::emit::cascade::emit_child_mod;
use crate::emit::cascade::traits::{abi_ident, scope_imports};
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, impl_head_spanned, life_names, life_phantoms,
    module_allow, phantom_tuple, where_ts,
};
use crate::ir::{BlockSpec, CarrierSpec, DomainIndexTable, RetKind, ScopeNesting};
use crate::lower::ret::index_where_preds;
use crate::syntax::LitItem;
use crate::tokens::app;

/// Emit one `_block_k` compute-block module (`Block` + `Block__CanCall` +
/// `Block__LocalEval`).
pub(crate) fn emit_block(spec: &BlockSpec, table: &DomainIndexTable) -> TokenStream {
    let module = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, module);

    let lifetimes = &spec.captures.lifetimes;
    let raw_pairs = spec.captures.as_pairs();
    let unb_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let unb_decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let unb_head = impl_head(&unb_decl);

    let block_context: TokenStream = raw_pairs.iter().map(|(_, bb)| bb.clone()).collect();
    let mut earlier_weak: Vec<Ident> = Vec::new();
    let weak_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| {
            let bridged = crate::analyze::bridge_dep_positional(b, &earlier_weak);
            let mode = if crate::analyze::has_value_conjunct(b)
                && crate::emit::cascade::occurs_bare(n, &block_context)
            {
                earlier_weak.push(n.clone());
                BoundMode::RawValue
            } else {
                BoundMode::Weak
            };
            (n.clone(), translate_bound(&bridged, mode, Some(table)))
        })
        .collect();
    let weak_decl = decls_with_lifetimes(lifetimes, &weak_pairs);
    let weak_head = impl_head(&weak_decl);

    let mut earlier_val: Vec<Ident> = Vec::new();
    let val_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| {
            let bridged = crate::analyze::bridge_dep_positional(b, &earlier_val);
            if crate::analyze::has_value_conjunct(b) {
                earlier_val.push(n.clone());
            }
            (n.clone(), translate_bound(&bridged, BoundMode::RawValue, Some(table)))
        })
        .collect();
    let val_decl = decls_with_lifetimes(lifetimes, &val_pairs);
    let val_head = impl_head(&val_decl);

    let canon_pairs: Vec<(Ident, TokenStream)> = raw_pairs
        .iter()
        .map(|(n, b)| (n.clone(), canonical_field_bound(n, b, Some(table))))
        .collect();
    let canon_decl = decls_with_lifetimes(lifetimes, &canon_pairs);
    let canon_generics = angle(&canon_decl);
    let canon_head = impl_head(&canon_decl);

    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(raw_pairs.iter().map(|(n, _)| quote! { #n }));

    let mut bridged_caps: Vec<TokenStream> = life_names(lifetimes);
    bridged_caps.extend(raw_pairs.iter().map(|(n, b)| bridge_param_arg(n, b)));

    let block_app = app(quote! { Block }, &cap_names);
    let block_struct_def = if unb_decl.is_empty() {
        quote! { #[doc(hidden)] pub struct Block; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(raw_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { #[doc(hidden)] pub struct Block<#unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let cc_ref = app(quote! { Block__CanCall }, &cap_names);
    let cc_bridged = app(quote! { Block__CanCall }, &bridged_caps);

    let out_id = Ident::new(names::BLOCK_OUT_ASSOC, span);
    let ret_canon_bound = &spec.ret_canon_bound;
    let trait_extra_where = where_ts(&spec.extra_obligs);

    let mut non_rigid_decls: Vec<TokenStream> = Vec::new();
    let mut non_rigid_assigns: Vec<TokenStream> = Vec::new();
    let max_layer = spec.lets.iter().filter_map(|l| l.layer).max();
    let num_layers = max_layer.map_or(0, |m| m + 1);
    let mut layers: Vec<Vec<&crate::ir::LetBinding>> = vec![Vec::new(); num_layers];
    for l in &spec.lets {
        if let Some(d) = l.layer {
            layers[d].push(l);
        } else {
            let n = &l.name;
            let b = &l.canon_bound;
            let rhs = &l.canon_rhs;
            let assoc_decl = if b.is_empty() {
                quote_spanned! { l.span => type #n; }
            } else {
                quote_spanned! { l.span => type #n: #b; }
            };
            non_rigid_decls.push(assoc_decl);
            non_rigid_assigns.push(quote_spanned! { l.span => type #n = #rhs; });
        }
    }

    let mut let_step_items: Vec<TokenStream> = Vec::with_capacity(num_layers);
    let mut seen_supers: Vec<String> = Vec::new();
    let mut prev_step: Option<TokenStream> = None;
    for (lvl, group) in layers.iter().enumerate() {
        if group.is_empty() {
            continue;
        }
        let step_id = quote::format_ident!("_Let_{lvl}");
        let step_ref = app(quote! { #step_id }, &cap_names);
        let mut step_supers: Vec<TokenStream> = Vec::new();
        step_supers.push(quote! { Dtt::ComputeBlockLayer });
        if let Some(prev) = &prev_step {
            step_supers.push(prev.clone());
        }
        let mut decls: Vec<TokenStream> = Vec::with_capacity(group.len());
        let mut assigns: Vec<TokenStream> = Vec::with_capacity(group.len());
        for l in group {
            let n = &l.name;
            let b = &l.canon_bound;
            let rhs = &l.canon_rhs;
            let assoc_decl = if b.is_empty() {
                quote_spanned! { l.span => type #n; }
            } else {
                quote_spanned! { l.span => type #n: #b; }
            };
            decls.push(assoc_decl);
            assigns.push(quote_spanned! { l.span => type #n = #rhs; });
            for s in &l.supertraits {
                let key = s.to_string();
                if !seen_supers.contains(&key) {
                    seen_supers.push(key);
                    step_supers.push(s.clone());
                }
            }
        }
        let mut step_impl_obligs: Vec<Oblig> = Vec::new();
        let non_base: Vec<TokenStream> = step_supers
            .iter()
            .filter(|s| {
                let ks = s.to_string();
                ks != "Dtt :: CanCompute" && ks != "Dtt :: ComputeBlockLayer"
            })
            .cloned()
            .collect();
        if !non_base.is_empty() {
            step_impl_obligs.push(Oblig {
                pred: quote! { Self: #(#non_base)+* },
            });
        }
        step_impl_obligs.extend(spec.extra_obligs.iter().cloned());
        let step_impl_where = where_ts(&dedup_obligs(step_impl_obligs));
        let group_span = group[0].span;
        let let_diag_msg = format!(
            "cannot evaluate the `let` bindings of this compute block (frontier layer `{step_id}`)"
        );
        let let_diag_label = format!("`{{Self}}` does not satisfy `{step_id}`");
        let let_diag_note =
            "a rigid `let` binding must evaluate to a canonical value of its declared bound before the block's tail expression";
        let_step_items.push(quote_spanned! { group_span =>
            #[doc = "Topological-frontier `let` layer supertrait (O(DAG depth), O(N) sharing)."]
            #[diagnostic::on_unimplemented(
                message = #let_diag_msg,
                label = #let_diag_label,
                note = #let_diag_note
            )]
            pub trait #step_id #canon_generics : #(#step_supers)+* #trait_extra_where {
                #(#decls)*
            }

            #canon_head #step_ref for Dtt::Evaluator #step_impl_where {
                #(#assigns)*
            }
        });
        prev_step = Some(step_ref);
    }

    let supers = &spec.supertraits;
    let mut block_supers: Vec<TokenStream> = Vec::new();
    if let Some(last_step) = prev_step {
        block_supers.push(last_step);
    } else {
        block_supers.push(quote! { Dtt::CanCompute });
    }
    block_supers.push(quote! { Dtt::ComputeBlock });
    for s in supers {
        let key = s.to_string();
        if !seen_supers.contains(&key) {
            seen_supers.push(key);
            block_supers.push(s.clone());
        }
    }
    let super_chain = quote! { #(#block_supers)+* };

    let mut impl_obligs: Vec<Oblig> = Vec::new();
    let non_base_block: Vec<TokenStream> = block_supers
        .iter()
        .filter(|s| {
            let ks = s.to_string();
            ks != "Dtt :: CanCompute" && ks != "Dtt :: ComputeBlock"
        })
        .cloned()
        .collect();
    if !non_base_block.is_empty() {
        impl_obligs.push(Oblig {
            pred: quote! { Self: #(#non_base_block)+* },
        });
    }
    impl_obligs.extend(spec.extra_obligs.iter().cloned());
    let impl_where = where_ts(&dedup_obligs(impl_obligs));

    let mut le_params: Vec<TokenStream> = life_names(lifetimes);
    le_params.push(quote! { __E: #cc_ref });
    le_params.extend(canon_pairs.iter().map(|(n, b)| {
        if b.is_empty() {
            quote! { #n }
        } else {
            quote! { #n: #b }
        }
    }));
    let le_def = quote! {
        #[doc = "Local projection alias for this compute block."]
        pub type Block__LocalEval<#(#le_params),*> = <__E as #cc_ref>::#out_id;
    };

    let mut infer_obligs = Vec::new();
    if let RetKind::Value(info) = &spec.ret_spec.kind {
        infer_obligs.extend(index_where_preds(
            info,
            &raw_pairs,
            false,
            spec.current_dom.as_ref(),
            table,
        ));
    }
    let infer_where = where_ts(&dedup_obligs(infer_obligs));

    let infer_and_intro = match &spec.ret_spec.kind {
        RetKind::Value(info) => {
            let dp = &info.dom_path;
            let as_type = app(quote! { #dp::AsType }, &info.as_type_args);
            let intro_impl = if info.is_indexed {
                let intro_path = app(quote! { #dp::Intro }, &info.positional);
                let assigns: Vec<TokenStream> = info
                    .indices
                    .iter()
                    .map(|idx| {
                        let n = &idx.name;
                        let v = &idx.value;
                        quote! { type #n = #v; }
                    })
                    .collect();
                quote! {
                    #weak_head #intro_path for #block_app #infer_where {
                        #(#assigns)*
                    }
                }
            } else {
                TokenStream::new()
            };
            quote! {
                #weak_head InferType for #block_app #infer_where {
                    type Type = #as_type;
                }
                #intro_impl
            }
        }
        RetKind::OfType(t) => quote! {
            #weak_head InferType for #block_app {
                type Type = #t;
            }
        },
        RetKind::Type => quote! {
            #val_head Type for #block_app
            where
                Dtt::Evaluator: #cc_bridged,
            {}
        },
        RetKind::Other => TokenStream::new(),
    };

    let out_decl = if ret_canon_bound.is_empty() {
        quote! { type #out_id; }
    } else {
        quote! { type #out_id: #ret_canon_bound; }
    };
    let tail_canon = &spec.tail_canon_expr;
    let tail_item = quote_spanned! { spec.tail_span => type #out_id = #tail_canon; };
    let child_mods: Vec<TokenStream> = spec
        .child_mods
        .iter()
        .map(|c| emit_child_mod(c, table))
        .collect();

    let fn_id = abi_ident(names::FN_ALIAS);
    let as_term_id = abi_ident(names::AS_TERM);
    let module_doc = format!("Compute block `{module}`: `Block` + `Block__CanCall` (`let` associated types).");
    quote_spanned! { span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        #lint
        pub mod #module {
            #imports

            #[doc = "Compute block carrier expression."]
            #block_struct_def

            #unb_head Dtt::Expr for #block_app {
                type __DttExprKind = Dtt::ExprKind::Block<#fn_id::#as_term_id>;
            }

            #infer_and_intro

            #(#let_step_items)*

            #[doc = "Computation trait for this compute block (inherits all chained `_Let_i` associated types)."]
            #[diagnostic::on_unimplemented(
                message = "cannot evaluate compute block",
                label = "`{Self}` does not satisfy `Block__CanCall`",
                note = "check the `let` bindings and the tail expression of this compute block"
            )]
            pub trait Block__CanCall #canon_generics : #super_chain #trait_extra_where {
                #(#non_rigid_decls)*

                #[doc = "Evaluated output of the compute block."]
                #out_decl
            }

            #le_def

            #canon_head #cc_ref for Dtt::Evaluator #impl_where {
                #(#non_rigid_assigns)*

                #tail_item
            }

            #val_head HasEval for #block_app
            where
                Dtt::Evaluator: #cc_bridged,
            {
                type __NF = <Dtt::Evaluator as #cc_bridged>::#out_id;
            }

            #(#child_mods)*
        }
    }
}

/// Emit one `_struct_k` struct-literal carrier module from `CarrierSpec`.
pub(crate) fn emit_carrier(spec: &CarrierSpec, table: &DomainIndexTable) -> TokenStream {
    let module = &spec.mod_name;
    let span = spec.span;
    let lint = module_allow();
    let imports = scope_imports(&ScopeNesting::Child, module);

    let lifetimes = &spec.captures.lifetimes;
    let caps_pairs = spec.captures.as_pairs();
    let decl = decls_with_lifetimes(lifetimes, &caps_pairs);
    let unb_pairs: Vec<(Ident, TokenStream)> = spec
        .captures
        .params
        .iter()
        .map(|p| (p.name.clone(), TokenStream::new()))
        .collect();
    let unb_decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let unb_head = impl_head(&unb_decl);

    let mut cap_names: Vec<TokenStream> = life_names(lifetimes);
    cap_names.extend(spec.captures.params.iter().map(|p| {
        let n = &p.name;
        quote! { #n }
    }));

    let carrier = app(quote! { Carrier }, &cap_names);
    let carrier_decl = if unb_decl.is_empty() {
        quote! { #[doc(hidden)] pub struct Carrier; }
    } else {
        let mut phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
        phantoms.extend(spec.captures.params.iter().map(|p| {
            let n = &p.name;
            quote! { #n }
        }));
        let tuple = phantom_tuple(&phantoms);
        quote! { #[doc(hidden)] pub struct Carrier<#unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let head = impl_head_spanned(&decl, span);
    let dom = &spec.dom_path;
    let iface = app(quote! { #dom::Interface }, &spec.targs);
    let dom_as_type = app(quote! { #dom::AsType }, &spec.targs);

    let mut all_iface_obligs: Vec<Oblig> = spec.iface_obligs.clone();
    for (n, c) in &spec.capture_let_canons {
        all_iface_obligs.push(Oblig {
            pred: quote! { #n: HasEval<__NF: #c> },
        });
    }
    let where_clause = where_ts(&dedup_obligs(all_iface_obligs));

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

    let child_mods: Vec<TokenStream> = spec
        .child_mods
        .iter()
        .map(|c| emit_child_mod(c, table))
        .collect();
    let dom_str = &spec.dom_str;
    let module_doc = format!(
        "Anonymous `{dom_str}::Interface` carrier generated for a struct literal in `du_t3::program!`."
    );
    quote_spanned! { span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        #lint
        pub mod #module {
            #imports

            #[doc = "The anonymous struct-literal witness."]
            #carrier_decl

            #[doc = "The struct-literal carrier is a `StructCarrier` expression."]
            #unb_head Dtt::Expr for #carrier {
                type __DttExprKind = Dtt::ExprKind::StructCarrier<#dom_as_type>;
            }

            #[doc = "The struct-literal record implementation."]
            #head #iface for #carrier #where_clause {
                #(#items)*
            }

            #(#child_mods)*
        }
    }
}
