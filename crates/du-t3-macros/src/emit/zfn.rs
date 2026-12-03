//! Emission for clause-functions (`zfn` and `zfn as Sig`) under the
//! `Body: Eval<AllArgs...>` ABI: direct clauses, pattern matches (including
//! ATB-indexed `zenum` matches, arbitrary scrutinee expressions, inferred
//! scrutinee types, and nested matches), `ComputeBlock` `let`-telescopes with
//! composable tails, `_struct_k` struct-literal carriers (both whole-body and
//! inline in expressions), explicit `where` predicates, and `Unit`-motive
//! `Matcher` exhaustiveness witnesses.

use proc_macro2::{Delimiter, Group, Ident, Span, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{
    app, astrait_to_astype, capture_closure, collect_calls, collect_self_call_args,
    dedup_obligs, find_typecheck_arg, first_receiver_span, first_receiver_span_body,
    has_astrait, has_interface, is_type_bound, path_ts, recognize_inline_struct_lit,
    rewrite_scope, same_tokens, scan_body, scan_match, scan_match_arms_and_ty, scan_struct_lit,
    scrut_has_elim_no_atbs, single_ident, split_pat_args, split_scrut_type,
    strip_scrut_atb_bounds, subst_lets, subst_param, token_occurs, Oblig, ScrutType,
};
use crate::convention::names;
use crate::diagnostics::{compile_error, Error};
use crate::emit::{
    angle, assoc_type_decl, impl_head, impl_head_spanned, module_allow, phantom_tuple, ts_decls,
    where_obligs, where_ts,
};
use crate::parse::parse_lit_items;
use crate::syntax::{Arm, Body, Let, LitItem, Match, StructLit, Zfn};

/// Extract the leading token span of a `TokenStream`, falling back to `fallback`.
fn first_span(ts: &TokenStream, fallback: Span) -> Span {
    ts.clone()
        .into_iter()
        .next()
        .map_or(fallback, |tt| tt.span())
}

/// Extract a representative surface span for a `Body`.
fn body_span(b: &Body, fallback: Span) -> Span {
    match b {
        Body::Expr(e) => first_span(e, fallback),
        Body::Match(m) => m.span,
        Body::Lets(lets, tail) => lets
            .first()
            .map_or_else(|| body_span(tail, fallback), |l| l.span),
        Body::StructLit(sl) => sl.span,
    }
}

/// Collect signature obligations from parameter bounds and the return bound.
fn collect_sig_obligs(telescope: &[(Ident, TokenStream)], ret: &TokenStream) -> Vec<Oblig> {
    let mut out = Vec::new();
    for (_, b) in telescope {
        out.extend(collect_calls(b, telescope));
    }
    out.extend(collect_calls(ret, telescope));
    dedup_obligs(out)
}

/// The explicit `where` obligations of a `zfn`: the normalized predicates plus
/// the callee obligations of every call they mention (those calls must be
/// well-formed wherever the predicates ride, including each match clause).
fn user_where_obligs(
    telescope: &[(Ident, TokenStream)],
    where_preds: &[TokenStream],
) -> Result<Vec<Oblig>, Error> {
    let mut out = where_obligs(where_preds)?;
    for p in where_preds {
        out.extend(collect_calls(p, telescope));
    }
    Ok(dedup_obligs(out))
}

/// Emit the uniform `Dtt::Meta::Interface` + `Dtt::IsDtt<Dtt::MetaKind::Zfn>`
/// registration on `Body` for both standalone `zfn` and `zfn as Sig`.
fn dtt_zfn_marker(span: Span) -> TokenStream {
    quote_spanned! { span =>
        #[doc = "The body carries its DTT meta-kind."]
        impl Dtt::Meta::Interface for Body {
            type Kind = Dtt::MetaKind::Zfn;
        }

        #[doc = "The body registers with the uniform DTT discovery trait."]
        impl Dtt::IsDtt<Dtt::MetaKind::Zfn> for Body {}
    }
}

/// Format the `__DTT_META` string for a top-level `zfn` or `zfn as Sig`.
fn top_zfn_meta(
    sig: &Option<Vec<Ident>>,
    scrut_slot: Option<usize>,
    atb_names: &[String],
) -> String {
    let mut s = match sig {
        Some(segs) => {
            let p = segs
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join("::");
            format!("kind=zfn_as;sig={p}")
        }
        None => "kind=zfn".to_string(),
    };
    if let Some(slot) = scrut_slot {
        s.push_str(&format!(";scrut_slot={slot}"));
    }
    if !atb_names.is_empty() {
        s.push_str(&format!(";atbs={}", atb_names.join(",")));
    }
    s
}

/// Per-module counter state for minted child modules (`_block_k`, `_match_k`,
/// `_struct_k`).
struct St {
    /// Next `_block_k` index (starts at 0).
    block_counter: usize,
    /// Last minted nested `_match_k` index (starts at 0, so first nested match
    /// is `_match_1`).
    match_counter: usize,
    /// Next `_struct_k` index (starts at 0).
    struct_counter: usize,
}

impl St {
    fn new() -> Self {
        Self {
            block_counter: 0,
            match_counter: 0,
            struct_counter: 0,
        }
    }
}

/// Signature info of the enclosing top-level `zfn` for instantiating its
/// `sig_obligs` at recursive self-call sites.
#[derive(Clone)]
struct SelfSig {
    /// Top-level `zfn` module name.
    name: String,
    /// Top-level `zfn` telescope parameter names and optional base `AsTrait`
    /// bounds (for qualifying `Param::Assoc` when substituted with a compound
    /// type).
    params: Vec<(String, Option<TokenStream>)>,
    /// Top-level `zfn` signature obligations (from its param and return bounds).
    obligs: Vec<Oblig>,
}

impl SelfSig {
    fn from_zfn(name: &Ident, telescope: &[(Ident, TokenStream)], obligs: &[Oblig]) -> Self {
        let params = telescope
            .iter()
            .map(|(n, b)| {
                let qual = split_scrut_type(b).map(|st| scrut_has_elim_no_atbs(&st));
                (n.to_string(), qual)
            })
            .collect();
        Self {
            name: name.to_string(),
            params,
            obligs: obligs.to_vec(),
        }
    }

    /// Instantiate `self.obligs` for every recursive call `SelfName::Call<args...>`
    /// appearing in `ts`.
    fn instantiate_self_calls(&self, ts: &TokenStream) -> Vec<Oblig> {
        if self.obligs.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for call_args in collect_self_call_args(ts, &self.name) {
            if call_args.len() != self.params.len() {
                continue;
            }
            for ob in &self.obligs {
                let mut pred = ob.pred.clone();
                for ((pname, pqual), arg) in self.params.iter().zip(call_args.iter()) {
                    pred = subst_param(&pred, pname, arg, pqual.as_ref());
                }
                out.push(Oblig { pred });
            }
        }
        out
    }
}

/// Emit-facing view of a clause-function (top-level or nested `_match_k`).
struct FnKind {
    /// Signature path when written `zfn as Sig`.
    sig: Option<Vec<Ident>>,
    /// Input telescope `(name, bound)` in declaration order.
    telescope: Vec<(Ident, TokenStream)>,
    /// Declared result bound.
    ret: TokenStream,
    /// Obligations derived from this module's own parameter and return bounds
    /// (callee calls in the signature).
    sig_obligs: Vec<Oblig>,
    /// Explicit user `where` predicates of the top-level `zfn`, together with
    /// the callee obligations of the calls they mention (empty for minted
    /// child modules, whose callers already carry them). Unlike telescope and
    /// return obligations they always ride each clause, in scrutinee-substituted
    /// form, so the predicates stay well-formed there.
    user_obligs: Vec<Oblig>,
    /// Enclosing top-level `zfn` signature for self-call obligation instantiation.
    self_sig: SelfSig,
}

impl FnKind {
    /// All signature obligations (derived, then explicit), deduplicated.
    fn all_sig_obligs(&self) -> Vec<Oblig> {
        let mut all = self.sig_obligs.clone();
        all.extend(self.user_obligs.iter().cloned());
        dedup_obligs(all)
    }
}

/// Resolve the scrutinee type of a `match`: the explicit `as ...` type, or
/// the ambient bound of a bare scrutinee variable when `as ...` is omitted.
fn resolve_match_ty(
    m: &Match,
    ambient: &[(Ident, TokenStream)],
) -> Result<TokenStream, Error> {
    if let Some(ty) = &m.ty {
        return Ok(ty.clone());
    }
    let Some(id) = single_ident(&m.scrut) else {
        return Err(Error::new(
            first_span(&m.scrut, m.span),
            "du_t3::program!: `match` on an expression requires an explicit scrutinee type: write `match <expr> as Dom::AsTrait<...>`",
        ));
    };
    let Some((_, bound)) = ambient.iter().find(|(n, _)| n == &id) else {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer the scrutinee type of `{id}` (it is not an in-scope variable); write `match {id} as Dom::AsTrait<...>`"
            ),
        ));
    };
    if bound.is_empty() {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer match scrutinee type for unbounded variable `{id}`; write `match {id} as Dom::AsTrait<...>`"
            ),
        ));
    }
    if split_scrut_type(bound).is_none() {
        return Err(Error::new(
            id.span(),
            format!(
                "du_t3::program!: cannot infer the scrutinee type of `{id}` from its bound `{}`, which is not `Domain::AsTrait<...>`; write `match {id} as Dom::AsTrait<...>`",
                bound.to_string()
            ),
        ));
    }
    Ok(bound.clone())
}

