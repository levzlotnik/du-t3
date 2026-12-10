//! Surface AST -> IR lowering: builds the same-block `DomainIndexTable` and
//! lowers `decl zfn`, `zfn`, and `zfn as Sig` items into `ir/`.

mod body;
mod carrier;
mod match_;
mod pi;
mod precond;

use proc_macro2::{Ident, Span, TokenStream};
use quote::{format_ident, quote};

use crate::analyze::{
    collect_self_call_args, ctor_view, dedup_obligs, first_receiver_span,
    first_receiver_span_body, scrut_has_elim_no_atbs, split_scrut_type, subst_param, Oblig,
};
use crate::diagnostics::Error;
use crate::emit::oblig::user_where_obligs;
use crate::ir::{
    CascadeBody, CascadeSpec, ChildMod, CtorIndexInfo, DomainIndexInfo, DomainIndexTable,
    PiImplSpec, PiSigSpec, ScopeNesting, Telescope,
};
use crate::syntax::{Body, DeclZfn, Item, LifetimeParam, Param, Zfn};
use crate::tokens::{app, first_span, single_ident};

pub use pi::lower_decl_zfn;

/// Build the same-block `DomainIndexTable` from every indexed `zenum` in
/// `items`.
pub fn build_domain_index_table(items: &[Item]) -> DomainIndexTable {
    let mut domains = Vec::new();
    for item in items {
        let Item::Zenum(z) = item else { continue };
        if z.indices.is_empty() {
            continue;
        }
        let mut ctors = Vec::new();
        for c in &z.ctors {
            let Some(view) = ctor_view(z, c) else {
                continue;
            };
            let fields = view.fields.iter().map(|(n, _)| n.to_string()).collect();
            let ret_indices = view
                .ret_indices
                .iter()
                .map(|(n, v)| (n.to_string(), v.clone()))
                .collect();
            ctors.push(CtorIndexInfo {
                name: c.name.to_string(),
                fields,
                ret_indices,
            });
        }
        domains.push(DomainIndexInfo {
            name: z.name.to_string(),
            ctors,
        });
    }
    DomainIndexTable { domains }
}

/// The lowered result of a `zfn` or `zfn as Sig` item.
pub enum LoweredZfn {
    /// A standalone `zfn`.
    Standalone(Box<CascadeSpec>),
    /// A `zfn as Sig[<Args...>]` implementation.
    PiImpl(Box<PiImplSpec>),
}

/// Signature information of the enclosing top-level `zfn` for instantiating
/// its signature obligations (return preconditions + user `where`) at
/// recursive self-call sites.
#[derive(Clone)]
pub(crate) struct Recursion {
    /// Owning `zfn` module name.
    pub name: String,
    /// Owning `zfn` lifetime parameters.
    pub lifetimes: Vec<LifetimeParam>,
    /// Owning `zfn` telescope parameter names and optional qualifying traits.
    params: Vec<(String, Option<TokenStream>)>,
    /// Enclosing `zfn` obligations to instantiate at self-calls.
    obligs: Vec<Oblig>,
}

impl Recursion {
    /// Build the recursion signature of a top-level `zfn`.
    pub fn new(
        name: &Ident,
        lifetimes: &[LifetimeParam],
        telescope: &[(Ident, TokenStream)],
        obligs: Vec<Oblig>,
    ) -> Self {
        let params = telescope
            .iter()
            .map(|(n, b)| {
                let qual = split_scrut_type(b).map(|st| scrut_has_elim_no_atbs(&st));
                (n.to_string(), qual)
            })
            .collect();
        Self {
            name: name.to_string(),
            lifetimes: lifetimes.to_vec(),
            params,
            obligs,
        }
    }

    /// Instantiate `self.obligs` for every recursive self-call
    /// `SelfName::Call<args...>` or `__fn::Call<args...>` inside `ts`.
    pub fn instantiate(&self, ts: &TokenStream) -> Vec<Oblig> {
        if self.obligs.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let lifetime_count = self.lifetimes.len();
        for call_args in collect_self_call_args(ts, &self.name) {
            let args = if call_args.len() == self.params.len() + lifetime_count {
                &call_args[lifetime_count..]
            } else {
                &call_args[..]
            };
            if args.len() != self.params.len() {
                continue;
            }
            for ob in &self.obligs {
                let mut pred = ob.pred.clone();
                for ((pname, pqual), arg) in self.params.iter().zip(args.iter()) {
                    pred = subst_param(&pred, pname, arg, pqual.as_ref());
                }
                out.push(Oblig { pred });
            }
        }
        out
    }
}

