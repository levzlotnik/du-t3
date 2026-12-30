//! `zstruct` elimination module: both `elim::small` (term-level) and
//! `elim::large` (universe-bumped `Type`-level) eliminators.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::analyze::bound_implies_has_eval;
use crate::emit::render::{angle, decls_with_lifetimes, impl_head, life_names, life_phantoms};
use crate::syntax::LifetimeParam;
use crate::tokens::app;

/// The token inputs of a `zstruct` elimination module.
pub struct ElimConfig<'a> {
    /// Domain name (for diagnostic messages).
    pub dom_str: &'a str,
    /// Lifetimes declared on the `zstruct`.
    pub lifetimes: &'a [LifetimeParam],
    /// Translated parameter `(name, bound)` pairs.
    pub params: &'a [(Ident, TokenStream)],
    /// The domain's generic parameter list (`<...>` or empty).
    pub generics: &'a TokenStream,
    /// `Motive<Params...>`.
    pub motive: &'a TokenStream,
    /// `Matcher<Params...>`.
    pub matcher: &'a TokenStream,
    /// `Intro<Params...>`.
    pub intro_trait: &'a TokenStream,
    /// `Elim<Params...>`.
    pub elim_trait: &'a TokenStream,
    /// `Interface<Params...>`.
    pub iface_ref: &'a TokenStream,
    /// `Data<Params..., I>`.
    pub data_app: &'a TokenStream,
    /// `AsType<Params...>`.
    pub as_type: &'a TokenStream,
    /// The explicit `where` clause (empty or `where ...`).
    pub user_where: &'a TokenStream,
}

