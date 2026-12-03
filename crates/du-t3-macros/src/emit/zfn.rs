//! Emission for clause-functions (`zfn` and `zfn as Sig`) under the
//! `Body: Eval<AllArgs...>` ABI: direct clauses, pattern matches (including
//! ATB-indexed `zenum` matches, arbitrary scrutinee expressions, and nested
//! matches), `ComputeBlock` `let`-telescopes, `_struct_k` struct-literal
//! carriers, and `Unit`-motive `Matcher` exhaustiveness witnesses.

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};

use crate::analyze::{
    app, astrait_to_astype, capture_closure, collect_calls, collect_self_call_args, dedup_obligs,
    detect_targs, find_typecheck_arg, has_astrait, has_interface, is_type_arg, is_type_bound,
    path_ts, rewrite_scope, scan_match, scan_match_arms_and_ty, scan_struct_lit,
    scrut_has_elim_no_atbs, single_ident, split_pat_args, split_scrut_type, strip_scrut_atb_bounds,
    subst_lets, subst_param, token_occurs, Oblig, ScrutType,
};
use crate::diagnostics::{compile_error, Error};
use crate::emit::{
    angle, impl_head, impl_head_spanned, module_allow, phantom_tuple, ts_decls, where_ts,
};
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
        Body::Lets(lets, fin) => lets
            .first()
            .map_or_else(|| first_span(fin, fallback), |l| l.span),
        Body::StructLit(sl) => sl.span,
    }
}

/// Collect signature obligations from parameter bounds and return bound.
fn collect_sig_obligs(telescope: &[(Ident, TokenStream)], ret: &TokenStream) -> Vec<Oblig> {
    let mut out = Vec::new();
    for (_, b) in telescope {
        out.extend(collect_calls(b, telescope));
    }
    out.extend(collect_calls(ret, telescope));
    dedup_obligs(out)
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
    /// Obligations from this module's own parameter and return bounds.
    sig_obligs: Vec<Oblig>,
    /// Enclosing top-level `zfn` signature for self-call obligation instantiation.
    self_sig: SelfSig,
}

/// Emit one `zfn` or `zfn as Sig` module.
pub fn emit_zfn(f: &Zfn) -> TokenStream {
    let telescope: Vec<(Ident, TokenStream)> = f
        .args
        .iter()
        .map(|p| (p.name.clone(), p.bound.clone()))
        .collect();
    let sig_obligs = collect_sig_obligs(&telescope, &f.ret);
    let self_sig = SelfSig::from_zfn(&f.name, &telescope, &sig_obligs);
    let kind = FnKind {
        sig: f.sig.clone(),
        telescope: telescope.clone(),
        ret: f.ret.clone(),
        sig_obligs,
        self_sig,
    };
    if let Body::Match(m) = &f.body {
        if let Some(id) = single_ident(&m.scrut) {
            if let Some(scrut_slot) = telescope.iter().position(|(n, _)| *n == id) {
                let atb_names = split_scrut_type(&m.ty)
                    .map(|st| st.atbs.iter().map(|a| a.name.to_string()).collect::<Vec<_>>())
                    .unwrap_or_default();
                let meta = top_zfn_meta(&f.sig, Some(scrut_slot), &atb_names);
                return emit_match_module(&f.name, &kind, Some(scrut_slot), m, 0, &f.uses, &meta);
            }
        }
    }
    let header = match &f.sig {
        Some(_) => zfn_as_header_items(&kind, f.name.span()),
        None => zfn_header_items(&kind.telescope, &kind.ret, &kind.sig_obligs),
    };
    let mut st = St::new();
    let (out, body_obligs, mods) = match lower_body(&f.body, &kind, &telescope, &kind.ret, &mut st)
    {
        Ok(v) => v,
        Err(e) => return e.into_compile_error(),
    };
    let mut obligs = kind.sig_obligs.clone();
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
        &header,
        None,
        &[clause],
        &mods,
    )
}

