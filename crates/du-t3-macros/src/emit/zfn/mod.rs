//! Emission for clause-functions (`zfn` and `zfn as Sig`) under the
//! `Body: Eval<AllArgs...>` ABI: direct clauses, pattern matches (including
//! ATB-indexed `zenum` matches, arbitrary scrutinee expressions, inferred
//! scrutinee types, and nested matches), `ComputeBlock` `let`-telescopes with
//! composable tails, `_struct_k` struct-literal carriers (both whole-body and
//! inline in expressions), explicit `where` predicates, and `Unit`-motive
//! `Matcher` exhaustiveness witnesses.

mod block;
mod clauses;
mod ctx;
mod header;
mod match_emit;
mod meta;
mod struct_lit;
mod witness;

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};

use crate::analyze::{collect_calls, dedup_obligs, resolve_scrut};
use crate::diagnostics::{compile_error, Error};
use crate::emit::oblig::user_where_obligs;
use crate::emit::render::module_allow;
use crate::syntax::{Body, Match, Zfn};
use crate::tokens::{first_span, single_ident};

use ctx::{collect_sig_obligs, FnKind, Form, Lowered, Lowering, Recursion};

/// Extract a representative surface span for a `Body`.
fn body_span(b: &Body, fallback: Span) -> Span {
    match b {
        Body::Expr(e) => first_span(e).unwrap_or(fallback),
        Body::Match(m) => m.span,
        Body::Lets(lets, tail) => lets
            .first()
            .map_or_else(|| body_span(tail, fallback), |l| l.span),
        Body::StructLit(sl) => sl.span,
    }
}

/// Emit one top-level `zfn` or `zfn as Sig` module (a sibling of the user's
/// other items, reaching their scope through `use super::*;`). The `Self`
/// receiver only exists inside `impl Dom { ... }`, so a `Self` anywhere in a
/// top-level `zfn` is reported on its own span.
pub fn emit_zfn(f: &Zfn) -> TokenStream {
    if let Some(span) = header::top_level_receiver_span(f) {
        return compile_error(
            span,
            "du_t3::program!: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`; write the parameter's bound explicitly",
        );
    }
    emit_zfn_at(f, Nesting::InParent)
}

/// Emit one associated `zfn` or `zfn as Sig` of an `impl Dom { ... }` block:
/// a `pub mod` nested inside `pub mod Dom` (see `Nesting::InDomain`).
pub fn emit_zfn_in(f: &Zfn, dom: &Ident) -> TokenStream {
    emit_zfn_at(f, Nesting::InDomain(dom))
}

/// Where an emitted clause-function module lives, which decides how it
/// reaches the names it needs.
#[derive(Clone, Copy)]
pub enum Nesting<'a> {
    /// A child of a module that already carries the needed names — the
    /// user's scope for a top-level `zfn`, or the enclosing clause-function
    /// module for a minted `_match_k`: a single `use super::*;` reaches them.
    InParent,
    /// Inside the `pub mod Dom` of an `impl Dom` block. The module reaches
    /// the user's scope with `use super::super::*;` (skipping `Dom`'s ABI
    /// names, so they never collide by glob), and binds two names explicitly:
    /// `Dom` itself (so `Dom::...` paths and `use Dom::intro::*` resolve to
    /// the enclosing domain even when a prelude type has the same name) and
    /// the module's own name (so recursive `Name::Call<...>` always denotes
    /// this function, never an outer item of the same name).
    InDomain(&'a Ident),
}

