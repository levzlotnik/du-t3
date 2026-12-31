//! `zenum` constructor emitters: unbounded `struct` & `Expr`, weakened
//! `InferType` & `Intro`, deep-NbE `NormalForm`, canonical-only `seal::Sealed`,
//! and conversion-position `Elim` impl.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{
    BoundMode, CtorView, Oblig, bound_implies_has_eval, canonical_field_bound, dedup_obligs,
    has_of_type_conjunct, has_value_conjunct, is_self_value, rewrite_self, translate_bound,
};
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, life_names, life_phantoms, phantom_tuple, where_ts,
};
use crate::ir::DomainIndexTable;
use crate::syntax::{Ctor, Zenum};
use crate::tokens::app;

/// Collect index well-formedness `{Fn}__CanCall` obligations for constructor
/// generics and result index expressions.
fn ctor_index_obligs(
    z: &Zenum,
    view: &CtorView,
    include_ret_indices: bool,
    in_canon_scope: bool,
    table: &DomainIndexTable,
) -> Vec<Oblig> {
    let dom = z.name.to_string();
    let eval_subj = quote! { Dtt::Evaluator };
    let mut ccs = Vec::new();
    for (_, b) in &view.generics {
        for c in crate::tokens::split_top_level(b, '+') {
            if let Some(vp) = crate::analyze::parse_value_bound(&c) {
                for idx in &vp.indices {
                    if crate::analyze::index_uses_def_eq(&vp, idx, Some(table)) {
                        let _ = crate::analyze::cancall::lower_cancall_expr(
                            &idx.value,
                            &eval_subj,
                            in_canon_scope,
                            &view.generics,
                            Some(&z.name),
                            table,
                            &mut ccs,
                        );
                    }
                }
            }
        }
    }
    if include_ret_indices {
        for (iname, val) in &view.ret_indices {
            if let Some(idx_param) = z.indices.iter().find(|p| p.name == *iname) {
                if !idx_param.bound.is_empty() && bound_implies_has_eval(&idx_param.bound) {
                    let v_rw = rewrite_self(val, &dom);
                    let _ = crate::analyze::cancall::lower_cancall_expr(
                        &v_rw,
                        &eval_subj,
                        in_canon_scope,
                        &view.generics,
                        Some(&z.name),
                        table,
                        &mut ccs,
                    );
                }
            }
        }
    }
    let out: Vec<Oblig> = ccs
        .into_iter()
        .map(|cc| Oblig {
            pred: quote! { Dtt::Evaluator: #cc },
        })
        .collect();
    dedup_obligs(out)
}

/// Emit one constructor's introduction items (`struct`, `Expr`, `InferType`,
/// `Intro`, `NormalForm`, `seal::Sealed`).
pub fn emit_intro_ctor(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    table: &DomainIndexTable,
) -> TokenStream {
    let dom = z.name.to_string();
    let cname = &c.name;
    let unbounded_pairs: Vec<(Ident, TokenStream)> = view
        .generics
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    let struct_decl = decls_with_lifetimes(&z.lifetimes, &unbounded_pairs);
    let struct_head = impl_head(&struct_decl);

    let mut names: Vec<TokenStream> = life_names(&z.lifetimes);
    names.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
    let applied = app(quote! { #cname }, &names);

    let ctor_doc = format!("The {cname} constructor.");
    let struct_def = if c.runtime_fields.is_empty() {
        let (field, new_body) = if names.is_empty() {
            (TokenStream::new(), quote! { Self })
        } else {
            let mut phantoms: Vec<TokenStream> = life_phantoms(&z.lifetimes);
            phantoms.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
            let tuple = phantom_tuple(&phantoms);
            (
                quote! { (::core::marker::PhantomData<fn() -> #tuple>) },
                quote! { Self(::core::marker::PhantomData) },
            )
        };
        let new_doc = format!("Construct a `{cname}` value.");
        quote_spanned! { cname.span() =>
            #[doc = #ctor_doc]
            pub struct #applied #field;

            #struct_head #applied {
                #[doc = #new_doc]
                pub const fn new() -> Self {
                    #new_body
                }
            }
        }
    } else {
        let struct_generics = angle(&struct_decl);
        let fnames: Vec<&Ident> = c.runtime_fields.iter().map(|f| &f.name).collect();
        let ftys: Vec<&TokenStream> = c.runtime_fields.iter().map(|f| &f.ty).collect();
        let (phantom_decl, phantom_init) = if names.is_empty() {
            (TokenStream::new(), TokenStream::new())
        } else {
            let mut phantoms: Vec<TokenStream> = life_phantoms(&z.lifetimes);
            phantoms.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
            let tuple = phantom_tuple(&phantoms);
            (
                quote! { _dtt_phantom: ::core::marker::PhantomData<fn() -> #tuple>, },
                quote! { _dtt_phantom: ::core::marker::PhantomData, },
            )
        };
        let new_doc = format!("Construct a stateful `{cname}` value.");
        let new_pairs: Vec<(Ident, TokenStream)> = view
            .generics
            .iter()
            .map(|(n, b)| {
                let mode = if view.coords.iter().any(|c| c == n) {
                    BoundMode::Canonical
                } else {
                    BoundMode::RawValue
                };
                (n.clone(), translate_bound(b, mode, Some(table)))
            })
            .collect();
        let new_decl = decls_with_lifetimes(&z.lifetimes, &new_pairs);
        let new_head = impl_head(&new_decl);
        quote_spanned! { cname.span() =>
            #[doc = #ctor_doc]
            pub struct #cname #struct_generics {
                #(pub #fnames: #ftys,)*
                #phantom_decl
            }

            #new_head #applied {
                #[doc = #new_doc]
                pub fn new(#(#fnames: #ftys),*) -> Self {
                    Self {
                        #(#fnames,)*
                        #phantom_init
                    }
                }
            }
        }
    };

    let mut kind_as_type_args: Vec<TokenStream> = view.ret_coords.clone();
    for _ in &z.indices {
        kind_as_type_args.push(quote! { Dtt::ExprKind::IndexPlaceholder });
    }
    let kind_as_type = app(quote! { AsType }, &kind_as_type_args);

    let infer_args: Vec<TokenStream> = view
        .ret_coords
        .iter()
        .cloned()
        .chain(
            view.ret_indices
                .iter()
                .map(|(_, val)| rewrite_self(val, &dom)),
        )
        .collect();
    let infer_target = app(quote! { AsType }, &infer_args);

    let is_coord = |name: &Ident| view.coords.iter().any(|c| c == name);

    let mut dep_ts = TokenStream::new();
    for (_, b) in &view.generics {
        dep_ts.extend(b.clone());
    }
    for (_, val) in &view.ret_indices {
        dep_ts.extend(val.clone());
    }
    let occurs_bare = |name: &Ident, ts: &TokenStream| -> bool {
        fn walk(name: &Ident, ts: &TokenStream) -> bool {
            let toks: Vec<proc_macro2::TokenTree> = ts.clone().into_iter().collect();
            for (i, t) in toks.iter().enumerate() {
                match t {
                    proc_macro2::TokenTree::Ident(id) if id == name => {
                        let prev_cc = i >= 2
                            && matches!(&toks[i - 2], proc_macro2::TokenTree::Punct(p) if p.as_char() == ':')
                            && matches!(&toks[i - 1], proc_macro2::TokenTree::Punct(p) if p.as_char() == ':');
                        let next_cc = matches!(toks.get(i + 1), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == ':')
                            && matches!(toks.get(i + 2), Some(proc_macro2::TokenTree::Punct(p)) if p.as_char() == ':');
                        if !prev_cc && !next_cc {
                            return true;
                        }
                    }
                    proc_macro2::TokenTree::Group(g) => {
                        if walk(name, &g.stream()) {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            false
        }
        walk(name, ts)
    };
    let weak_pairs: Vec<(Ident, TokenStream)> = view
        .generics
        .iter()
        .map(|(n, b)| {
            let mode = if is_coord(n) {
                BoundMode::Canonical
            } else if occurs_bare(n, &dep_ts) {
                BoundMode::RawValue
            } else {
                BoundMode::Weak
            };
            (n.clone(), translate_bound(b, mode, Some(table)))
        })
        .collect();
    let weak_decl = decls_with_lifetimes(&z.lifetimes, &weak_pairs);
    let weak_head = impl_head(&weak_decl);
    let weak_where = where_ts(&ctor_index_obligs(z, view, true, false, table));

    let intro_path = app(quote! { Intro }, &view.ret_coords);
    let idx_assigns: Vec<TokenStream> = view
        .ret_indices
        .iter()
        .map(|(iname, val)| {
            let val_rw = rewrite_self(val, &dom);
            quote! { type #iname = #val_rw; }
        })
        .collect();

    let strong_pairs: Vec<(Ident, TokenStream)> = view
        .generics
        .iter()
        .map(|(n, b)| {
            let mode = if is_coord(n) {
                BoundMode::Canonical
            } else {
                BoundMode::RawValue
            };
            (n.clone(), translate_bound(b, mode, Some(table)))
        })
        .collect();
    let strong_decl = decls_with_lifetimes(&z.lifetimes, &strong_pairs);
    let strong_head = impl_head(&strong_decl);
    let strong_where = where_ts(&ctor_index_obligs(z, view, false, false, table));

    let mut eval_out_args: Vec<TokenStream> = life_names(&z.lifetimes);
    for (n, b) in &view.generics {
        if !is_coord(n) && (has_value_conjunct(b) || has_of_type_conjunct(b)) {
            eval_out_args.push(quote! { Eval<#n> });
        } else {
            eval_out_args.push(quote! { #n });
        }
    }
    let eval_out = app(quote! { #cname }, &eval_out_args);

    let canon_pairs: Vec<(Ident, TokenStream)> = view
        .generics
        .iter()
        .map(|(n, b)| {
            let translated = if is_coord(n) {
                translate_bound(b, BoundMode::Canonical, Some(table))
            } else {
                canonical_field_bound(n, b, Some(table))
            };
            (n.clone(), translated)
        })
        .collect();
    let canon_decl = decls_with_lifetimes(&z.lifetimes, &canon_pairs);
    let canon_head = impl_head(&canon_decl);
    let canon_where = where_ts(&ctor_index_obligs(z, view, false, true, table));

    let sealed_doc = format!("The canonical {cname} constructor is sealed.");
    let infer_doc = format!("The {cname} constructor infers the {dom} type.");
    let intro_doc = format!("The {cname} constructor satisfies `{dom}::Intro`.");

    quote_spanned! { cname.span() =>
        #struct_def

        #[doc = "The constructor is an expression."]
        #struct_head Dtt::Expr for #applied {
            type __DttExprKind = Dtt::ExprKind::ZenumCtor<#kind_as_type>;
        }

        #[doc = #infer_doc]
        #weak_head InferType for #applied #weak_where {
            type Type = #infer_target;
        }

        #[doc = #intro_doc]
        #weak_head #intro_path for #applied #weak_where {
            #(#idx_assigns)*
        }

        #[doc = "Unconditional deep NbE evaluation of the constructor's fields."]
        #strong_head HasEval for #applied #strong_where {
            type __NF = #eval_out;
        }

        #[doc = #sealed_doc]
        #canon_head seal::Sealed for #applied #canon_where {}
    }
}

/// Emit the uniform no-op `<Ctor>__CanCall` trait (`<Ctor>`'s `HasEval` stays
/// unconditional deep NbE).
pub fn emit_ctor_can_call(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    table: &DomainIndexTable,
) -> TokenStream {
    let cname = &c.name;
    let cc_id = quote::format_ident!("{}{}", cname, crate::convention::names::CAN_CALL_SUFFIX);
    let is_coord = |name: &Ident| view.coords.iter().any(|c| c == name);
    let canon_pairs: Vec<(Ident, TokenStream)> = view
        .generics
        .iter()
        .map(|(n, b)| {
            let translated = if is_coord(n) {
                translate_bound(b, BoundMode::Canonical, Some(table))
            } else {
                canonical_field_bound(n, b, Some(table))
            };
            (n.clone(), translated)
        })
        .collect();
    let canon_decl = decls_with_lifetimes(&z.lifetimes, &canon_pairs);
    let canon_generics = angle(&canon_decl);
    let canon_head = impl_head(&canon_decl);
    let canon_where = where_ts(&ctor_index_obligs(z, view, false, true, table));
    let mut names: Vec<TokenStream> = life_names(&z.lifetimes);
    names.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
    let cc_app = app(quote! { #cc_id }, &names);
    quote_spanned! { cname.span() =>
        #[doc = "Uniform no-op call judgement for this constructor (constructors evaluate unconditionally)."]
        pub trait #cc_id #canon_generics : Dtt::CanCompute #canon_where {}

        #canon_head #cc_app for Dtt::Evaluator #canon_where {}
    }
}

/// Emit one constructor's conversion-position `Elim` impl (canonical fields only).
pub fn emit_conv_impl(
    z: &Zenum,
    c: &Ctor,
    view: &CtorView,
    table: &DomainIndexTable,
) -> TokenStream {
    let dom = z.name.to_string();
    let cname = &c.name;
    let is_coord = |name: &Ident| view.coords.iter().any(|c| c == name);

    let canon_pairs: Vec<(Ident, TokenStream)> = view
        .generics
        .iter()
        .map(|(n, b)| {
            let translated = if is_coord(n) {
                translate_bound(b, BoundMode::Canonical, Some(table))
            } else {
                canonical_field_bound(n, b, Some(table))
            };
            (n.clone(), translated)
        })
        .collect();
    let decl = decls_with_lifetimes(&z.lifetimes, &canon_pairs);
    let mut names: Vec<TokenStream> = life_names(&z.lifetimes);
    names.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
    let applied = app(quote! { #cname }, &names);
    let head = impl_head(&decl);
    let where_clause = where_ts(&ctor_index_obligs(z, view, true, true, table));
    let large_elim = app(quote! { elim::large::Elim }, &view.ret_coords);
    let large_matcher = app(quote! { elim::large::Matcher }, &view.ret_coords);
    let small_elim = app(quote! { elim::small::Elim }, &view.ret_coords);
    let small_matcher = app(quote! { elim::small::Matcher }, &view.ret_coords);
    let m = Ident::new("__M", Span::call_site());

    let mut large_args: Vec<TokenStream> = Vec::new();
    let mut small_args: Vec<TokenStream> = Vec::new();
    for (fname, _) in &view.fields {
        large_args.push(quote! { #fname });
        small_args.push(quote! { #fname });
    }
    for (fname, raw_bound) in &view.fields {
        if is_self_value(raw_bound, &dom) {
            large_args.push(quote! { <#fname as #large_elim>::Rec<#m> });
            small_args.push(quote! { <#fname as #small_elim>::Rec<#m> });
        }
    }
    let large_rhs = app(quote! { #m::#cname }, &large_args);
    let small_rhs = app(quote! { #m::#cname }, &small_args);
    let large_doc = format!("The large conversion eliminator on the canonical {cname} constructor.");
    let small_doc = format!("The small conversion eliminator on the canonical {cname} constructor.");
    quote! {
        #[doc = #large_doc]
        #head #large_elim for #applied #where_clause {
            type Rec<#m: #large_matcher> = #large_rhs;
        }

        #[doc = #small_doc]
        #head #small_elim for #applied #where_clause {
            type Rec<#m: #small_matcher> = #small_rhs;
        }
    }
}
