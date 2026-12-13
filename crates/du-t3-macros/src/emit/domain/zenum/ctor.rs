//! `zenum` constructor emitters: the introduction items (struct, seal, gate,
//! term marker, inferred type) and the conversion-position `HasElim` impl.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{CtorView, rewrite_self};
use crate::emit::render::{decls_with_lifetimes, impl_head, life_names, life_phantoms, phantom_tuple};
use crate::syntax::{Ctor, Zenum};
use crate::tokens::app;

/// Emit one constructor's introduction items (`struct`, `Sealed`, `Gate`,
/// `Expr`, `Eval`, `InferType`).
pub fn emit_intro_ctor(z: &Zenum, c: &Ctor, view: &CtorView) -> TokenStream {
    let dom = z.name.to_string();
    let cname = &c.name;
    let decl = decls_with_lifetimes(&z.lifetimes, &view.generics);
    let mut names: Vec<TokenStream> = life_names(&z.lifetimes);
    names.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
    let applied = app(quote! { #cname }, &names);
    let head = impl_head(&decl);
    let ctor_doc = format!("The {cname} constructor.");
    let struct_def = if c.runtime_fields.is_empty() {
        let field = if names.is_empty() {
            TokenStream::new()
        } else {
            let mut phantoms: Vec<TokenStream> = life_phantoms(&z.lifetimes);
            phantoms.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
            let tuple = phantom_tuple(&phantoms);
            quote! { (::core::marker::PhantomData<fn() -> #tuple>) }
        };
        quote_spanned! { cname.span() =>
            #[doc = #ctor_doc]
            pub struct #applied #field;
        }
    } else {
        let struct_generics = crate::emit::render::angle(&decl);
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
        quote_spanned! { cname.span() =>
            #[doc = #ctor_doc]
            pub struct #cname #struct_generics {
                #(pub #fnames: #ftys,)*
                #phantom_decl
            }

            #head #applied {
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
    let sealed_doc = format!("The {cname} constructor is sealed.");
    let gate_doc = format!("The {cname} constructor passes the gate.");
    let infer_doc = format!("The {cname} constructor infers the {dom} type.");
    quote_spanned! { cname.span() =>
        #struct_def

        #[doc = #sealed_doc]
        #head seal::Sealed for #applied {}

        #[doc = #gate_doc]
        #head Gate for #applied {}

        #[doc = "The constructor is an expression."]
        #head Dtt::Expr for #applied {
            type __DttExprKind = Dtt::ExprKind::ZenumCtor<#infer_target>;
        }

        #[doc = "The constructor is already in normal form."]
        #head Dtt::Eval for #applied {
            type __DttEvalOut = Self;
        }

        #[doc = #infer_doc]
        #head InferType for #applied {
            type Type = #infer_target;
        }
    }
}

/// Emit one constructor's conversion-position `HasElim` impl.
pub fn emit_conv_impl(z: &Zenum, c: &Ctor, view: &CtorView) -> TokenStream {
    let dom = z.name.to_string();
    let cname = &c.name;
    let decl = decls_with_lifetimes(&z.lifetimes, &view.generics);
    let mut names: Vec<TokenStream> = life_names(&z.lifetimes);
    names.extend(view.generics.iter().map(|(n, _)| quote! { #n }));
    let applied = app(quote! { #cname }, &names);
    let head = impl_head(&decl);
    let haselim = app(quote! { HasElim }, &view.ret_coords);
    let matcher = app(quote! { Matcher }, &view.ret_coords);
    let m = Ident::new("__M", Span::call_site());

    let idx_impls: Vec<TokenStream> = view
        .ret_indices
        .iter()
        .map(|(iname, val)| {
            let val_rw = rewrite_self(val, &dom);
            quote! { type #iname = #val_rw; }
        })
        .collect();

    let mut elim_args: Vec<TokenStream> = Vec::new();
    for (fname, _) in &view.fields {
        elim_args.push(quote! { #fname });
    }
    for (fname, raw_bound) in &view.fields {
        if crate::analyze::is_self_astrait(raw_bound, &dom) {
            elim_args.push(quote! { <#fname as #haselim>::Elim<#m> });
        }
    }
    let elim_rhs = app(quote! { #m::#cname }, &elim_args);
    let doc = format!("The eliminator on the {cname} constructor.");
    quote! {
        #[doc = #doc]
        #head #haselim for #applied {
            #(#idx_impls)*
            type Elim<#m: #matcher> = #elim_rhs;
        }
    }
}