/// Emit one top-level `zfn` or `zfn as Sig` module (a sibling of the user's
/// other items, reaching their scope through `use super::*;`). The `Self`
/// receiver only exists inside `impl Dom { ... }`, so a `Self` anywhere in a
/// top-level `zfn` is reported on its own span.
pub fn emit_zfn(f: &Zfn) -> TokenStream {
    if let Some(span) = top_level_receiver_span(f) {
        return compile_error(
            span,
            "du_t3::program!: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`; write the parameter's bound explicitly",
        );
    }
    emit_zfn_at(f, Nesting::InParent)
}

/// The span of the first `Self` in a top-level `zfn`: a parameter named
/// `Self`, or the first receiver mention in the parameter bounds, the result
/// bound, the `where` clause, the `use` items, or the body (runtime `fn`
/// bodies of struct literals excluded, where Rust's own `Self` is legal).
fn top_level_receiver_span(f: &Zfn) -> Option<Span> {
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

/// Emit one associated `zfn` or `zfn as Sig` of an `impl Dom { ... }` block:
/// a `pub mod` nested inside `pub mod Dom` (see `Nesting::InDomain`).
pub fn emit_zfn_in(f: &Zfn, dom: &Ident) -> TokenStream {
    emit_zfn_at(f, Nesting::InDomain(dom))
}

/// Where an emitted clause-function module lives, which decides how it
/// reaches the names it needs.
#[derive(Clone, Copy)]
enum Nesting<'a> {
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
    let telescope: Vec<(Ident, TokenStream)> = f
        .args
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let sig_obligs = collect_sig_obligs(&telescope, &f.ret);
    let user_obligs = match user_where_obligs(&telescope, &f.where_preds) {
        Ok(obligs) => obligs,
        Err(e) => return e.into_compile_error(),
    };
    let mut all_obligs = sig_obligs.clone();
    all_obligs.extend(user_obligs.iter().cloned());
    let self_sig = SelfSig::from_zfn(&f.name, &telescope, &dedup_obligs(all_obligs));
    let kind = FnKind {
        sig: f.sig.clone(),
        telescope: telescope.clone(),
        ret: f.ret.clone(),
        sig_obligs,
        user_obligs,
        self_sig,
    };
    if let Body::Match(m) = &f.body {
        if let Some(id) = single_ident(&m.scrut) {
            if let Some(scrut_slot) = telescope.iter().position(|(n, _)| *n == id) {
                let ty = match resolve_match_ty(m, &telescope) {
                    Ok(ty) => ty,
                    Err(e) => return e.into_compile_error(),
                };
                let atb_names = split_scrut_type(&ty)
                    .map(|st| st.atbs.iter().map(|a| a.name.to_string()).collect::<Vec<_>>())
                    .unwrap_or_default();
                let meta = top_zfn_meta(&f.sig, Some(scrut_slot), &atb_names);
                return emit_match_module(
                    &f.name,
                    &kind,
                    Some(scrut_slot),
                    m,
                    &ty,
                    0,
                    &f.uses,
                    &meta,
                    &f.attrs,
                    nesting,
                );
            }
        }
    }
    let header = match &f.sig {
        Some(_) => zfn_as_header_items(&kind, f.name.span()),
        None => zfn_header_items(&kind.telescope, &kind.ret, &kind.all_sig_obligs()),
    };
    let mut st = St::new();
    let (out, body_obligs, mods) = match lower_body(&f.body, &kind, &telescope, &kind.ret, &mut st)
    {
        Ok(v) => v,
        Err(e) => return e.into_compile_error(),
    };
    let mut obligs = kind.sig_obligs.clone();
    obligs.extend(kind.user_obligs.iter().cloned());
    obligs.extend(body_obligs);
    let obligs = dedup_obligs(obligs);
    let bspan = body_span(&f.body, f.name.span());
    let clause = render_direct_clause(&kind, &out, &obligs, bspan);
    let module_doc = match &f.sig {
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
    let meta = top_zfn_meta(&f.sig, None, &[]);
    let marker = dtt_zfn_marker(f.name.span());
    wrap_zfn_module(
        &f.name,
        f.name.span(),
        &module_doc,
        false,
        &meta,
        Some(&marker),
        &f.uses,
        &f.attrs,
        &header,
        None,
        &[clause],
        &mods,
        nesting,
    )
}

/// Emit the standalone `zfn` / `_match_k` header under the `Body: Eval<AllArgs...>` ABI.
fn zfn_header_items(
    telescope: &[(Ident, TokenStream)],
    ret: &TokenStream,
    obligs: &[Oblig],
) -> TokenStream {
    let decl = ts_decls(telescope);
    let arg_names: Vec<TokenStream> = telescope.iter().map(|(n, _)| quote! { #n }).collect();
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
fn zfn_as_header_items(kind: &FnKind, span: Span) -> TokenStream {
    let sig_segs = match &kind.sig {
        Some(s) => s,
        None => {
            return compile_error(
                span,
                "du_t3::program!: the as-form header requires a signature",
            )
        }
    };
    let sig = path_ts(sig_segs);
    let telescope = &kind.telescope;
    let targ_idents: Vec<Ident> = telescope
        .iter()
        .filter(|(_, b)| is_type_bound(b))
        .map(|(n, _)| n.clone())
        .collect();
    let targs: Vec<TokenStream> = targ_idents.iter().map(|n| quote! { #n }).collect();
    let targ_decl = ts_decls(
        &targ_idents
            .iter()
            .map(|n| (n.clone(), quote! { Type }))
            .collect::<Vec<_>>(),
    );
    let targ_generics = angle(&targ_decl);
    let arg_names: Vec<TokenStream> = telescope.iter().map(|(n, _)| quote! { #n }).collect();
    let all_decls = ts_decls(telescope);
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
fn render_direct_clause(
    kind: &FnKind,
    out: &TokenStream,
    obligs: &[Oblig],
    span: Span,
) -> TokenStream {
    let decl = ts_decls(&kind.telescope);
    let head = impl_head_spanned(&decl, span);
    let where_clause = where_ts(obligs);
    let names: Vec<TokenStream> = kind.telescope.iter().map(|(n, _)| quote! { #n }).collect();
    let eval_path = match &kind.sig {
        None => app(quote! { Eval }, &names),
        Some(sig_segs) => {
            let sig = path_ts(sig_segs);
            app(quote! { #sig::Eval }, &names)
        }
    };
    quote_spanned! { span =>
        #[doc = "The single clause: the body; callee obligations ride the where-clauses."]
        #head #eval_path for Body #where_clause {
            type Out = #out;
        }
    }
}

/// Wrap header, optional marker, metadata, optional witness, clauses, and child
/// modules in a `pub mod` carrying the standard lint allowances (see
/// `emit::module_allow`). `attrs` are the surface attributes of the `zfn`
/// (doc comments included) and `nesting` selects the scope imports.
#[allow(clippy::too_many_arguments)]
fn wrap_zfn_module(
    module: &Ident,
    span: Span,
    module_doc: &str,
    hidden: bool,
    meta: &str,
    marker: Option<&TokenStream>,
    uses: &[TokenStream],
    attrs: &TokenStream,
    header: &TokenStream,
    witness: Option<&TokenStream>,
    clauses: &[TokenStream],
    child_mods: &[TokenStream],
    nesting: Nesting<'_>,
) -> TokenStream {
    let use_items: Vec<TokenStream> = uses.iter().map(|u| quote! { use #u; }).collect();
    let doc_hidden = if hidden {
        quote! { #[doc(hidden)] }
    } else {
        TokenStream::new()
    };
    let module_allow = module_allow();
    let attrs = attrs.clone();
    let scope = match nesting {
        Nesting::InParent => quote! { use super::*; },
        Nesting::InDomain(dom) => quote! {
            use super::super::*;
            #[allow(unused_imports)]
            use super::super::#dom;
            #[allow(unused_imports)]
            use super::#module as #module;
        },
    };
    quote_spanned! { span =>
        #attrs
        #[doc = #module_doc]
        #doc_hidden
        #module_allow
        pub mod #module {
            #scope
            #(#use_items)*

            #[doc(hidden)]
            pub const __DTT_META: &str = #meta;

            #marker

            #header

            #witness

            #(#clauses)*

            #(#child_mods)*
        }
    }
}

/// Emit a module owning the clauses of one match (the `zfn` module itself for
/// match 0, or a `_match_k` child module for nested / expression-scrutinee
/// matches); `scrut_ty` is the resolved scrutinee type. A minted `_match_k`
/// is emitted with no attributes under `Nesting::InParent`.
#[allow(clippy::too_many_arguments)]
fn emit_match_module(
    module: &Ident,
    kind: &FnKind,
    scrut_slot: Option<usize>,
    m: &Match,
    scrut_ty: &TokenStream,
    match_idx: usize,
    uses: &[TokenStream],
    meta: &str,
    attrs: &TokenStream,
    nesting: Nesting<'_>,
) -> TokenStream {
    let header = match &kind.sig {
        Some(_) => zfn_as_header_items(kind, module.span()),
        None => zfn_header_items(&kind.telescope, &kind.ret, &kind.all_sig_obligs()),
    };
    let witness = emit_witness(
        m,
        match_idx,
        scrut_slot,
        &kind.telescope,
        scrut_ty,
        &kind.all_sig_obligs(),
    );

    let mut st = St::new();
    let mut clauses: Vec<TokenStream> = Vec::new();
    let mut child_mods: Vec<TokenStream> = Vec::new();
    for (i, arm) in m.arms.iter().enumerate() {
        let clause = match emit_clause(kind, scrut_slot, scrut_ty, m.span, arm, &mut st, &mut child_mods)
        {
            Ok(c) => c,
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

    let module_doc = if match_idx == 0 {
        match &kind.sig {
            Some(sig) => {
                let sig_name = sig
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join("::");
                format!(
                    "The {module} clause-function: a zfn against the {sig_name} signature, lowered from its match onto the local body."
                )
            }
            None => format!(
                "The {module} clause-function: lowered from its zfn match into Eval clauses."
            ),
        }
    } else {
        format!(
            "The nested match {match_idx}: a local clause-function over the scrutinee and captures."
        )
    };
    let mod_span = if match_idx == 0 {
        module.span()
    } else {
        m.span
    };
    let marker = (match_idx == 0).then(|| dtt_zfn_marker(module.span()));
    wrap_zfn_module(
        module,
        mod_span,
        &module_doc,
        match_idx > 0,
        meta,
        marker.as_ref(),
        uses,
        attrs,
        &header,
        Some(&witness),
        &clauses,
        &child_mods,
        nesting,
    )
}

/// Emit one clause impl for one match arm under `Body: Eval<AllArgs...>`.
fn emit_clause(
    kind: &FnKind,
    scrut_slot: Option<usize>,
    scrut_ty: &TokenStream,
    match_span: Span,
    arm: &Arm,
    st: &mut St,
    child_mods: &mut Vec<TokenStream>,
) -> Result<TokenStream, Error> {
    let scrut_parsed = split_scrut_type(scrut_ty).ok_or_else(|| {
        Error::new(
            match_span,
            "du_t3::program!: scrutinee type must be `Domain::AsTrait<...>`",
        )
    })?;
    let dom_has_elim_base = scrut_has_elim_no_atbs(&scrut_parsed);
    let (bare, typed) = split_pat_args(&arm.args);
    let telescope = &kind.telescope;

    let ctor_ts = path_ts(&arm.ctor);
    let mut ctor_args: Vec<TokenStream> = bare;
    for (n, _) in &typed {
        ctor_args.push(quote! { #n });
    }
    let ctor_app = app(ctor_ts, &ctor_args);

    let scrut_ident_name = scrut_slot.map(|s| telescope[s].0.to_string());

    let others: Vec<(Ident, TokenStream)> = match scrut_slot {
        Some(s) => telescope
            .iter()
            .enumerate()
            .filter(|(slot, _)| *slot != s)
            .map(|(_, (n, b))| {
                let nb = match &scrut_ident_name {
                    Some(sn) => subst_param(b, sn, &ctor_app, Some(&dom_has_elim_base)),
                    None => b.clone(),
                };
                (n.clone(), nb)
            })
            .collect(),
        None => telescope.to_vec(),
    };

    let ret_subst = match &scrut_ident_name {
        Some(sn) => subst_param(&kind.ret, sn, &ctor_app, Some(&dom_has_elim_base)),
        None => kind.ret.clone(),
    };

    let all_generics: Vec<(Ident, TokenStream)> =
        typed.iter().cloned().chain(others.clone()).collect();
    let gen_decl = ts_decls(&all_generics);

    let mut eval_args: Vec<TokenStream> = Vec::new();
    for (slot, (n, _)) in telescope.iter().enumerate() {
        if Some(slot) == scrut_slot {
            eval_args.push(ctor_app.clone());
        } else {
            eval_args.push(quote! { #n });
        }
    }

    let mut ambient: Vec<(Ident, TokenStream)> = others;
    ambient.extend(typed);
    let (out, body_obligs, mut mods) = lower_body(&arm.body, kind, &ambient, &ret_subst, st)?;
    child_mods.append(&mut mods);

    let mut obligs: Vec<Oblig> = Vec::new();
    for ob in &kind.sig_obligs {
        let mentions_scrut = scrut_ident_name
            .as_deref()
            .is_some_and(|sn| token_occurs(sn, &ob.pred));
        if !mentions_scrut {
            obligs.push(ob.clone());
        }
    }
    for ob in &kind.user_obligs {
        let pred = match &scrut_ident_name {
            Some(sn) => subst_param(&ob.pred, sn, &ctor_app, Some(&dom_has_elim_base)),
            None => ob.pred.clone(),
        };
        obligs.push(Oblig { pred });
    }
    obligs.extend(body_obligs);
    let obligs = dedup_obligs(obligs);

    let arm_span = arm.span;
    let head = impl_head_spanned(&gen_decl, arm_span);
    let where_clause = where_ts(&obligs);
    let out_item = quote_spanned! { arm.rhs_span => type Out = #out; };
    let eval_path = match &kind.sig {
        None => app(quote! { Eval }, &eval_args),
        Some(sig_segs) => {
            let sig = path_ts(sig_segs);
            app(quote! { #sig::Eval }, &eval_args)
        }
    };
    Ok(quote_spanned! { arm_span =>
        #head #eval_path for Body #where_clause {
            #out_item
        }
    })
}

/// Lower any body form (expression, nested or expression-scrutinee match,
/// `let` compute block, or struct literal) to `(output_expr, obligations,
/// child_modules)`. Inline struct literals inside expressions are minted as
/// sibling `_struct_k` carrier modules here.
fn lower_body(
    b: &Body,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    st: &mut St,
) -> Result<(TokenStream, Vec<Oblig>, Vec<TokenStream>), Error> {
    match b {
        Body::Expr(e) => {
            let (e, mut obligs, mods) = rewrite_inline_struct_lits(e, ambient, &kind.self_sig, st)?;
            let mut all = kind.self_sig.instantiate_self_calls(&e);
            all.extend(collect_calls(&e, ambient));
            all.extend(obligs.drain(..));
            Ok((e, dedup_obligs(all), mods))
        }
        Body::Match(inner) => lower_nested_match(inner, kind, ambient, ret_bound, st),
        Body::Lets(lets, tail) => {
            if lets.is_empty() {
                return lower_body(tail, kind, ambient, ret_bound, st);
            }
            lower_block(lets, tail, kind, ambient, ret_bound, st)
        }
        Body::StructLit(sl) => lower_struct_lit(sl, ambient, &kind.self_sig, st),
    }
}

/// Rewrite every inline struct literal `Dom::AsTrait [<TArgs>]? { ... }` inside
/// expression `ts` into `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`,
/// minting the carrier modules and returning their `Carrier: Interface`
/// obligations. Brace groups that are not struct literals (notably `fn` bodies
/// of an already-parsed struct literal) are never entered.
fn rewrite_inline_struct_lits(
    ts: &TokenStream,
    ambient: &[(Ident, TokenStream)],
    self_sig: &SelfSig,
    st: &mut St,
) -> Result<(TokenStream, Vec<Oblig>, Vec<TokenStream>), Error> {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    let mut out: Vec<TokenTree> = Vec::new();
    let mut obligs: Vec<Oblig> = Vec::new();
    let mut mods: Vec<TokenStream> = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if let Some(rec) = recognize_inline_struct_lit(&toks, i) {
            let items = parse_lit_items(rec.items)?;
            let sl = StructLit {
                span: rec.span,
                dom: rec.dom,
                targs: rec.targs,
                items,
            };
            let (data, o, m) = lower_struct_lit(&sl, ambient, self_sig, st)?;
            let data_toks: Vec<TokenTree> = data.into_iter().collect();
            out.extend(data_toks);
            obligs.extend(o);
            mods.extend(m);
            i = rec.end;
            continue;
        }
        match &toks[i] {
            TokenTree::Group(g) if g.delimiter() != Delimiter::Brace => {
                let (inner, o, m) = rewrite_inline_struct_lits(&g.stream(), ambient, self_sig, st)?;
                let mut outer = TokenTree::Group(Group::new(g.delimiter(), inner));
                outer.set_span(g.span());
                out.push(outer);
                obligs.extend(o);
                mods.extend(m);
            }
            _ => out.push(toks[i].clone()),
        }
        i += 1;
    }
    Ok((out.into_iter().collect(), obligs, mods))
}

/// Lower a nested match or a match whose scrutinee is an arbitrary expression
/// into a standalone child `_match_k` module. Works uniformly inside both
/// standalone `zfn` and `zfn as Sig`.
fn lower_nested_match(
    inner: &Match,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    st: &mut St,
) -> Result<(TokenStream, Vec<Oblig>, Vec<TokenStream>), Error> {
    let k = st.match_counter + 1;
    st.match_counter = k;
    let module = format_ident!("_match_{}", k);

    let scrut_ty = resolve_match_ty(inner, ambient)?;
    let scrut_parsed = split_scrut_type(&scrut_ty).ok_or_else(|| {
        Error::new(
            inner.span,
            "du_t3::program!: scrutinee type must be `Domain::AsTrait<...>`",
        )
    })?;
    let atb_names: Vec<String> = scrut_parsed
        .atbs
        .iter()
        .map(|a| a.name.to_string())
        .collect();
    let atb_suffix = if atb_names.is_empty() {
        String::new()
    } else {
        format!(";atbs={}", atb_names.join(","))
    };

    let ambient_ident = single_ident(&inner.scrut)
        .filter(|id| ambient.iter().any(|(n, _)| n == id));

    let (telescope, scrut_slot, out_args, mut obligs, scrut_mods, match_meta) = match ambient_ident {
        Some(scrut_id) => {
            let mut scan = scan_match(inner, &scrut_ty);
            scan.extend(ret_bound.clone());
            scan.extend(quote! { #scrut_id });
            let telescope = capture_closure(&scan, ambient);
            let scrut_slot = telescope
                .iter()
                .position(|(n, _)| n == &scrut_id)
                .ok_or_else(|| {
                    Error::new(
                        inner.span,
                        "du_t3::program!: match scrutinee identifier not in scope",
                    )
                })?;
            let out_args: Vec<TokenStream> =
                telescope.iter().map(|(n, _)| quote! { #n }).collect();
            let meta = format!(
                "kind=match;mode=nested;scrut={scrut_id};scrut_slot={scrut_slot}{atb_suffix}"
            );
            (telescope, scrut_slot, out_args, Vec::new(), Vec::new(), meta)
        }
        None => {
            let (scrut, mut scrut_obligs, scrut_mods) =
                rewrite_inline_struct_lits(&inner.scrut, ambient, &kind.self_sig, st)?;
            let mut tail_obligs = kind.self_sig.instantiate_self_calls(&scrut);
            tail_obligs.extend(collect_calls(&scrut, ambient));
            scrut_obligs.append(&mut tail_obligs);
            let mut scan = scan_match_arms_and_ty(inner, &scrut_ty);
            scan.extend(ret_bound.clone());
            let mut telescope = capture_closure(&scan, ambient);
            let scrut_param = Ident::new("__Scrut", inner.span);
            let mut out_args: Vec<TokenStream> =
                telescope.iter().map(|(n, _)| quote! { #n }).collect();
            let scrut_slot = telescope.len();
            let stripped_ty = strip_scrut_atb_bounds(&scrut_parsed);
            telescope.push((scrut_param, stripped_ty));
            out_args.push(scrut.clone());
            let scrut_str = scrut.to_string().replace(['\n', ';'], " ");
            let meta = format!(
                "kind=match;mode=expr_scrut;scrut={scrut_str};scrut_slot={scrut_slot}{atb_suffix}"
            );
            (telescope, scrut_slot, out_args, scrut_obligs, scrut_mods, meta)
        }
    };

    let inner_sig_obligs = collect_sig_obligs(&telescope, ret_bound);
    let inner_kind = FnKind {
        sig: None,
        telescope: telescope.clone(),
        ret: ret_bound.clone(),
        sig_obligs: inner_sig_obligs,
        user_obligs: Vec::new(),
        self_sig: kind.self_sig.clone(),
    };
    let module_ts = emit_match_module(
        &module,
        &inner_kind,
        Some(scrut_slot),
        inner,
        &scrut_ty,
        k,
        &[],
        &match_meta,
        &TokenStream::new(),
        Nesting::InParent,
    );
    let out = app(quote! { #module::Call }, &out_args);
    let ev = app(quote! { #module::Eval }, &out_args);
    obligs.push(Oblig {
        pred: quote! { #module::Body: #ev },
    });
    let mut mods = scrut_mods;
    mods.push(module_ts);
    Ok((out, dedup_obligs(obligs), mods))
}

/// Lower a struct literal into an anonymous `_struct_k` carrier module and
/// evaluate to `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`. Inline
/// struct literals nested in the literal's `type` / `const` values are minted
/// as further sibling carriers (runtime `fn` bodies are never entered).
fn lower_struct_lit(
    sl: &StructLit,
    ambient: &[(Ident, TokenStream)],
    self_sig: &SelfSig,
    st: &mut St,
) -> Result<(TokenStream, Vec<Oblig>, Vec<TokenStream>), Error> {
    let k = st.struct_counter;
    st.struct_counter = k + 1;
    let module = format_ident!("_struct_{}", k);

    let scan = scan_struct_lit(sl);
    let caps = capture_closure(&scan, ambient);

    let mut rhs_obligs: Vec<Oblig> = Vec::new();
    let mut mods: Vec<TokenStream> = Vec::new();
    let mut items: Vec<LitItem> = Vec::new();
    for item in &sl.items {
        match item {
            LitItem::Type { name, rhs } => {
                let (rhs, mut o, mut m) = rewrite_inline_struct_lits(rhs, ambient, self_sig, st)?;
                rhs_obligs.append(&mut o);
                mods.append(&mut m);
                rhs_obligs.extend(self_sig.instantiate_self_calls(&rhs));
                rhs_obligs.extend(collect_calls(&rhs, ambient));
                items.push(LitItem::Type {
                    name: name.clone(),
                    rhs,
                });
            }
            LitItem::Const { name, ty, rhs } => {
                let (rhs, mut o, mut m) = rewrite_inline_struct_lits(rhs, ambient, self_sig, st)?;
                rhs_obligs.append(&mut o);
                mods.append(&mut m);
                rhs_obligs.extend(self_sig.instantiate_self_calls(&rhs));
                rhs_obligs.extend(collect_calls(&rhs, ambient));
                items.push(LitItem::Const {
                    name: name.clone(),
                    ty: ty.clone(),
                    rhs,
                });
            }
            LitItem::Fn { body, .. } => {
                rhs_obligs.extend(self_sig.instantiate_self_calls(body));
                rhs_obligs.extend(collect_calls(body, ambient));
                items.push(item.clone());
            }
        }
    }
    let rhs_obligs = dedup_obligs(rhs_obligs);
    let sl = StructLit {
        span: sl.span,
        dom: sl.dom.clone(),
        targs: sl.targs.clone(),
        items,
    };

    let cap_names: Vec<TokenStream> = caps.iter().map(|(n, _)| quote! { #n }).collect();
    let dom = path_ts(&sl.dom);
    let carrier = app(quote! { #module::Carrier }, &cap_names);
    let mut data_args: Vec<TokenStream> = sl.targs.clone();
    data_args.push(carrier.clone());
    let data = app(quote! { #dom::Data }, &data_args);

    let iface = app(quote! { #dom::Interface }, &sl.targs);
    let iface_oblig = Oblig {
        pred: quote! { #carrier: #iface },
    };

    let module_ts = emit_struct_module(&module, &sl, &caps, &rhs_obligs);
    let mut obligs = rhs_obligs;
    obligs.push(iface_oblig);
    let mut all_mods = mods;
    all_mods.push(module_ts);
    Ok((data, dedup_obligs(obligs), all_mods))
}

/// Emit one `_struct_k` carrier module.
fn emit_struct_module(
    module: &Ident,
    sl: &StructLit,
    caps: &[(Ident, TokenStream)],
    rhs_obligs: &[Oblig],
) -> TokenStream {
    let dom = path_ts(&sl.dom);
    let dom_str = sl
        .dom
        .iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join("::");
    let decl = ts_decls(caps);
    let cap_names: Vec<TokenStream> = caps.iter().map(|(n, _)| quote! { #n }).collect();
    let carrier = app(quote! { Carrier }, &cap_names);
    let carrier_decl = if caps.is_empty() {
        quote! { pub struct Carrier; }
    } else {
        let tuple = phantom_tuple(&cap_names);
        quote! { pub struct Carrier<#decl>(::core::marker::PhantomData<fn() -> #tuple>); }
    };
    let head = impl_head(&decl);
    let iface = app(quote! { #dom::Interface }, &sl.targs);
    let where_clause = where_ts(rhs_obligs);
    let items: Vec<TokenStream> = sl
        .items
        .iter()
        .map(|i| match i {
            LitItem::Type { name, rhs } => quote_spanned! { name.span() => type #name = #rhs; },
            LitItem::Const { name, ty, rhs } => {
                quote_spanned! { name.span() => const #name: #ty = #rhs; }
            }
            LitItem::Fn { name, sig, body } => {
                quote_spanned! { name.span() => fn #name #sig { #body } }
            }
        })
        .collect();
    let module_doc = format!(
        "The struct literal: the carrier implements the {dom_str} interface with the literal's items."
    );
    let meta = format!("kind=struct_lit;dom={dom_str}");
    quote_spanned! { sl.span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        pub mod #module {
            use super::*;

            #[doc(hidden)]
            pub const __DTT_META: &str = #meta;

            #[doc = "The carrier of the literal's items."]
            #carrier_decl

            #[doc = "The literal's items; callee obligations ride the where-clauses."]
            #head #iface for #carrier #where_clause {
                #(#items)*
            }
        }
    }
}

/// Lower a `let` compute block into a `_block_k` module whose result form
/// (`tail`) may be an expression, a `match`, a struct literal, or a nested
/// block.
///
/// Inside `impl ComputeBlock for LocalCapture<Caps...>` the captures are the
/// impl's own generic parameters (spelled bare) and the `let` bindings are the
/// associated types `Self::Name`. The tail is therefore lowered with the
/// captures and the `let` bindings as its ambient scope, and then spelled
/// twice: the result body keeps `Self::Name`, while the `where`-clause
/// obligations substitute each `let` name by its (rewritten) right-hand side
/// (referencing `Self::Name` in an impl's own `where`-clause triggers
/// `E0275`).
fn lower_block(
    lets: &[Let],
    tail: &Body,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret: &TokenStream,
    st: &mut St,
) -> Result<(TokenStream, Vec<Oblig>, Vec<TokenStream>), Error> {
    let mut scan = TokenStream::new();
    for l in lets {
        let b = &l.bound;
        let r = &l.rhs;
        scan.extend(quote! { #b #r });
    }
    scan.extend(scan_body(tail));
    scan.extend(ret.clone());

    let caps = capture_closure(&scan, ambient);
    let let_names: Vec<Ident> = lets.iter().map(|l| l.name.clone()).collect();

    let mut inner_ambient: Vec<(Ident, TokenStream)> = caps.clone();
    inner_ambient.extend(lets.iter().map(|l| (l.name.clone(), l.bound.clone())));

    let mut obligs: Vec<Oblig> = Vec::new();
    let mut mods: Vec<TokenStream> = Vec::new();
    let mut lets_sub: Vec<Let> = Vec::new();
    let mut inline_obligs: Vec<Oblig> = Vec::new();
    for l in lets {
        let (rhs, o, mut inline_mods) =
            rewrite_inline_struct_lits(&l.rhs, &inner_ambient, &kind.self_sig, st)?;
        mods.append(&mut inline_mods);
        let rhs_sub = subst_lets(&rhs, &lets_sub);
        obligs.extend(kind.self_sig.instantiate_self_calls(&rhs_sub));
        obligs.extend(collect_calls(&rhs_sub, ambient));
        lets_sub.push(Let {
            span: l.span,
            name: l.name.clone(),
            bound: l.bound.clone(),
            rhs,
        });
        inline_obligs.extend(o);
    }
    for ob in inline_obligs {
        obligs.push(Oblig {
            pred: subst_lets(&ob.pred, &lets_sub),
        });
    }

    let (tail_out, tail_obligs, mut tail_mods) =
        lower_body(tail, kind, &inner_ambient, ret, st)?;
    mods.append(&mut tail_mods);
    let tail_body = rewrite_scope(&tail_out, &let_names);
    for ob in tail_obligs {
        obligs.push(Oblig {
            pred: subst_lets(&ob.pred, &lets_sub),
        });
    }
    let obligs = dedup_obligs(obligs);

    let k = st.block_counter;
    st.block_counter = k + 1;
    let module = format_ident!("_block_{}", k);

    let module_ts = emit_block_module(&module, &caps, &lets_sub, &tail_body, ret, &obligs);

    let cap_names: Vec<TokenStream> = caps.iter().map(|(n, _)| quote! { #n }).collect();
    let local_capture = app(quote! { #module::LocalCapture }, &cap_names);
    let compute_ref = app(quote! { #module::ComputeBlock }, &cap_names);
    let out = quote! { <#local_capture as #compute_ref>::__Return };
    let oblig = Oblig {
        pred: quote! { #local_capture: #compute_ref },
    };
    Ok((out, vec![oblig], vec![module_ts].into_iter().chain(mods).collect()))
}

/// Emit one `_block_k` compute-block module; `lets` carries the (rewritten)
/// right-hand sides and `tail` the result form already spelled with
/// `Self::Name` for the `let` bindings.
///
/// Every captured ambient variable rides as a generic parameter — with its own
/// surface bound, bare when unbounded — on `Capture`, `ComputeBlock`, and the
/// impls, so a capture is always named directly (never an opaque `Self::Name`
/// projection), even when it is mentioned inside another capture's bound or
/// is an unbounded / Rust-trait-bounded parameter. Only the `let` bindings are
/// associated types of `ComputeBlock`.
fn emit_block_module(
    module: &Ident,
    caps: &[(Ident, TokenStream)],
    lets: &[Let],
    tail: &TokenStream,
    ret: &TokenStream,
    obligs: &[Oblig],
) -> TokenStream {
    let caps_decl = ts_decls(caps);
    let cap_names: Vec<TokenStream> = caps.iter().map(|(n, _)| quote! { #n }).collect();

    let let_names: Vec<Ident> = lets.iter().map(|l| l.name.clone()).collect();
    let block_items: Vec<TokenStream> = lets
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let b = rewrite_scope(&l.bound, &let_names[..i]);
            assoc_type_decl(&l.name, &b, l.span)
        })
        .collect();
    let ret_rw = rewrite_scope(ret, &let_names);

    let capture_def = if caps.is_empty() {
        quote! { Capture }
    } else {
        quote! { Capture<#caps_decl> }
    };
    let capture_ref = app(quote! { Capture }, &cap_names);
    let compute_def = if caps.is_empty() {
        quote! { ComputeBlock }
    } else {
        quote! { ComputeBlock<#caps_decl> }
    };
    let compute_ref = app(quote! { ComputeBlock }, &cap_names);

    let caps_applied = app(quote! { LocalCapture }, &cap_names);
    let local_capture_decl = if caps.is_empty() {
        quote! { pub struct LocalCapture; }
    } else {
        let caps_tuple = phantom_tuple(&cap_names);
        quote! { pub struct LocalCapture<#caps_decl>(::core::marker::PhantomData<fn() -> #caps_tuple>); }
    };

    let head = impl_head(&caps_decl);
    let where_clause = where_ts(obligs);
    let compute_items: Vec<TokenStream> = lets
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let n = &l.name;
            let earlier: Vec<Ident> = let_names[..i].to_vec();
            let rhs = rewrite_scope(&l.rhs, &earlier);
            quote_spanned! { l.span => type #n = #rhs; }
        })
        .collect();
    let block_span = lets
        .first()
        .map_or_else(|| first_span(tail, Span::call_site()), |l| l.span);
    let tail_span = first_span(tail, block_span);
    let tail_item = quote_spanned! { tail_span => type __Return = #tail; };
    let return_ident = Ident::new(names::BLOCK_RETURN, block_span);
    let return_decl = assoc_type_decl(&return_ident, &ret_rw, block_span);
    let lets_csv = let_names
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let meta = format!("kind=block;lets={lets_csv}");

    let module_doc = format!(
        "The compute block {module}: captures, let telescope, and result; callee obligations ride the where-clauses."
    );
    quote_spanned! { block_span =>
        #[doc = #module_doc]
        #[doc(hidden)]
        pub mod #module {
            use super::*;

            #[doc(hidden)]
            pub const __DTT_META: &str = #meta;

            #[doc = "The context of the block: every captured ambient variable rides as a generic parameter carrying its own bound."]
            pub trait #capture_def {}

            #[doc = "The block telescope: the let-bound values, then the result."]
            pub trait #compute_def: #capture_ref {
                #(#block_items)*

                #[doc = "The block's result."]
                #return_decl
            }

            #[doc = "The local capture record."]
            #local_capture_decl

            #[doc = "The record is a substitution for the captures."]
            #head #capture_ref for #caps_applied {}

            #[doc = "The block: earlier let names are substituted by their right-hand sides in the where-clauses; the bodies keep their Self spellings."]
            #head #compute_ref for #caps_applied #where_clause {
                #(#compute_items)*

                #tail_item
            }
        }
    }
}

/// Whether a field bound refers recursively to the same domain and positional
/// parameters as `scrut` (ignoring index ATBs on either side).
fn is_recursive_arm_field(field_bound: &TokenStream, scrut: &ScrutType) -> bool {
    let Some(fb) = split_scrut_type(field_bound) else {
        return false;
    };
    if fb.dom.len() != scrut.dom.len()
        || !fb
            .dom
            .iter()
            .zip(scrut.dom.iter())
            .all(|(a, b)| a == b)
    {
        return false;
    }
    if fb.params.len() != scrut.params.len() {
        return false;
    }
    fb.params
        .iter()
        .zip(scrut.params.iter())
        .all(|(a, b)| same_tokens(a, b))
}

/// Emit the `Unit`-motive exhaustiveness witness (`_match_k_check`) for one
/// match, implementing the real `{Dom}::Motive` and `{Dom}::Matcher` (supporting
/// both non-indexed domains and ATB-indexed GADTs); `scrut_ty` is the resolved
/// scrutinee type.
///
/// For an ATB-indexed domain, an index binding written as `Idx: Bound = Expr`
/// bounds the witness's motive parameter with that `Bound`, while an index
/// binding written without one (`Idx = Expr`) leaves the parameter unbounded.
/// Nothing is inferred from the written value: `{Dom}::Motive` itself checks
/// whatever bound it declares on its `type Idx` against the witness's
/// `type Idx = Idx`, so an index declared unbounded is matched by writing its
/// binding unbounded too.
///
/// Each arm field is restated with the bound the domain's `Matcher` GAT
/// declares for it. An arm may narrow a field declared `TypeCheck<T>` to
/// `Dom::AsTrait<...>` when the scrutinee specializes `T` to `Dom::AsType`
/// (`Cons<Nat::AsType, Head: Nat::AsTrait, ...>`); the witness maps such a
/// field back to `TypeCheck<Dom::AsType<...>>`, which is recognized by
/// `Dom::AsType<...>` being a positional parameter of the scrutinee type. A
/// field bounded by another domain's `AsTrait` outright (`Fin::FZero<K: Nat::AsTrait>`)
/// is restated verbatim: its GAT forms `Succ<K>` and needs the bound itself.
fn emit_witness(
    m: &Match,
    idx: usize,
    scrut_slot: Option<usize>,
    telescope: &[(Ident, TokenStream)],
    scrut_ty: &TokenStream,
    sig_obligs: &[Oblig],
) -> TokenStream {
    let st = match split_scrut_type(scrut_ty) {
        Some(v) => v,
        None => {
            return compile_error(
                m.span,
                "du_t3::program!: scrutinee type must be `Domain::AsTrait<...>`",
            )
        }
    };
    let dom = path_ts(&st.dom);
    let param_args = &st.params;

    let mut param_scan = TokenStream::new();
    for p in param_args {
        param_scan.extend(p.clone());
    }
    let p_gens = capture_closure(&param_scan, telescope);
    let p_gen_decl = ts_decls(&p_gens);
    let p_gen_ref: Vec<TokenStream> = p_gens.iter().map(|(n, _)| quote! { #n }).collect();
    let p_gen_head = impl_head(&p_gen_decl);

    let indexed = !st.atbs.is_empty();
    let idx_decls: Vec<(Ident, TokenStream)> = st
        .atbs
        .iter()
        .map(|a| (a.name.clone(), a.bound.clone().unwrap_or_default()))
        .collect();

    let motive_gens: Vec<(Ident, TokenStream)> = p_gens
        .iter()
        .cloned()
        .chain(idx_decls.iter().cloned())
        .collect();
    let motive_gen_decl = ts_decls(&motive_gens);
    let motive_gen_ref: Vec<TokenStream> = motive_gens.iter().map(|(n, _)| quote! { #n }).collect();
    let motive_gen_head = impl_head(&motive_gen_decl);

    let motive_struct = app(quote! { Motive }, &motive_gen_ref);
    let matcher_struct = app(quote! { Matcher }, &p_gen_ref);
    let motive_decl = if motive_gen_ref.is_empty() {
        quote! { struct #motive_struct; }
    } else {
        let tuple = phantom_tuple(&motive_gen_ref);
        quote! { struct #motive_struct(::core::marker::PhantomData<fn() -> #tuple>); }
    };
    let matcher_decl = if p_gen_ref.is_empty() {
        quote! { struct #matcher_struct; }
    } else {
        let tuple = phantom_tuple(&p_gen_ref);
        quote! { struct #matcher_struct(::core::marker::PhantomData<fn() -> #tuple>); }
    };

    let motive_path = app(quote! { #dom::Motive }, param_args);
    let matcher_path = app(quote! { #dom::Matcher }, param_args);

    let has_elim_at_self_idx = if !indexed {
        app(quote! { #dom::HasElim }, param_args)
    } else {
        let mut args = param_args.clone();
        for (inm, _) in &idx_decls {
            args.push(quote! { #inm = Self::#inm });
        }
        app(quote! { #dom::HasElim }, &args)
    };

    let motive_idx_items: Vec<TokenStream> = idx_decls
        .iter()
        .map(|(inm, _)| quote! { type #inm = #inm; })
        .collect();

    let matcher_motive_item = if !indexed {
        quote! { type Motive = #motive_struct; }
    } else {
        let idx_decl_ts = ts_decls(&idx_decls);
        quote! { type Motive<#idx_decl_ts> = #motive_struct; }
    };

    let local_motive = quote! {
        #[doc = "The Unit motive."]
        #motive_decl

        #[doc = "The motive's value is Unit::AsType at every point."]
        #motive_gen_head #motive_path for #motive_struct {
            #(#motive_idx_items)*
            type At<P: #has_elim_at_self_idx> = Unit::AsType;
        }
    };

    let mut distinct: Vec<&Arm> = Vec::new();
    for arm in &m.arms {
        if !distinct.iter().any(|a| a.ctor == arm.ctor) {
            distinct.push(arm);
        }
    }

    let mut matcher_impls: Vec<TokenStream> = Vec::new();
    for arm in &distinct {
        let ctor_name = arm
            .ctor
            .last()
            .expect("the constructor path has at least one segment");
        let (_, typed) = split_pat_args(&arm.args);
        let mut gat: Vec<TokenStream> = Vec::new();
        for (n, b) in &typed {
            if has_interface(b) {
                gat.push(quote! { #n: #b });
            } else if is_recursive_arm_field(b, &st) {
                gat.push(quote! { #n: #b });
            } else if let Some(tc) = find_typecheck_arg(b) {
                gat.push(quote! { #n: TypeCheck<#tc> });
            } else if has_astrait(b) {
                let as_t = astrait_to_astype(b);
                let narrows_scrutinee_param = st
                    .params
                    .iter()
                    .any(|p| same_tokens(p, &as_t));
                if narrows_scrutinee_param {
                    gat.push(quote! { #n: TypeCheck<#as_t> });
                } else {
                    gat.push(quote! { #n: #b });
                }
            } else {
                gat.push(quote! { #n: #b });
            }
        }
        for (n, b) in &typed {
            if !has_interface(b) && is_recursive_arm_field(b, &st) {
                let ih = format_ident!("IH_{}", n);
                gat.push(quote! { #ih: TypeCheck<Unit::AsType> });
            }
        }
        let gat_decl = if gat.is_empty() {
            TokenStream::new()
        } else {
            quote! { <#(#gat),*> }
        };
        matcher_impls.push(quote! {
            type #ctor_name #gat_decl = Unit::Tt;
        });
    }

    let scrut_atb_check = if !st.atbs.is_empty() {
        if let Some(slot) = scrut_slot {
            let scrut_id = &telescope[slot].0;
            let stripped_ty = strip_scrut_atb_bounds(&st);
            let tel_decl = ts_decls(telescope);
            let sig_where = where_ts(sig_obligs);
            let mut assert_gens: Vec<(Ident, TokenStream)> = p_gens.clone();
            let mut atb_scan = TokenStream::new();
            for a in &st.atbs {
                atb_scan.extend(a.value.clone());
            }
            let extra_caps = capture_closure(&atb_scan, telescope);
            for c in extra_caps {
                if !assert_gens.iter().any(|(n, _)| *n == c.0) {
                    assert_gens.push(c);
                }
            }
            let scrut_s = Ident::new("__S", m.span);
            let mut assert_decls = assert_gens.clone();
            assert_decls.push((scrut_s.clone(), stripped_ty));
            let assert_decl_ts = ts_decls(&assert_decls);
            let mut assert_call_args: Vec<TokenStream> =
                assert_gens.iter().map(|(n, _)| quote! { #n }).collect();
            assert_call_args.push(quote! { #scrut_id });
            quote! {
                #[doc = "Checks that the scrutinee satisfies the ATB index bindings written in the match."]
                fn _assert_scrut<#assert_decl_ts>() {}
                #[doc = "Invokes `_assert_scrut` in the enclosing telescope."]
                fn _scrut_atb_check<#tel_decl>() #sig_where {
                    _assert_scrut::<#(#assert_call_args),*>();
                }
            }
        } else {
            TokenStream::new()
        }
    } else {
        TokenStream::new()
    };

    let wname = format_ident!("_match_{}_check", idx);
    let doc = format!(
        "The match-{idx} exhaustiveness witness: the arms form a complete matcher at the Unit motive, so a missing arm fails here with E0046."
    );
    quote_spanned! { m.span =>
        #[allow(dead_code)]
        #[doc = #doc]
        mod #wname {
            use super::*;

            #local_motive

            #[doc = "The complete matcher."]
            #matcher_decl

            #[doc = "All arms are present, at the Unit motive."]
            #p_gen_head #matcher_path for #matcher_struct {
                #matcher_motive_item

                #(#matcher_impls)*
            }

            #scrut_atb_check
        }
    }
}