/// Shared lowering state for one module: minted child-module counters, child
/// sink, recursion signature, and same-block domain index table.
pub(crate) struct LowerCtx<'a> {
    pub match_counter: usize,
    pub block_counter: usize,
    pub struct_counter: usize,
    pub child_mods: Vec<ChildMod>,
    pub recursion: Recursion,
    pub domain_table: &'a DomainIndexTable,
}

impl<'a> LowerCtx<'a> {
    /// Fresh lowering context for a module.
    pub fn new(recursion: Recursion, domain_table: &'a DomainIndexTable) -> Self {
        Self {
            match_counter: 0,
            block_counter: 0,
            struct_counter: 0,
            child_mods: Vec::new(),
            recursion,
            domain_table,
        }
    }

    /// Spawn a child lowering context for a nested module (`_match_k`,
    /// `_block_k`, `_struct_k`) sharing the same recursion signature and
    /// domain table, with its own local child-module sink.
    pub fn child(&self) -> LowerCtx<'a> {
        LowerCtx {
            match_counter: 1,
            block_counter: 0,
            struct_counter: 0,
            child_mods: Vec::new(),
            recursion: self.recursion.clone(),
            domain_table: self.domain_table,
        }
    }

    /// Mint the next `_match_k` index and identifier.
    pub fn next_match(&mut self) -> (usize, Ident) {
        let k = self.match_counter;
        self.match_counter += 1;
        (k, format_ident!("_match_{k}"))
    }

    /// Mint the next `_block_k` identifier.
    pub fn next_block(&mut self) -> Ident {
        let k = self.block_counter;
        self.block_counter += 1;
        format_ident!("_block_{k}")
    }

    /// Mint the next `_struct_k` identifier.
    pub fn next_struct(&mut self) -> Ident {
        let k = self.struct_counter;
        self.struct_counter += 1;
        format_ident!("_struct_{k}")
    }
}

/// Span of the first `Self` receiver in a top-level `zfn`, if any.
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

/// Extract a representative surface span for a `Body`.
pub(crate) fn body_span(b: &Body, fallback: Span) -> Span {
    match b {
        Body::Expr(e) => first_span(e).unwrap_or(fallback),
        Body::Match(m) => m.span,
        Body::Lets(lets, tail) => lets
            .first()
            .map_or_else(|| body_span(tail, fallback), |l| l.span),
        Body::StructLit(sl) => sl.span,
        Body::Impossible(sp) => *sp,
    }
}

/// Lower one top-level `zfn` or `zfn as Sig`.
pub fn lower_zfn(f: &Zfn, domain_table: &DomainIndexTable) -> Result<LoweredZfn, Error> {
    if let Some(span) = top_level_receiver_span(f) {
        return Err(Error::new(
            span,
            "du_t3::program!: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`; write the parameter's bound explicitly",
        ));
    }
    lower_zfn_at(f, ScopeNesting::TopLevel, domain_table)
}

/// Lower one associated `zfn` or `zfn as Sig` inside `impl Dom { ... }`.
pub fn lower_zfn_in(
    f: &Zfn,
    dom: &Ident,
    domain_table: &DomainIndexTable,
) -> Result<LoweredZfn, Error> {
    lower_zfn_at(
        f,
        ScopeNesting::InDomain { dom: dom.clone() },
        domain_table,
    )
}

/// Lower a `zfn` or `zfn as Sig` at the given `ScopeNesting`.
fn lower_zfn_at(
    f: &Zfn,
    nesting: ScopeNesting,
    domain_table: &DomainIndexTable,
) -> Result<LoweredZfn, Error> {
    if let Some(sig) = &f.sig {
        return pi::lower_pi_impl(f, sig, nesting, domain_table)
            .map(|spec| LoweredZfn::PiImpl(Box::new(spec)));
    }
    lower_standalone_zfn(f, nesting, domain_table)
        .map(|spec| LoweredZfn::Standalone(Box::new(spec)))
}