/// Emit the standalone `zfn` / `_match_k` header under the `Body: Eval<AllArgs...>` ABI.
fn zfn_header_items(
    telescope: &[(Ident, TokenStream)],
    ret: &TokenStream,
    sig_obligs: &[Oblig],
) -> TokenStream {
    let decl = ts_decls(telescope);
    let arg_names: Vec<TokenStream> = telescope.iter().map(|(n, _)| quote! { #n }).collect();
    let eval_generics = angle(&decl);
    let eval_applied = app(quote! { Eval }, &arg_names);
    let sig_where = where_ts(sig_obligs);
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
    let sig_where = where_ts(&kind.sig_obligs);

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
/// `emit::module_allow`).
#[allow(clippy::too_many_arguments)]
fn wrap_zfn_module(
    module: &Ident,
    span: Span,
    module_doc: &str,
    hidden: bool,
    meta: &str,
    marker: Option<&TokenStream>,
    uses: &[TokenStream],
    header: &TokenStream,
    witness: Option<&TokenStream>,
    clauses: &[TokenStream],
    child_mods: &[TokenStream],
) -> TokenStream {
    let use_items: Vec<TokenStream> = uses.iter().map(|u| quote! { use #u; }).collect();
    let doc_hidden = if hidden {
        quote! { #[doc(hidden)] }
    } else {
        TokenStream::new()
    };
    let module_allow = module_allow();
    quote_spanned! { span =>
        #[doc = #module_doc]
        #doc_hidden
        #module_allow
        pub mod #module {
            use super::*;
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
/// matches).
fn emit_match_module(
    module: &Ident,
    kind: &FnKind,
    scrut_slot: Option<usize>,
    m: &Match,
    match_idx: usize,
    uses: &[TokenStream],
    meta: &str,
) -> TokenStream {
    let header = match &kind.sig {
        Some(_) => zfn_as_header_items(kind, module.span()),
        None => zfn_header_items(&kind.telescope, &kind.ret, &kind.sig_obligs),
    };
    let witness = emit_witness(m, match_idx, scrut_slot, &kind.telescope, &kind.sig_obligs);

    let mut st = St::new();
    let mut clauses: Vec<TokenStream> = Vec::new();
    let mut child_mods: Vec<TokenStream> = Vec::new();
    for (i, arm) in m.arms.iter().enumerate() {
        let clause = match emit_clause(kind, scrut_slot, &m.ty, m.span, arm, &mut st, &mut child_mods)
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
        &header,
        Some(&witness),
        &clauses,
        &child_mods,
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
/// child_modules)`.
fn lower_body(
    b: &Body,
    kind: &FnKind,
    ambient: &[(Ident, TokenStream)],
    ret_bound: &TokenStream,
    st: &mut St,
) -> Result<(TokenStream, Vec<Oblig>, Vec<TokenStream>), Error> {
    match b {
        Body::Expr(e) => {
            let mut obligs = kind.self_sig.instantiate_self_calls(e);
            obligs.extend(collect_calls(e, ambient));
            Ok((e.clone(), dedup_obligs(obligs), Vec::new()))
        }
        Body::Match(inner) => lower_nested_match(inner, kind, ambient, ret_bound, st),
        Body::Lets(lets, fin) => {
            if lets.is_empty() {
                let mut obligs = kind.self_sig.instantiate_self_calls(fin);
                obligs.extend(collect_calls(fin, ambient));
                return Ok((fin.clone(), dedup_obligs(obligs), Vec::new()));
            }
            Ok(lower_block(lets, fin, ambient, ret_bound, &kind.self_sig, st))
        }
        Body::StructLit(sl) => Ok(lower_struct_lit(sl, ambient, &kind.self_sig, st)),
    }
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

    let scrut_parsed = split_scrut_type(&inner.ty).ok_or_else(|| {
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

    let (telescope, scrut_slot, out_args, mut obligs, match_meta) = match ambient_ident {
        Some(scrut_id) => {
            let mut scan = scan_match(inner);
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
            (telescope, scrut_slot, out_args, Vec::new(), meta)
        }
        None => {
            let mut scrut_obligs = kind.self_sig.instantiate_self_calls(&inner.scrut);
            scrut_obligs.extend(collect_calls(&inner.scrut, ambient));
            let mut scan = scan_match_arms_and_ty(inner);
            scan.extend(ret_bound.clone());
            let mut telescope = capture_closure(&scan, ambient);
            let scrut_param = Ident::new("__Scrut", inner.span);
            let mut out_args: Vec<TokenStream> =
                telescope.iter().map(|(n, _)| quote! { #n }).collect();
            let scrut_slot = telescope.len();
            let stripped_ty = strip_scrut_atb_bounds(&scrut_parsed);
            telescope.push((scrut_param, stripped_ty));
            out_args.push(inner.scrut.clone());
            let scrut_str = inner.scrut.to_string().replace(['\n', ';'], " ");
            let meta = format!(
                "kind=match;mode=expr_scrut;scrut={scrut_str};scrut_slot={scrut_slot}{atb_suffix}"
            );
            (telescope, scrut_slot, out_args, scrut_obligs, meta)
        }
    };

    let inner_sig_obligs = collect_sig_obligs(&telescope, ret_bound);
    let inner_kind = FnKind {
        sig: None,
        telescope: telescope.clone(),
        ret: ret_bound.clone(),
        sig_obligs: inner_sig_obligs,
        self_sig: kind.self_sig.clone(),
    };
    let module_ts = emit_match_module(
        &module,
        &inner_kind,
        Some(scrut_slot),
        inner,
        k,
        &[],
        &match_meta,
    );
    let out = app(quote! { #module::Call }, &out_args);
    let ev = app(quote! { #module::Eval }, &out_args);
    obligs.push(Oblig {
        pred: quote! { #module::Body: #ev },
    });
    Ok((out, dedup_obligs(obligs), vec![module_ts]))
}

/// Lower a struct literal into an anonymous `_struct_k` carrier module and
/// evaluate to `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`.
fn lower_struct_lit(
    sl: &StructLit,
    ambient: &[(Ident, TokenStream)],
    self_sig: &SelfSig,
    st: &mut St,
) -> (TokenStream, Vec<Oblig>, Vec<TokenStream>) {
    let k = st.struct_counter;
    st.struct_counter = k + 1;
    let module = format_ident!("_struct_{}", k);

    let scan = scan_struct_lit(sl);
    let caps = capture_closure(&scan, ambient);

    let mut rhs_obligs: Vec<Oblig> = Vec::new();
    for item in &sl.items {
        let rhs = match item {
            LitItem::Type { rhs, .. } => rhs,
            LitItem::Const { rhs, .. } => rhs,
            LitItem::Fn { body, .. } => body,
        };
        rhs_obligs.extend(self_sig.instantiate_self_calls(rhs));
        rhs_obligs.extend(collect_calls(rhs, ambient));
    }
    let rhs_obligs = dedup_obligs(rhs_obligs);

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

    let module_ts = emit_struct_module(&module, sl, &caps, &rhs_obligs);
    let mut obligs = rhs_obligs;
    obligs.push(iface_oblig);
    (data, dedup_obligs(obligs), vec![module_ts])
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

/// Lower a `let` compute block into a `_block_k` module.
fn lower_block(
    lets: &[Let],
    fin: &TokenStream,
    ambient: &[(Ident, TokenStream)],
    ret: &TokenStream,
    self_sig: &SelfSig,
    st: &mut St,
) -> (TokenStream, Vec<Oblig>, Vec<TokenStream>) {
    let mut scan = TokenStream::new();
    for l in lets {
        let b = &l.bound;
        let r = &l.rhs;
        scan.extend(quote! { #b #r });
    }
    scan.extend(fin.clone());
    scan.extend(ret.clone());

    let caps = capture_closure(&scan, ambient);

    let mut obligs: Vec<Oblig> = Vec::new();
    for l in lets {
        let rhs_sub = subst_lets(&l.rhs, lets);
        obligs.extend(self_sig.instantiate_self_calls(&rhs_sub));
        obligs.extend(collect_calls(&rhs_sub, ambient));
    }
    let fin_sub = subst_lets(fin, lets);
    obligs.extend(self_sig.instantiate_self_calls(&fin_sub));
    obligs.extend(collect_calls(&fin_sub, ambient));
    let obligs = dedup_obligs(obligs);

    let k = st.block_counter;
    st.block_counter = k + 1;
    let module = format_ident!("_block_{}", k);

    let module_ts = emit_block_module(&module, &caps, lets, fin, ret, &obligs);

    let cap_names: Vec<TokenStream> = caps.iter().map(|(n, _)| quote! { #n }).collect();
    let local_capture = app(quote! { #module::LocalCapture }, &cap_names);
    let block_targs = detect_targs(&cap_names, ambient);
    let compute_ref = app(quote! { #module::ComputeBlock }, &block_targs);
    let out = quote! { <#local_capture as #compute_ref>::__Return };
    let oblig = Oblig {
        pred: quote! { #local_capture: #compute_ref },
    };
    (out, vec![oblig], vec![module_ts])
}

/// Emit one `_block_k` compute-block module.
fn emit_block_module(
    module: &Ident,
    caps: &[(Ident, TokenStream)],
    lets: &[Let],
    fin: &TokenStream,
    ret: &TokenStream,
    obligs: &[Oblig],
) -> TokenStream {
    let targ_caps: Vec<Ident> = caps
        .iter()
        .filter(|(_, b)| is_type_bound(b))
        .map(|(n, _)| n.clone())
        .collect();
    let other_caps: Vec<(Ident, TokenStream)> = caps
        .iter()
        .filter(|(_, b)| !is_type_bound(b))
        .cloned()
        .collect();
    let targ_decl = ts_decls(
        &targ_caps
            .iter()
            .map(|n| (n.clone(), quote! { Type }))
            .collect::<Vec<_>>(),
    );
    let targ_ref: Vec<TokenStream> = targ_caps.iter().map(|n| quote! { #n }).collect();

    let other_cap_names: Vec<Ident> = other_caps.iter().map(|(n, _)| n.clone()).collect();
    let capture_items: Vec<TokenStream> = other_caps
        .iter()
        .enumerate()
        .map(|(i, (n, b))| {
            let earlier = &other_cap_names[..i];
            let b = rewrite_scope(b, earlier);
            quote! { type #n: #b; }
        })
        .collect();

    let let_names: Vec<Ident> = lets.iter().map(|l| l.name.clone()).collect();
    let mut scope_names = other_cap_names.clone();
    scope_names.extend(let_names.iter().cloned());
    let block_items: Vec<TokenStream> = lets
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let n = &l.name;
            let earlier: Vec<Ident> = scope_names[..other_cap_names.len() + i].to_vec();
            let b = rewrite_scope(&l.bound, &earlier);
            quote_spanned! { l.span => type #n: #b; }
        })
        .collect();
    let ret_rw = rewrite_scope(ret, &scope_names);

    let capture_def = if targ_caps.is_empty() {
        quote! { Capture }
    } else {
        quote! { Capture<#targ_decl> }
    };
    let capture_ref = app(quote! { Capture }, &targ_ref);
    let compute_def = if targ_caps.is_empty() {
        quote! { ComputeBlock }
    } else {
        quote! { ComputeBlock<#targ_decl> }
    };
    let compute_ref = app(quote! { ComputeBlock }, &targ_ref);

    let caps_decl = ts_decls(caps);
    let caps_args: Vec<TokenStream> = caps.iter().map(|(n, _)| quote! { #n }).collect();
    let caps_applied = app(quote! { LocalCapture }, &caps_args);
    let local_capture_decl = if caps.is_empty() {
        quote! { pub struct LocalCapture; }
    } else {
        let caps_tuple = phantom_tuple(&caps_args);
        quote! { pub struct LocalCapture<#caps_decl>(::core::marker::PhantomData<fn() -> #caps_tuple>); }
    };
    let capture_impl_items: Vec<TokenStream> = other_caps
        .iter()
        .map(|(n, _)| quote! { type #n = #n; })
        .collect();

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
    let fin_rw = rewrite_scope(fin, &let_names);
    let block_span = lets
        .first()
        .map_or_else(|| first_span(fin, Span::call_site()), |l| l.span);
    let fin_span = first_span(fin, block_span);
    let fin_item = quote_spanned! { fin_span => type __Return = #fin_rw; };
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

            #[doc = "The captures from the enclosing scope: `Type` parameters as generic trait parameters, the rest as associated types."]
            pub trait #capture_def {
                #(#capture_items)*
            }

            #[doc = "The block telescope: the let-bound values, then the result."]
            pub trait #compute_def: #capture_ref {
                #(#block_items)*

                #[doc = "The block's result."]
                type __Return: #ret_rw;
            }

            #[doc = "The local capture record."]
            #local_capture_decl

            #[doc = "The record is a substitution for the captures."]
            #head #capture_ref for #caps_applied {
                #(#capture_impl_items)*
            }

            #[doc = "The block: earlier let names are substituted by their right-hand sides in the where-clauses; the bodies keep their Self spellings."]
            #head #compute_ref for #caps_applied #where_clause {
                #(#compute_items)*

                #fin_item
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
        .all(|(a, b)| a.to_string() == b.to_string())
}

/// Emit the `Unit`-motive exhaustiveness witness (`_match_k_check`) for one
/// match, implementing the real `{Dom}::Motive` and `{Dom}::Matcher` (supporting
/// both non-indexed domains and ATB-indexed GADTs).
fn emit_witness(
    m: &Match,
    idx: usize,
    scrut_slot: Option<usize>,
    telescope: &[(Ident, TokenStream)],
    sig_obligs: &[Oblig],
) -> TokenStream {
    let st = match split_scrut_type(&m.ty) {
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

    let mut idx_decls: Vec<(Ident, TokenStream)> = Vec::new();
    for atb in &st.atbs {
        let bound = if let Some(b) = &atb.bound {
            b.clone()
        } else if let Some(id) = single_ident(&atb.value) {
            match telescope.iter().find(|(n, _)| *n == id) {
                Some((_, b)) => b.clone(),
                None => {
                    return compile_error(
                        atb.name.span(),
                        "du_t3::program!: cannot infer index bound locally; write `Idx: Bound = Expr`",
                    );
                }
            }
        } else if is_type_arg(&atb.value, telescope) {
            quote! { Type }
        } else {
            return compile_error(
                atb.name.span(),
                "du_t3::program!: cannot infer index bound locally; write `Idx: Bound = Expr`",
            );
        };
        idx_decls.push((atb.name.clone(), bound));
    }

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

    let has_elim_at_self_idx = if idx_decls.is_empty() {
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

    let matcher_motive_item = if idx_decls.is_empty() {
        quote! { type Motive = #motive_struct; }
    } else {
        let idx_decl_ts = ts_decls(&idx_decls);
        quote! { type Motive<#idx_decl_ts> = #motive_struct; }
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
                gat.push(quote! { #n: TypeCheck<#as_t> });
            } else {
                return compile_error(n.span(), "du_t3::program!: unsupported arm-field bound");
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

            #[doc = "The Unit motive."]
            #motive_decl

            #[doc = "The motive's value is Unit::AsType at every point."]
            #motive_gen_head #motive_path for #motive_struct {
                #(#motive_idx_items)*
                type At<P: #has_elim_at_self_idx> = Unit::AsType;
            }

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