/// Emit the `elim` submodule of a `zstruct` (`elim::{small, large}`).
pub fn emit_elim_mod(c: &ElimConfig<'_>) -> TokenStream {
    let ElimConfig {
        dom_str,
        lifetimes,
        params,
        generics,
        motive,
        matcher,
        intro_trait,
        elim_trait,
        iface_ref,
        data_app,
        as_type,
        user_where,
    } = c;
    let i_ident = Ident::new("I", Span::call_site());
    let elim_m_ident = Ident::new("__M", Span::call_site());

    let seal_diag_msg = format!(
        "`{{Self}}` cannot implement the `Sealed` trait of the `{dom_str}` domain: DTT domains are closed to external implementors"
    );
    let seal_diag_label = format!("`Sealed` is closed to types outside the `{dom_str}` domain");
    let seal_diag_note =
        "only the domain's own data carriers and lifts are `Sealed`, preserving the DTT closed-world invariant";

    let mut names: Vec<TokenStream> = life_names(lifetimes);
    names.extend(params.iter().map(|(n, _)| quote! { #n }));

    let large_super_elim = app(quote! { super::large::Elim }, &names);

    let unb_pairs: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, b)| {
            let ub = if crate::emit::domain::zstruct::has_maybe_sized(b) {
                quote! { ?Sized }
            } else {
                TokenStream::new()
            };
            (n.clone(), ub)
        })
        .collect();
    let unb_decl = decls_with_lifetimes(lifetimes, &unb_pairs);
    let unb_head = impl_head(&unb_decl);

    let nf_pairs: Vec<(Ident, TokenStream)> = params
        .iter()
        .map(|(n, b)| {
            let nb = if bound_implies_has_eval(b) {
                quote! { HasEval }
            } else if crate::emit::domain::zstruct::has_maybe_sized(b) {
                quote! { ?Sized }
            } else {
                TokenStream::new()
            };
            (n.clone(), nb)
        })
        .collect();
    let nf_decl = decls_with_lifetimes(lifetimes, &nf_pairs);
    let nf_head = impl_head(&nf_decl);
    let mut nf_args: Vec<TokenStream> = life_names(lifetimes);
    for (n, b) in *params {
        if bound_implies_has_eval(b) {
            nf_args.push(quote! { Eval<#n> });
        } else {
            nf_args.push(quote! { #n });
        }
    }

    let typed_decl = decls_with_lifetimes(lifetimes, params);
    let typed_head = impl_head(&typed_decl);

    let sort_bump_app = app(quote! { SortBump }, &names);
    let sort_bump_nf = app(quote! { SortBump }, &nf_args);
    let sort_bump_def = if unb_decl.is_empty() {
        quote! { pub struct SortBump; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(unb_pairs.iter().map(|(n, _)| quote! { #n }));
        quote! { pub struct SortBump<#unb_decl>(::core::marker::PhantomData<(#(::core::marker::PhantomData<fn() -> #ph>),*)>); }
    };

    let larger_type_trait = app(quote! { LargerType }, &names);
    let ltype_id = Ident::new("__LType", Span::call_site());
    let out_ty_id = Ident::new("__OutTy", Span::call_site());

    let mut li_params = params.to_vec();
    li_params.push((ltype_id.clone(), larger_type_trait.clone()));
    let li_decl = decls_with_lifetimes(lifetimes, &li_params);
    let li_generics = angle(&li_decl);

    let mut sw_unb = unb_pairs.clone();
    sw_unb.push((out_ty_id.clone(), TokenStream::new()));
    let sw_unb_decl = decls_with_lifetimes(lifetimes, &sw_unb);
    let sw_unb_head = impl_head(&sw_unb_decl);
    let mut sw_names = names.clone();
    sw_names.push(quote! { #out_ty_id });
    let sw_app = app(quote! { SortWrap }, &sw_names);
    let mut sw_ph: Vec<TokenStream> = life_phantoms(lifetimes);
    sw_ph.extend(sw_unb.iter().map(|(n, _)| quote! { #n }));

    let mut sw_typed = params.to_vec();
    sw_typed.push((out_ty_id.clone(), quote! { Type }));
    let sw_typed_decl = decls_with_lifetimes(lifetimes, &sw_typed);
    let sw_typed_head = impl_head(&sw_typed_decl);

    let mut li_sort_args = names.clone();
    li_sort_args.push(sort_bump_app.clone());
    let li_sort_app = app(quote! { LargeInfer }, &li_sort_args);

    let mut li_data_args = names.clone();
    li_data_args.push(quote! { <Self::Motive as #motive>::At<#data_app> });
    let li_data_bound = app(quote! { LargeInfer }, &li_data_args);

    let mut li_self_args = names.clone();
    li_self_args.push(quote! { <#elim_m_ident::Motive as #motive>::At<Self> });
    let li_self_bound = app(quote! { LargeInfer }, &li_self_args);

    let dm_def = if unb_decl.is_empty() {
        quote! { pub struct DefaultMotive; }
    } else {
        let mut ph: Vec<TokenStream> = life_phantoms(lifetimes);
        ph.extend(unb_pairs.iter().map(|(n, _)| quote! { #n }));
        quote! { pub struct DefaultMotive<#unb_decl>(::core::marker::PhantomData<(#(::core::marker::PhantomData<fn() -> #ph>),*)>); }
    };
    let dm_app = app(quote! { DefaultMotive }, &names);

    quote! {
        #[doc = "The elimination position: small (term-level) and large (universe-bumped) eliminators."]
        pub mod elim {
            use super::*;

            #[doc = "Small (term-level) elimination into `Type`."]
            pub mod small {
                use super::*;

                #[doc = "The small motive family over points of the domain."]
                pub trait Motive #generics : Dtt::SmallMotive #user_where {
                    #[doc = "The motive's value at a point."]
                    type At<__P: #elim_trait>: Type;
                }

                #[doc = "The small match arms record: the single data arm, at the interface witness."]
                pub trait Matcher #generics : Dtt::SmallMatcher #user_where {
                    #[doc = "The matcher's motive."]
                    type Motive: #motive;

                    #[doc = "The data arm."]
                    type Data<#i_ident: #iface_ref>: InferType<Type: IsDefEq<<Self::Motive as #motive>::At<#data_app>>>;
                }

                #[doc = "The small eliminator (inherits `large::Elim`)."]
                pub trait Elim #generics : #large_super_elim + Dtt::SmallEliminator + Sized #user_where {
                    #[doc = "The eliminator's recursion, checked at the motive's value on Self."]
                    type Rec<#elim_m_ident: #matcher>: InferType<Type: IsDefEq<<#elim_m_ident::Motive as #motive>::At<Self>>>;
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

                #[doc = "Lifted universe sort for large elimination of this record."]
                pub trait LargerType #generics : Type + Gate + Dtt::LargerType #user_where {}

                #[doc = "Canonical lifted universe sort former."]
                #sort_bump_def

                #unb_head Dtt::Expr for #sort_bump_app {
                    type __DttExprKind = Dtt::ExprKind::SortBump<#as_type>;
                }
                #nf_head HasEval for #sort_bump_app {
                    type __NF = #sort_bump_nf;
                }
                #typed_head Type for #sort_bump_app #user_where {}
                #typed_head seal::Sealed for #sort_bump_app #user_where {}
                #typed_head #larger_type_trait for #sort_bump_app #user_where {}

                #[doc = "Tarski-style code in `LType: LargerType` decoding to `__DttUnwrap: Type`."]
                pub trait LargeInfer #li_generics : InferType<Type: IsDefEq<#ltype_id>> + Dtt::LargeInfer #user_where {
                    #[doc = "The decoded `Type` produced by large elimination."]
                    type __DttUnwrap: Type;
                }

                #[doc = "Canonical wrapper encoding any `Type` into `SortBump`."]
                pub struct SortWrap<#sw_unb_decl>(::core::marker::PhantomData<(#(::core::marker::PhantomData<fn() -> #sw_ph>),*)>);

                #sw_unb_head Dtt::Expr for #sw_app {
                    type __DttExprKind = Dtt::ExprKind::SortWrap<#as_type>;
                }
                #sw_typed_head InferType for #sw_app #user_where {
                    type Type = #sort_bump_app;
                }
                #sw_typed_head #li_sort_app for #sw_app #user_where {
                    type __DttUnwrap = #out_ty_id;
                }

                #[doc = "The large motive family over points of the domain."]
                pub trait Motive #generics : Dtt::LargeMotive #user_where {
                    #[doc = "The motive's lifted sort at a point."]
                    type At<__P: #elim_trait>: #larger_type_trait;
                }

                #[doc = "The large match arms record: the single data arm."]
                pub trait Matcher #generics : Dtt::LargeMatcher #user_where {
                    #[doc = "The matcher's large motive."]
                    type Motive: #motive;

                    #[doc = "The data arm."]
                    type Data<#i_ident: #iface_ref>: #li_data_bound;
                }

                #[doc = "The large eliminator: every canonical record point eliminates into `LargeInfer`."]
                pub trait Elim #generics : #intro_trait + Dtt::LargeEliminator + Sized #user_where {
                    #[doc = "The eliminator's large recursion."]
                    type Rec<#elim_m_ident: #matcher>: #li_self_bound;
                }

                #[doc = "Default large motive mapping every point to `SortBump`."]
                #dm_def

                #unb_head Dtt::Expr for #dm_app {
                    type __DttExprKind = Dtt::ExprKind::DefaultMotive<#as_type>;
                }
                #typed_head #motive for #dm_app #user_where {
                    type At<__P: #elim_trait> = #sort_bump_app;
                }
            }

            pub use small::{Elim, Matcher, Motive};
        }
    }
}