/// Emit one `zfn` or `zfn as Sig` module at the given nesting.
fn emit_zfn_at(f: &Zfn, nesting: Nesting<'_>) -> TokenStream {
    let telescope = crate::syntax::Param::telescope(&f.args);
    let sig_obligs = collect_sig_obligs(&telescope, &f.ret);
    let user_obligs = match user_where_obligs(&telescope, &f.where_preds) {
        Ok(obligs) => obligs,
        Err(e) => return e.into_compile_error(),
    };
    let mut all_obligs = sig_obligs.clone();
    all_obligs.extend(user_obligs.iter().cloned());
    let recursion = Recursion::new(&f.name, &f.lifetimes, &telescope, dedup_obligs(all_obligs));
    let kind = FnKind {
        form: Form::from_sig(&f.sig),
        lifetimes: f.lifetimes.clone(),
        telescope: telescope.clone(),
        ret: f.ret.clone(),
        sig_obligs,
        user_obligs,
        recursion,
    };
    if let Body::Match(m) = &f.body {
        if let Some(id) = single_ident(&m.scrut) {
            if let Some(scrut_slot) = telescope.iter().position(|(n, _)| *n == id) {
                let resolved = match resolve_scrut(m, &telescope) {
                    Ok(resolved) => resolved,
                    Err(e) => return e.into_compile_error(),
                };
                let atb_names = resolved
                    .parsed
                    .atbs
                    .iter()
                    .map(|a| a.name.to_string())
                    .collect::<Vec<_>>();
                let meta = meta::top_zfn_meta(&kind.form, Some(scrut_slot), &atb_names);
                return emit_match_module(&MatchModule {
                    module: &f.name,
                    kind: &kind,
                    scrut_slot: Some(scrut_slot),
                    m,
                    scrut_ty: &resolved.ty,
                    match_idx: 0,
                    uses: &f.uses,
                    meta: &meta,
                    attrs: &f.attrs,
                    nesting,
                });
            }
        }
    }
    let header = header::header_items(&kind);
    let mut lowering = Lowering::new();
    let lowered = match lower_body(&f.body, &kind, &telescope, &kind.ret, &mut lowering) {
        Ok(v) => v,
        Err(e) => return e.into_compile_error(),
    };
    let mut obligs = kind.sig_obligs.clone();
    obligs.extend(kind.user_obligs.iter().cloned());
    obligs.extend(lowered.obligs);
    let obligs = dedup_obligs(obligs);
    let bspan = body_span(&f.body, f.name.span());
    let clause = header::direct_clause(&kind, &lowered.expr, &obligs, bspan);
    let module_doc = match kind.form.sig() {
        Some(sig) => {
            let sig_name = sig
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join("::");
            format!(
                "The {} clause-function: a zfn against the {sig_name} signature, lowered onto a local body.",
                f.name
            )
        }
        None => format!(
            "The {} clause-function: lowered from its zfn into Eval clauses.",
            f.name
        ),
    };
    let meta = meta::top_zfn_meta(&kind.form, None, &[]);
    let marker = meta::zfn_marker(f.name.span());
    let child_mods = lowering.mods;
    wrap_zfn_module(&ModuleConfig {
        module: &f.name,
        span: f.name.span(),
        module_doc: &module_doc,
        hidden: false,
        meta: &meta,
        marker: Some(&marker),
        uses: &f.uses,
        attrs: &f.attrs,
        header: &header,
        witness: None,
        clauses: &[clause],
        child_mods: &child_mods,
        nesting,
    })
}

/// Lower any body form (expression, nested or expression-scrutinee match,
/// `let` compute block, or struct literal) to its expression and obligations.
/// Inline struct literals inside expressions are minted as sibling `_struct_k`
/// carrier modules into the `Lowering` sink.
pub fn lower_body(
    b: &Body,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    ctx: &mut Lowering,
) -> Result<Lowered, Error> {
    match b {
        Body::Expr(e) => {
            let lowered = struct_lit::rewrite_inline_struct_lits(e, ambient, &kind.recursion, ctx)?;
            let mut all = kind.recursion.instantiate(&lowered.expr);
            all.extend(collect_calls(&lowered.expr, ambient));
            all.extend(lowered.obligs);
            Ok(Lowered {
                expr: lowered.expr,
                obligs: dedup_obligs(all),
            })
        }
        Body::Match(inner) => match_emit::lower_nested_match(inner, kind, ambient, ret_bound, ctx),
        Body::Lets(lets, tail) => {
            if lets.is_empty() {
                return lower_body(tail, kind, ambient, ret_bound, ctx);
            }
            block::lower_block(lets, tail, kind, ambient, ret_bound, ctx)
        }
        Body::StructLit(sl) => struct_lit::lower_struct_lit(sl, ambient, &kind.recursion, ctx),
    }
}

/// The configuration of one emitted clause-function module wrapper.
struct ModuleConfig<'a> {
    /// The module name.
    module: &'a Ident,
    /// The anchoring span.
    span: Span,
    /// The module doc comment.
    module_doc: &'a str,
    /// Whether the module is `#[doc(hidden)]`.
    hidden: bool,
    /// The `__DTT_META` string.
    meta: &'a str,
    /// The DTT marker items (top-level modules only).
    marker: Option<&'a TokenStream>,
    /// Leading `use ...;` items.
    uses: &'a [TokenStream],
    /// Surface attributes (doc comments included).
    attrs: &'a TokenStream,
    /// The header items.
    header: &'a TokenStream,
    /// The exhaustiveness witness, when this is a match module.
    witness: Option<&'a TokenStream>,
    /// The clause impls.
    clauses: &'a [TokenStream],
    /// Minted child modules.
    child_mods: &'a [TokenStream],
    /// The scope-import mode.
    nesting: Nesting<'a>,
}

