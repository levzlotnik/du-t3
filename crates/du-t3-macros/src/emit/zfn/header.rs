//! Clause-function headers (`zfn` and `zfn as Sig`), the direct-expression
//! clause, and the top-level `Self`-receiver diagnostic scan.

use proc_macro2::{Ident, Span, TokenStream};
use quote::quote;

use crate::analyze::{
    first_receiver_span, first_receiver_span_body, partition_telescope, Oblig,
};
use crate::emit::render::{
    angle, decls_with_lifetimes, impl_head, impl_head_spanned, life_names, where_ts,
};
use crate::emit::zfn::ctx::{eval_path, FnKind, Form};
use crate::syntax::{LifetimeParam, Zfn};
use crate::tokens::{app, path_ts};

/// The span of the first `Self` in a top-level `zfn`: a parameter named
/// `Self`, or the first receiver mention in the parameter bounds, the result
/// bound, the `where` clause, the `use` items, or the body (runtime `fn`
/// bodies of struct literals excluded, where Rust's own `Self` is legal).
pub fn top_level_receiver_span(f: &Zfn) -> Option<Span> {
    if let Some(p) = f.args.iter().find(|p| p.name == "Self") {
        return Some(p.name.span());
    }
    let mut scan = f.ret.clone();
    scan.extend(f.where_preds.iter().cloned());
    scan.extend(f.uses.iter().cloned());
    for p in &f.args {
        scan.extend(p.bound.clone());
    }
    first_receiver_span(&scan).or_else(|| first_receiver_span_body(&f.body))
}

/// Emit the header items of a clause-function module, dispatching on the
/// `zfn` / `zfn as Sig` surface form.
pub fn header_items(kind: &FnKind) -> TokenStream {
    match &kind.form {
        Form::Plain => zfn_header_items(
            &kind.lifetimes,
            &kind.telescope,
            &kind.ret,
            &kind.all_sig_obligs(),
        ),
        Form::AsSig(sig_segs) => zfn_as_header_items(kind, sig_segs),
    }
}

/// Emit the standalone `zfn` / `_match_k` header under the `Body: Eval<AllArgs...>` ABI.
fn zfn_header_items(
    lifetimes: &[LifetimeParam],
    telescope: &[(Ident, TokenStream)],
    ret: &TokenStream,
    obligs: &[Oblig],
) -> TokenStream {
    let decl = decls_with_lifetimes(lifetimes, telescope);
    let mut arg_names: Vec<TokenStream> = life_names(lifetimes);
    arg_names.extend(telescope.iter().map(|(n, _)| quote! { #n }));
    let eval_generics = angle(&decl);
    let eval_applied = app(quote! { Eval }, &arg_names);
    let sig_where = where_ts(obligs);
    quote! {
        #[doc = "The canonical clause-function body marker."]
        pub struct Body;

        #[doc = "The function-space judgement over all input arguments."]
        pub trait Eval #eval_generics #sig_where {
            #[doc = "The output judgement."]
            type Out: #ret;
        }

        #[doc = "The public ABI."]
        pub type Call #eval_generics #sig_where = <Body as #eval_applied>::Out;
    }
}

/// Emit the `zfn as Sig` header under the `Body: Eval<AllArgs...>` ABI:
/// orphan-safe `Body`, `Sig::Interface`, `AsTerm`, re-exported `Sig::Eval`,
/// and `Call`.
fn zfn_as_header_items(kind: &FnKind, sig_segs: &[Ident]) -> TokenStream {
    let sig = path_ts(sig_segs);
    let lifetimes = &kind.lifetimes;
    let telescope = &kind.telescope;
    let (targ_idents, _) = partition_telescope(telescope);
    let targ_entries: Vec<(Ident, TokenStream)> = targ_idents
        .iter()
        .map(|n| (n.clone(), quote! { Type }))
        .collect();
    let targ_decl = decls_with_lifetimes(lifetimes, &targ_entries);
    let targ_generics = angle(&targ_decl);
    let mut targs: Vec<TokenStream> = life_names(lifetimes);
    targs.extend(targ_idents.iter().map(|n| quote! { #n }));
    let mut arg_names: Vec<TokenStream> = life_names(lifetimes);
    arg_names.extend(telescope.iter().map(|(n, _)| quote! { #n }));
    let all_decls = decls_with_lifetimes(lifetimes, telescope);
    let all_generics = angle(&all_decls);
    let sig_where = where_ts(&kind.all_sig_obligs());

    let iface_ref = app(quote! { #sig::Interface }, &targs);
    let lam_args: Vec<TokenStream> = targs
        .iter()
        .cloned()
        .chain(std::iter::once(quote! { Body }))
        .collect();
    let lambda_body = app(quote! { #sig::Lambda }, &lam_args);
    let eval_applied = app(quote! { #sig::Eval }, &arg_names);
    let t_impl_head = impl_head(&targ_decl);

    quote! {
        #[doc = "The clause-function body — a local type, so the interface and clause impls are orphan-safe in any crate."]
        pub struct Body;

        #[doc = "The body implements the signature's interface."]
        #t_impl_head #iface_ref for Body {}

        #[doc = "The clause-function as a term of the signature domain."]
        pub type AsTerm #targ_generics = #lambda_body;

        #[doc = "The signature's evaluation trait — re-exported so `Callee::Body: Callee::Eval<Args...>` works uniformly."]
        pub use #sig::Eval;

        #[doc = "The public ABI: direct call onto the local body."]
        pub type Call #all_generics #sig_where = <Body as #eval_applied>::Out;
    }
}

/// Render the single clause of a non-direct-param-match body.
pub fn direct_clause(kind: &FnKind, out: &TokenStream, obligs: &[Oblig], span: Span) -> TokenStream {
    let decl = decls_with_lifetimes(&kind.lifetimes, &kind.telescope);
    let head = impl_head_spanned(&decl, span);
    let where_clause = where_ts(obligs);
    let mut names: Vec<TokenStream> = life_names(&kind.lifetimes);
    names.extend(kind.telescope.iter().map(|(n, _)| quote! { #n }));
    let eval_path = eval_path(&kind.form, &names);
    quote::quote_spanned! { span =>
        #[doc = "The single clause: the body; callee obligations ride the where-clauses."]
        #head #eval_path for Body #where_clause {
            type Out = #out;
        }
    }
}
