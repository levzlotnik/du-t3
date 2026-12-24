//! Emission for `zenum` inductive domains in the MLTT + NbE hierarchy
//! (`formation`, `intro::{Intro, Ctors}`, `elim::{Motive, Matcher, Elim}`,
//! `conv`, `Canonical`, `Term`, `Value`).

mod below;
mod ctor;
mod elim;

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::analyze::{
    BoundMode, CtorView, bound_implies_has_eval, ctor_view, rewrite_self, translate_bound,
};
use crate::convention::names as abi;
use crate::diagnostics::compile_error;
use crate::emit::domain::formation::emit_formation_mod;
use crate::emit::render::{
    angle, assoc_type_decl, decls_with_lifetimes, life_names, life_phantoms, module_allow,
    phantom_tuple, ts_decls,
};
use crate::ir::DomainIndexTable;
use crate::syntax::Zenum;
use crate::tokens::app;

/// Emit one `zenum` module carrying the full MLTT + NbE domain contract
/// (`formation`, `intro`, `elim`, `conv`, `Canonical`, `Term`, `Value`),
/// followed by the lowered items of the `impl Dom { ... }` blocks attached to
/// it (`attached`).
pub fn emit_zenum(z: &Zenum, attached: &TokenStream, table: &DomainIndexTable) -> TokenStream {
    let dom = &z.name;
    let dom_str = dom.to_string();

    let canon_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Value`: not an evaluated canonical value of the `{dom_str}` domain"
    );
    let canon_diag_label = format!("`{{Self}}` is not an evaluated `{dom_str}` value");
    let canon_diag_note = format!(
        "evaluated `{dom_str}` values are exactly the domain's constructors with well-formed fields and indices"
    );
    let term_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Term`: not a syntactically well-typed `{dom_str}` term"
    );
    let term_diag_label = format!("`{{Self}}` is not a syntactic `{dom_str}` term");
    let term_diag_note = format!(
        "a `{dom_str}` term is a constructor application whose inferred type is the `{dom_str}` `AsType` former"
    );
    let value_diag_msg = format!(
        "`{{Self}}` does not satisfy `{dom_str}::Expr`: not a normalizable `{dom_str}` expression"
    );
    let value_diag_label = format!("`{{Self}}` is not a normalizable `{dom_str}` expression");
    let value_diag_note = format!(
        "a `{dom_str}` expression evaluates to a canonical `{dom_str}::Value` whose indices match the declared bounds"
    );
    let seal_diag_msg = format!(
        "`{{Self}}` cannot implement the `Sealed` trait of the `{dom_str}` domain: DTT domains are closed to external implementors"
    );
    let seal_diag_label = format!("`Sealed` is closed to types outside the `{dom_str}` domain");
    let seal_diag_note =
        "only the domain's own constructors and lifts are `Sealed`, preserving the DTT closed-world invariant";

    let lifetimes = &z.lifetimes;
    let params: Vec<(Ident, TokenStream)> = z
        .params
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                translate_bound(&p.bound, BoundMode::Canonical, Some(table)),
            )
        })
        .collect();
    let indices: Vec<(Ident, TokenStream)> = z
        .indices
        .iter()
        .map(|p| {
            let rw = rewrite_self(&p.bound, &dom_str);
            (p.name.clone(), translate_bound(&rw, BoundMode::RawValue, Some(table)))
        })
        .collect();

    let mut formation_phantoms: Vec<TokenStream> = life_phantoms(lifetimes);
    formation_phantoms.extend(params.iter().map(|(n, _)| quote! { #n }));
    formation_phantoms.extend(indices.iter().map(|(n, _)| quote! { #n }));

    let decl = decls_with_lifetimes(lifetimes, &params);
    let mut names: Vec<TokenStream> = life_names(lifetimes);
    names.extend(params.iter().map(|(n, _)| quote! { #n }));
    let idx_decl = ts_decls(&indices);

    let generics = angle(&decl);
    let matcher = app(quote! { Matcher }, &names);
    let elim_trait = app(quote! { Elim }, &names);
    let intro_trait = app(quote! { Intro }, &names);

    let formation = emit_formation_mod(
        &dom_str,
        dom.span(),
        "constructors",
        abi::EXPR_KIND_ZENUM,
        lifetimes,
        &params,
        &indices,
        &formation_phantoms,
        &TokenStream::new(),
        table,
    );

    let views: Vec<Result<CtorView, TokenStream>> = z
        .ctors
        .iter()
        .map(|c| {
            ctor_view(z, c).ok_or_else(|| {
                compile_error(
                    c.name.span(),
                    "du_t3::program!: unsupported zenum constructor shape",
                )
            })
        })
        .collect();

    let as_type_self_args: Vec<TokenStream> = names
        .iter()
        .cloned()
        .chain(indices.iter().map(|(n, _)| quote! { Self::#n }))
        .collect();
    let as_type_self = app(quote! { AsType }, &as_type_self_args);

    let idx_assoc_items: Vec<TokenStream> = indices
        .iter()
        .map(|(n, b)| {
            let doc = format!("The `{n}` index associated type.");
            let decl = assoc_type_decl(n, b, n.span());
            quote! {
                #[doc = #doc]
                #decl
            }
        })
        .collect();

    let intro_trait_def = quote! {
        #[doc = "The introduction judgement: syntactic index carrier and `InferType`."]
        pub trait Intro #generics : Dtt::Intro + InferType<Type = #as_type_self> {
            #(#idx_assoc_items)*
        }
    };

    let intro_items: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => {
                let mut ts = ctor::emit_intro_ctor(z, c, view, table);
                ts.extend(ctor::emit_ctor_can_call(z, c, view, table));
                ts
            }
            Err(err) => err.clone(),
        })
        .collect();
    let ctor_names: Vec<Ident> = z.ctors.iter().map(|c| c.name.clone()).collect();
    let ctor_can_calls: Vec<Ident> = z
        .ctors
        .iter()
        .zip(&views)
        .filter_map(|(c, view)| {
            if view.is_ok() {
                Some(quote::format_ident!("{}{}", c.name, abi::CAN_CALL_SUFFIX))
            } else {
                None
            }
        })
        .collect();
    let ctor_lambda_defs: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .filter_map(|(c, view)| {
            if view.is_err() {
                return None;
            }
            let lam = quote::format_ident!("{}{}", c.name, abi::LAMBDA_SUFFIX);
            let doc = format!("Lambda token for constructor `{dom_str}::{}`.", c.name);
            Some(quote! {
                #[doc = #doc]
                pub struct #lam;

                #[doc = "The constructor lambda token is a `Zfn` expression."]
                impl Dtt::Expr for #lam {
                    type __DttExprKind = Dtt::ExprKind::Zfn;
                }
            })
        })
        .collect();
    let intro = quote! {
        #[doc = "The introduction position: `Intro` and the constructors."]
        pub mod intro {
            use super::formation::seal;
            use super::*;

            #intro_trait_def

            #(#intro_items)*
        }
    };
    let intro_use = {
        let mut exports: Vec<TokenStream> = vec![quote! { Intro }];
        for cn in &ctor_names {
            exports.push(quote! { #cn });
        }
        for cc in &ctor_can_calls {
            exports.push(quote! { #cc });
        }
        quote! { pub use intro::{#(#exports),*}; }
    };

    let mut motive_all_params = params.clone();
    motive_all_params.extend(indices.iter().cloned());
    let motive_decl = decls_with_lifetimes(lifetimes, &motive_all_params);
    let motive_generics = angle(&motive_decl);

    let small_elim_at_idx: TokenStream = if indices.is_empty() {
        app(quote! { self::Elim }, &names)
    } else {
        let mut args = names.clone();
        for (n, b) in &indices {
            if bound_implies_has_eval(b) {
                args.push(quote! { #n: IsDefEq<#n> });
            } else {
                args.push(quote! { #n = #n });
            }
        }
        app(quote! { self::Elim }, &args)
    };

    let large_elim_at_idx = small_elim_at_idx.clone();
    let large_super_elim = app(quote! { super::large::Elim }, &names);

    let matcher_motive_assoc = if indices.is_empty() {
        let motive = app(quote! { self::Motive }, &names);
        quote! {
            #[doc = "The matcher's motive."]
            type Motive: #motive;
        }
    } else {
        let mut m_args = names.clone();
        for (n, _) in &indices {
            m_args.push(quote! { #n });
        }
        let motive_bound = app(quote! { self::Motive }, &m_args);
        quote! {
            #[doc = "The matcher's index-parameterized motive family."]
            type Motive<#idx_decl>: #motive_bound;
        }
    };

    let elim_out_motive = if indices.is_empty() {
        let motive = app(quote! { self::Motive }, &names);
        quote! { <__M::Motive as #motive>::At<Self> }
    } else {
        let self_idxs: Vec<TokenStream> = indices.iter().map(|(n, _)| quote! { Self::#n }).collect();
        let mut m_args = names.clone();
        m_args.extend(self_idxs.iter().cloned());
        let motive = app(quote! { self::Motive }, &m_args);
        quote! { <__M::Motive<#(#self_idxs),*> as #motive>::At<Self> }
    };

    let small_matcher_arms: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => elim::emit_matcher_arm(z, c, view, table),
            Err(err) => err.clone(),
        })
        .collect();
    let large_matcher_arms: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => elim::emit_large_matcher_arm(z, c, view, table),
            Err(err) => err.clone(),
        })
        .collect();

    let all_names: Vec<TokenStream> = names
        .iter()
        .cloned()
        .chain(indices.iter().map(|(n, _)| quote! { #n }))
        .collect();
    let mut sort_unb_pairs: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, _)| (n.clone(), TokenStream::new()))
        .collect();
    sort_unb_pairs.extend(indices.iter().map(|(n, _)| (n.clone(), TokenStream::new())));
    let sort_unb_decl = decls_with_lifetimes(lifetimes, &sort_unb_pairs);
    let sort_unb_head = crate::emit::render::impl_head(&sort_unb_decl);

    let mut sort_nf_pairs: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, b)| {
            let nb = if bound_implies_has_eval(b) {
                quote! { HasEval }
            } else {
                TokenStream::new()
            };
            (n.clone(), nb)
        })
        .collect();
    sort_nf_pairs.extend(indices.iter().map(|(n, b)| {
        let nb = if bound_implies_has_eval(b) {
            quote! { HasEval }
        } else {
            TokenStream::new()
        };
        (n.clone(), nb)
    }));
    let sort_nf_decl = decls_with_lifetimes(lifetimes, &sort_nf_pairs);
    let sort_nf_head = crate::emit::render::impl_head(&sort_nf_decl);
    let mut sort_nf_args: Vec<TokenStream> = life_names(lifetimes);
    for (n, b) in params.iter().chain(indices.iter()) {
        if bound_implies_has_eval(b) {
            sort_nf_args.push(quote! { Eval<#n> });
        } else {
            sort_nf_args.push(quote! { #n });
        }
    }
    let sort_bump_app = app(quote! { SortBump }, &all_names);
    let sort_bump_nf = app(quote! { SortBump }, &sort_nf_args);
    let sort_bump_def = if sort_unb_decl.is_empty() {
        quote! { pub struct SortBump; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(sort_unb_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { pub struct SortBump<#sort_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let larger_type_trait = app(quote! { LargerType }, &names);
    let larger_type_at_idx: TokenStream = if indices.is_empty() {
        larger_type_trait.clone()
    } else {
        let mut args = names.clone();
        for (n, b) in &indices {
            if bound_implies_has_eval(b) {
                args.push(quote! { #n: IsDefEq<#n> });
            } else {
                args.push(quote! { #n = #n });
            }
        }
        app(quote! { LargerType }, &args)
    };
    let larger_type_idx_items: Vec<TokenStream> = indices
        .iter()
        .map(|(n, b)| {
            if b.is_empty() {
                quote! { type #n; }
            } else {
                quote! { type #n: #b; }
            }
        })
        .collect();
    let larger_type_idx_assigns: Vec<TokenStream> = indices
        .iter()
        .map(|(n, _)| quote! { type #n = #n; })
        .collect();

    let ltype_id = Ident::new("__LType", Span::call_site());
    let out_ty_id = Ident::new("__OutTy", Span::call_site());
    let mut large_infer_params = params.clone();
    large_infer_params.push((ltype_id.clone(), larger_type_trait.clone()));
    let large_infer_decl = decls_with_lifetimes(lifetimes, &large_infer_params);
    let large_infer_generics = angle(&large_infer_decl);

    let mut sort_wrap_unb_pairs = sort_unb_pairs.clone();
    sort_wrap_unb_pairs.push((out_ty_id.clone(), TokenStream::new()));
    let sort_wrap_unb_decl = decls_with_lifetimes(lifetimes, &sort_wrap_unb_pairs);
    let sort_wrap_unb_head = crate::emit::render::impl_head(&sort_wrap_unb_decl);
    let mut sort_wrap_names = all_names.clone();
    sort_wrap_names.push(quote! { #out_ty_id });
    let sort_wrap_app = app(quote! { SortWrap }, &sort_wrap_names);
    let mut sort_wrap_ph: Vec<TokenStream> = life_phantoms(lifetimes);
    sort_wrap_ph.extend(sort_wrap_unb_pairs.iter().map(|(n, _)| quote! { #n }));
    let sort_wrap_tuple = phantom_tuple(&sort_wrap_ph);

    let mut sort_wrap_typed_pairs = motive_all_params.clone();
    sort_wrap_typed_pairs.push((out_ty_id.clone(), quote! { Type }));
    let sort_wrap_typed_decl = decls_with_lifetimes(lifetimes, &sort_wrap_typed_pairs);
    let sort_wrap_typed_head = crate::emit::render::impl_head(&sort_wrap_typed_decl);
    let mut li_sort_args = names.clone();
    li_sort_args.push(sort_bump_app.clone());
    let li_sort_app = app(quote! { LargeInfer }, &li_sort_args);

    let mut large_rec_args = names.clone();
    large_rec_args.push(elim_out_motive.clone());
    let large_rec_bound = app(quote! { LargeInfer }, &large_rec_args);

    let dm_def = if sort_unb_decl.is_empty() {
        quote! { pub struct DefaultMotive; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(sort_unb_pairs.iter().map(|(n, _)| quote! { #n }));
        let tuple = phantom_tuple(&ph);
        quote! { pub struct DefaultMotive<#sort_unb_decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };
    let dm_app = app(quote! { DefaultMotive }, &all_names);
    let dm_motive_trait = app(quote! { Motive }, &all_names);
    let dm_impl_head = crate::emit::render::impl_head(&motive_decl);
    let motive_as_type_kind = app(quote! { AsType }, &all_names);
    let sort_typed_head = crate::emit::render::impl_head(&motive_decl);

    let elim_mod = quote! {
        #[doc = "The elimination position: small (term-level) and large (universe-bumped `Type`-level) eliminators."]
        pub mod elim {
            use super::*;

            #[doc = "Small (term-level) elimination into `Type`."]
            pub mod small {
                use super::*;

                #[doc = "The small motive family over points of the domain."]
                pub trait Motive #motive_generics : Dtt::SmallMotive {
                    #[doc = "The motive's value at a point."]
                    type At<__P: #small_elim_at_idx>: Type;
                }

                #[doc = "The small match arms record — exhaustive iff all arms are present."]
                pub trait Matcher #generics : Dtt::SmallMatcher {
                    #matcher_motive_assoc

                    #(#small_matcher_arms)*
                }

                #[doc = "The small eliminator (inherits `large::Elim` so small motives can invoke large elimination)."]
                pub trait Elim #generics : #large_super_elim + Dtt::SmallEliminator + Sized {
                    #[doc = "The eliminator's recursion, checked at the motive's value on Self."]
                    type Rec<__M: #matcher>: InferType<Type: IsDefEq<#elim_out_motive>>;
                }
            }

            #[doc = "Large (universe-bumped) elimination into `LargerType` (`SortBump` / `SortWrap`)."]
            pub mod large {
                use super::*;

                pub(super) mod seal {
                    #[doc = "Sealed witness for `SortBump`."]
                    #[diagnostic::on_unimplemented(
                        message = #seal_diag_msg,
                        label = #seal_diag_label,
                        note = #seal_diag_note
                    )]
                    pub trait Sealed {}
                }

                #[doc = "Public-to-name, sealed-to-implement gate for `LargerType`."]
                pub trait Gate: seal::Sealed {}
                impl<__G: seal::Sealed> Gate for __G {}

                #[doc = "The lifted universe sort for large elimination of this domain."]
                pub trait LargerType #generics : Type + Gate + Dtt::LargerType {
                    #(#larger_type_idx_items)*
                }

                #[doc = "Canonical lifted universe sort former."]
                #sort_bump_def

                #sort_unb_head Dtt::Expr for #sort_bump_app {
                    type __DttExprKind = Dtt::ExprKind::SortBump<#motive_as_type_kind>;
                }
                #sort_nf_head HasEval for #sort_bump_app {
                    type __NF = #sort_bump_nf;
                }
                #sort_typed_head Type for #sort_bump_app {}
                #sort_typed_head seal::Sealed for #sort_bump_app {}
                #sort_typed_head #larger_type_trait for #sort_bump_app {
                    #(#larger_type_idx_assigns)*
                }

                #[doc = "Tarski-style code in `LType: LargerType` decoding to `__DttUnwrap: Type`."]
                pub trait LargeInfer #large_infer_generics : InferType<Type: IsDefEq<#ltype_id>> + Dtt::LargeInfer {
                    #[doc = "The decoded `Type` produced by large elimination."]
                    type __DttUnwrap: Type;
                }

                #[doc = "Canonical wrapper encoding any `Type` into `SortBump`."]
                pub struct SortWrap<#sort_wrap_unb_decl>(::core::marker::PhantomData<fn() -> #sort_wrap_tuple>);

                #sort_wrap_unb_head Dtt::Expr for #sort_wrap_app {
                    type __DttExprKind = Dtt::ExprKind::SortWrap<#motive_as_type_kind>;
                }
                #sort_wrap_typed_head InferType for #sort_wrap_app {
                    type Type = #sort_bump_app;
                }
                #sort_wrap_typed_head #li_sort_app for #sort_wrap_app {
                    type __DttUnwrap = #out_ty_id;
                }

                #[doc = "The large motive family over points of the domain."]
                pub trait Motive #motive_generics : Dtt::LargeMotive {
                    #[doc = "The motive's lifted sort at a point."]
                    type At<__P: #large_elim_at_idx>: #larger_type_at_idx;
                }

                #[doc = "The large match arms record — exhaustive iff all arms are present."]
                pub trait Matcher #generics : Dtt::LargeMatcher {
                    #matcher_motive_assoc

                    #(#large_matcher_arms)*
                }

                #[doc = "The large eliminator: every canonical point eliminates into `LargeInfer`."]
                pub trait Elim #generics : #intro_trait + Dtt::LargeEliminator + Sized {
                    #[doc = "The eliminator's large recursion."]
                    type Rec<__M: #matcher>: #large_rec_bound;
                }

                #[doc = "Default large motive mapping every point to `SortBump`."]
                #dm_def

                #sort_unb_head Dtt::Expr for #dm_app {
                    type __DttExprKind = Dtt::ExprKind::DefaultMotive<#motive_as_type_kind>;
                }
                #dm_impl_head #dm_motive_trait for #dm_app {
                    type At<__P: #large_elim_at_idx> = #sort_bump_app;
                }
            }

            pub use small::{Elim, Matcher, Motive};
        }
    };

    let conv_impls: Vec<TokenStream> = z
        .ctors
        .iter()
        .zip(&views)
        .map(|(c, view)| match view {
            Ok(view) => ctor::emit_conv_impl(z, c, view, table),
            Err(err) => err.clone(),
        })
        .collect();
    let conv = quote! {
        #[doc = "The conversion position: the eliminator on the canonical constructors."]
        pub mod conv {
            use super::*;

            #(#conv_impls)*
        }
    };

    let term_id = Ident::new("__Term", Span::call_site());
    let canon_applied = app(quote! { Value }, &names);
    let term_applied = app(quote! { Term }, &names);
    let value_applied = app(quote! { Expr }, &names);

    let canon_blanket_entries: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((
            term_id.clone(),
            quote! { #elim_trait + HasEval<__NF = Self> + formation::Gate },
        )))
        .collect();
    let canon_blanket_decl = decls_with_lifetimes(lifetimes, &canon_blanket_entries);

    let as_type_term_args: Vec<TokenStream> = names
        .iter()
        .cloned()
        .chain(
            indices
                .iter()
                .map(|(n, _)| quote! { <#term_id as #intro_trait>::#n }),
        )
        .collect();
    let as_type_term = app(quote! { AsType }, &as_type_term_args);

    let term_decl_and_blanket = if indices.is_empty() {
        let term_blanket_entries: Vec<(Ident, TokenStream)> = params
            .iter()
            .cloned()
            .chain(std::iter::once((
                term_id.clone(),
                quote! { InferType<Type: IsDefEq<#as_type_term>> },
            )))
            .collect();
        let term_blanket_decl = decls_with_lifetimes(lifetimes, &term_blanket_entries);
        quote! {
            #[doc = "Pure syntactic well-typed terms (no evaluation bound on `Self`)."]
            #[diagnostic::on_unimplemented(
                message = #term_diag_msg,
                label = #term_diag_label,
                note = #term_diag_note
            )]
            pub trait Term #generics :
                Dtt::Term + InferType<Type: IsDefEq<#as_type_self>>
            {}

            #[doc = "The blanket witness of the syntactic term judgement."]
            impl<#term_blanket_decl> #term_applied for #term_id {}
        }
    } else {
        let term_blanket_entries: Vec<(Ident, TokenStream)> = params
            .iter()
            .cloned()
            .chain(std::iter::once((
                term_id.clone(),
                quote! { #intro_trait + InferType<Type: IsDefEq<#as_type_term>> },
            )))
            .collect();
        let term_blanket_decl = decls_with_lifetimes(lifetimes, &term_blanket_entries);
        quote! {
            #[doc = "Pure syntactic well-typed terms (exposes syntactic indices without evaluation on `Self`)."]
            #[diagnostic::on_unimplemented(
                message = #term_diag_msg,
                label = #term_diag_label,
                note = #term_diag_note
            )]
            pub trait Term #generics :
                Dtt::Term + #intro_trait + InferType<Type: IsDefEq<#as_type_self>>
            {}

            #[doc = "The blanket witness of the syntactic term judgement."]
            impl<#term_blanket_decl> #term_applied for #term_id {}
        }
    };

    let mut value_term_self_args = names.clone();
    let mut value_term_blanket_args = names.clone();
    let mut value_canon_self_args = names.clone();
    let mut value_canon_term_args = names.clone();
    for (n, b) in &indices {
        if bound_implies_has_eval(b) {
            value_term_self_args
                .push(quote! { #n: IsDefEq<<Eval<Self> as #intro_trait>::#n> });
            value_term_blanket_args
                .push(quote! { #n: IsDefEq<<Eval<#term_id> as #intro_trait>::#n> });
        } else {
            value_canon_self_args.push(quote! { #n = Self::#n });
            value_canon_term_args.push(quote! { #n = <#term_id as #intro_trait>::#n });
        }
    }
    let value_term_self = app(quote! { Term }, &value_term_self_args);
    let value_term_blanket = app(quote! { Term }, &value_term_blanket_args);
    let value_canon_self = app(quote! { Value }, &value_canon_self_args);
    let value_canon_term = app(quote! { Value }, &value_canon_term_args);

    let value_blanket_entries: Vec<(Ident, TokenStream)> = params
        .iter()
        .cloned()
        .chain(std::iter::once((
            term_id.clone(),
            quote! { #value_term_blanket + HasEval<__NF: #value_canon_term> },
        )))
        .collect();
    let value_blanket_decl = decls_with_lifetimes(lifetimes, &value_blanket_entries);

    let judgements = quote::quote_spanned! { dom.span() =>
        #[doc = "Evaluated canonical normal-form values (sealed)."]
        #[diagnostic::on_unimplemented(
            message = #canon_diag_msg,
            label = #canon_diag_label,
            note = #canon_diag_note
        )]
        pub trait Value #generics :
            Dtt::Value + #elim_trait + HasEval<__NF = Self> + formation::Gate
        {}

        #[doc = "The blanket witness of the value judgement."]
        impl<#canon_blanket_decl> #canon_applied for #term_id {}

        #term_decl_and_blanket

        #[doc = "Normalizable expressions (normalization by evaluation into `Value`)."]
        #[diagnostic::on_unimplemented(
            message = #value_diag_msg,
            label = #value_diag_label,
            note = #value_diag_note
        )]
        pub trait Expr #generics :
            Dtt::Expr + #value_term_self + HasEval<__NF: #value_canon_self>
        {}

        #[doc = "The blanket witness of the normalizable expression judgement."]
        impl<#value_blanket_decl> #value_applied for #term_id {}
    };

    let below_mod = below::emit_below_mod(z, &views, &params, &indices, table);

    let zenum_doc = format!(
        "The {dom_str} domain: formation, introduction, elimination, conversion, and the `Canonical`/`Term`/`Value` judgements."
    );
    let module_allow = module_allow();
    quote! {
        #[doc = #zenum_doc]
        #module_allow
        pub mod #dom {
            use super::*;

            #formation

            pub use formation::AsType;

            #intro

            #intro_use

            #(#ctor_lambda_defs)*

            #elim_mod

            pub use elim::{Elim, Matcher, Motive};

            #conv

            #judgements

            #below_mod

            #attached
        }
    }
}