/// Wrap header, optional marker, metadata, optional witness, clauses, and child
/// modules in a `pub mod` carrying the standard lint allowances (see
/// `emit::render::module_allow`).
fn wrap_zfn_module(c: &ModuleConfig<'_>) -> TokenStream {
    let use_items: Vec<TokenStream> = c.uses.iter().map(|u| quote! { use #u; }).collect();
    let doc_hidden = if c.hidden {
        quote! { #[doc(hidden)] }
    } else {
        TokenStream::new()
    };
    let lint = module_allow();
    let attrs = c.attrs.clone();
    let meta = meta::meta_const(c.span, c.meta);
    let module = c.module;
    let module_doc = c.module_doc;
    let marker = c.marker;
    let header = c.header;
    let witness = c.witness;
    let scope = match c.nesting {
        Nesting::InParent => quote! { use super::*; },
        Nesting::InDomain(dom) => quote! {
            use super::super::*;
            #[allow(unused_imports)]
            use super::super::#dom;
            #[allow(unused_imports)]
            use super::#module as #module;
        },
    };
    let clauses = c.clauses;
    let child_mods = c.child_mods;
    let span = c.span;
    quote_spanned! { span =>
        #attrs
        #[doc = #module_doc]
        #doc_hidden
        #lint
        pub mod #module {
            #scope
            #(#use_items)*

            #meta

            #marker

            #header

            #witness

            #(#clauses)*

            #(#child_mods)*
        }
    }
}

/// The configuration of one emitted match module.
struct MatchModule<'a> {
    /// The module name (the `zfn` name at match 0, `_match_k` otherwise).
    module: &'a Ident,
    /// The enclosing function signature.
    kind: &'a FnKind,
    /// The scrutinee parameter slot, when the scrutinee is a parameter.
    scrut_slot: Option<usize>,
    /// The match being lowered.
    m: &'a Match,
    /// The resolved scrutinee type.
    scrut_ty: &'a TokenStream,
    /// The match index (0 for the function's own match).
    match_idx: usize,
    /// Leading `use ...;` items.
    uses: &'a [TokenStream],
    /// The `__DTT_META` string.
    meta: &'a str,
    /// Surface attributes (doc comments included).
    attrs: &'a TokenStream,
    /// The scope-import mode.
    nesting: Nesting<'a>,
}

/// Emit a module owning the clauses of one match (the `zfn` module itself for
/// match 0, or a `_match_k` child module for nested / expression-scrutinee
/// matches); `scrut_ty` is the resolved scrutinee type. A minted `_match_k`
/// is emitted with no attributes under `Nesting::InParent`.
fn emit_match_module(c: &MatchModule<'_>) -> TokenStream {
    let kind = c.kind;
    let m = c.m;
    let header = header::header_items(kind);
    let witness = witness::emit_witness(
        m,
        c.match_idx,
        c.scrut_slot,
        &kind.lifetimes,
        &kind.telescope,
        c.scrut_ty,
        &kind.all_sig_obligs(),
    );

    let mut lowering = Lowering::new();
    let mut clauses: Vec<TokenStream> = Vec::new();
    for (i, arm) in m.arms.iter().enumerate() {
        let clause = match clauses::emit_clause(
            kind,
            c.scrut_slot,
            c.scrut_ty,
            m.span,
            arm,
            &mut lowering,
        ) {
            Ok(clause) => clause,
            Err(e) => e.into_compile_error(),
        };
        let ctor_name = arm
            .ctor
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join("::");
        let doc = format!("Clause {}: the `{ctor_name}` arm.", i + 1);
        clauses.push(quote_spanned! { arm.span =>
            #[doc = #doc]
            #clause
        });
    }

    let module_doc = if c.match_idx == 0 {
        match kind.form.sig() {
            Some(sig) => {
                let sig_name = sig
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                format!(
                    "The {} clause-function: a zfn against the {sig_name} signature, lowered from its match onto the local body.",
                    c.module
                )
            }
            None => format!(
                "The {} clause-function: lowered from its zfn match into Eval clauses.",
                c.module
            ),
        }
    } else {
        format!(
            "The nested match {}: a local clause-function over the scrutinee and captures.",
            c.match_idx
        )
    };
    let mod_span = if c.match_idx == 0 {
        c.module.span()
    } else {
        m.span
    };
    let marker = (c.match_idx == 0).then(|| meta::zfn_marker(c.module.span()));
    let child_mods = lowering.mods;
    wrap_zfn_module(&ModuleConfig {
        module: c.module,
        span: mod_span,
        module_doc: &module_doc,
        hidden: c.match_idx > 0,
        meta: c.meta,
        marker: marker.as_ref(),
        uses: c.uses,
        attrs: c.attrs,
        header: &header,
        witness: Some(&witness),
        clauses: &clauses,
        child_mods: &child_mods,
        nesting: c.nesting,
    })
}