/// Lower a standalone `zfn` into `CascadeSpec`.
fn lower_standalone_zfn(
    f: &Zfn,
    nesting: ScopeNesting,
    domain_table: &DomainIndexTable,
) -> Result<CascadeSpec, Error> {
    let tel_pairs = Param::telescope(&f.args);
    let telescope = Telescope::from_pairs(f.lifetimes.clone(), &tel_pairs);
    let user_obligs = user_where_obligs(&tel_pairs, &f.where_preds)?;

    let self_map = precond::named_self_map(&tel_pairs);
    let self_input_bounds = precond::selfify_param_bounds(&tel_pairs, &self_map);
    let input_plain_preds = precond::input_preds(&tel_pairs, &user_obligs);

    let ret = precond::extract_ret_spec(&f.ret, &self_map);

    let mut rec_obligs = input_plain_preds.clone();
    for p in &ret.preconds {
        let cc = app(
            {
                let c = &p.callee;
                quote! { #c::CanCall }
            },
            &p.raw_args,
        );
        rec_obligs.push(Oblig {
            pred: quote! { (): #cc },
        });
    }
    let recursion = Recursion::new(&f.name, &f.lifetimes, &tel_pairs, dedup_obligs(rec_obligs));
    let mut ctx = LowerCtx::new(recursion, domain_table);

    let (body, meta) = lower_top_body(
        &f.body,
        f.name.span(),
        &f.lifetimes,
        &tel_pairs,
        &f.ret,
        &ret,
        &input_plain_preds,
        &user_obligs,
        None,
        &mut ctx,
    )?;

    Ok(CascadeSpec {
        attrs: f.attrs.clone(),
        name: f.name.clone(),
        span: f.name.span(),
        nesting,
        uses: f.uses.clone(),
        meta,
        telescope,
        self_input_bounds,
        input_plain_preds,
        ret,
        body,
        child_mods: ctx.child_mods,
    })
}

/// Lower the top-level body of a standalone `zfn` or `zfn as Sig` into a
/// `CascadeBody` (either `CascadeBody::Match` for a top-level `match` or
/// `CascadeBody::Direct` for expressions, `let` blocks, and struct literals),
/// returning `(body, meta_string)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lower_top_body(
    b: &Body,
    fn_span: Span,
    lifetimes: &[LifetimeParam],
    tel_pairs: &[(Ident, TokenStream)],
    raw_ret: &TokenStream,
    ret_spec: &crate::ir::RetSpec,
    enclosing_sig_obligs: &[Oblig],
    user_obligs: &[Oblig],
    sig_meta_prefix: Option<&str>,
    ctx: &mut LowerCtx<'_>,
) -> Result<(CascadeBody, String), Error> {
    if let Body::Match(m) = b {
        let is_param = single_ident(&m.scrut)
            .and_then(|id| tel_pairs.iter().position(|(n, _)| *n == id));
        if is_param.is_some() {
            let (match_mod, delegation, atb_names) = match_::lower_top_match(
                m,
                lifetimes,
                tel_pairs,
                raw_ret,
                enclosing_sig_obligs,
                user_obligs,
                ctx,
            )?;
            let meta = crate::emit::meta::top_zfn_meta(sig_meta_prefix, is_param, &atb_names);
            let precond_names = ret_spec.preconds.iter().map(|p| p.name.clone()).collect();
            return Ok((
                CascadeBody::Match {
                    span: m.span,
                    scrut_expr: delegation.scrut_expr,
                    dom_has_elim: delegation.dom_has_elim,
                    matcher_args: delegation.matcher_args,
                    in_domain_args: delegation.in_domain_args,
                    obligs: delegation.obligs,
                    precond_names,
                    match_mod: Box::new(match_mod),
                },
                meta,
            ));
        }
    }

    let lowered = body::lower_body(b, lifetimes, tel_pairs, raw_ret, ctx)?;
    let mut obligs = lowered.obligs;
    for p in &ret_spec.preconds {
        let cc = app(
            {
                let c = &p.callee;
                quote! { #c::CanCall }
            },
            &p.raw_args,
        );
        obligs.push(Oblig {
            pred: quote! { (): #cc },
        });
    }
    let precond_assigns: Vec<(Ident, TokenStream)> = ret_spec
        .preconds
        .iter()
        .map(|p| (p.name.clone(), p.assign_bundle.clone()))
        .collect();
    let meta = crate::emit::meta::top_zfn_meta(sig_meta_prefix, None, &[]);
    Ok((
        CascadeBody::Direct {
            span: body_span(b, fn_span),
            expr: lowered.expr,
            obligs: dedup_obligs(obligs),
            precond_assigns,
        },
        meta,
    ))
}

/// Re-export `DeclZfn` lowering signature cleanly.
pub fn lower_pi(d: &DeclZfn) -> Result<PiSigSpec, Error> {
    lower_decl_zfn(d)
}
