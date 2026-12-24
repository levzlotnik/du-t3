//! Surface AST -> IR lowering: builds the same-block `DomainIndexTable` and
//! lowers standalone and associated `zfn`s into `ir::CascadeSpec`.

mod body;
mod carrier;
mod holes;
mod match_;
mod match_arm;
mod match_atb;
mod pi_motive;
pub(crate) mod ret;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use proc_macro2::{Ident, Span, TokenStream};
use quote::format_ident;

use crate::analyze::recursion::RecContext;
use crate::analyze::{
    ctor_view, dedup_obligs, first_receiver_span, first_receiver_span_body, split_scrut_type,
};
use crate::diagnostics::Error;
use crate::emit::oblig::normalize_where_pred;
use crate::ir::{
    CascadeBody, CascadeSpec, ChildMod, CtorIndexInfo, DomainIndexInfo, DomainIndexTable, HoleSpec,
    RetSpec, ScopeNesting, Telescope, TypeParam,
};
use crate::syntax::{Body, Item, LifetimeParam, Param, Zfn};
use crate::tokens::{first_span, single_ident};

/// One ambient variable in scope during lowering.
#[derive(Clone)]
pub(crate) struct Amb {
    /// Variable name.
    pub name: Ident,
    /// Surface bound (or weakened bound for `let` bindings).
    pub bound: TokenStream,
    /// Canonical bound for `let`-bound DTT values (used to re-establish
    /// `NormalForm<__NF: Canon>` on nested matches and struct literals).
    pub canon: Option<TokenStream>,
    /// Whether this entry originated from a `let` binding in a `ComputeBlock`.
    pub is_let: bool,
}

impl Amb {
    /// Convert a slice of `Amb` into `(Ident, TokenStream)` pairs.
    pub fn as_pairs(amb: &[Amb]) -> Vec<(Ident, TokenStream)> {
        amb.iter()
            .map(|a| (a.name.clone(), a.bound.clone()))
            .collect()
    }
}

/// Build the same-block `DomainIndexTable` from every `zenum`, `zfn`, `impl`,
/// and `use zfn` item in `items`.
pub fn build_domain_index_table(items: &[Item]) -> DomainIndexTable {
    let mut table = DomainIndexTable::default();
    for item in items {
        match item {
            Item::Zenum(z) => {
                let params: Vec<TypeParam> = z
                    .params
                    .iter()
                    .map(|p| TypeParam {
                        name: p.name.clone(),
                        bound: (!p.bound.is_empty()).then(|| p.bound.clone()),
                    })
                    .collect();
                let indices: Vec<TypeParam> = z
                    .indices
                    .iter()
                    .map(|p| TypeParam {
                        name: p.name.clone(),
                        bound: (!p.bound.is_empty()).then(|| p.bound.clone()),
                    })
                    .collect();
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
                table.domains.push(DomainIndexInfo {
                    name: z.name.to_string(),
                    params,
                    indices,
                    ctors,
                });
            }
            Item::Zstruct(s) => {
                table.register_zstruct(s.name.to_string());
                for si in &s.items {
                    if let crate::syntax::StructItem::Type {
                        name,
                        generic_args,
                        where_clause,
                        bound,
                        ..
                    } = si
                    {
                        if generic_args.is_empty()
                            && where_clause.is_empty()
                            && (crate::analyze::has_value_conjunct(bound)
                                || crate::analyze::has_of_type_conjunct(bound))
                        {
                            table.register_projection(format!("{}::{}", s.name, name));
                        }
                    }
                }
            }
            Item::DeclZfn(d) => {
                table.register_zfn(format!("{}::{}", d.name, crate::convention::names::PI_APP));
                if !d.indices.is_empty() {
                    let params: Vec<TypeParam> = d
                        .targs
                        .iter()
                        .map(|p| TypeParam {
                            name: p.name.clone(),
                            bound: (!p.bound.is_empty()).then(|| p.bound.clone()),
                        })
                        .collect();
                    let indices: Vec<TypeParam> = d
                        .indices
                        .iter()
                        .map(|p| TypeParam {
                            name: p.name.clone(),
                            bound: (!p.bound.is_empty()).then(|| p.bound.clone()),
                        })
                        .collect();
                    table.domains.push(DomainIndexInfo {
                        name: d.name.to_string(),
                        params,
                        indices,
                        ctors: Vec::new(),
                    });
                }
            }
            Item::Use(u) if u.kind == crate::syntax::UseKind::Zstruct => {
                for leaf in &u.leaves {
                    let local = leaf.alias.as_ref().unwrap_or(&leaf.name);
                    if local != "_" {
                        table.register_external_zstruct(local.to_string());
                    } else if leaf.prefix.is_empty() {
                        table.register_external_zstruct(leaf.name.to_string());
                    }
                    if let Some(prev) = leaf.prefix.last() {
                        table.register_external_zstruct(format!("{prev}::{}", leaf.name));
                    }
                    if !leaf.prefix.is_empty() {
                        let mut parts: Vec<String> =
                            leaf.prefix.iter().map(ToString::to_string).collect();
                        parts.push(leaf.name.to_string());
                        table.register_external_zstruct(parts.join("::"));
                    }
                }
            }
            Item::Use(u) if u.kind == crate::syntax::UseKind::DeclZfn => {
                let app_seg = crate::convention::names::PI_APP;
                for leaf in &u.leaves {
                    let local = leaf.alias.as_ref().unwrap_or(&leaf.name);
                    if local != "_" {
                        table.register_zfn(format!("{local}::{app_seg}"));
                    } else if leaf.prefix.is_empty() {
                        table.register_zfn(format!("{}::{app_seg}", leaf.name));
                    }
                    if let Some(prev) = leaf.prefix.last() {
                        table.register_zfn(format!("{prev}::{}::{app_seg}", leaf.name));
                    }
                    if !leaf.prefix.is_empty() {
                        let mut parts: Vec<String> =
                            leaf.prefix.iter().map(ToString::to_string).collect();
                        parts.push(leaf.name.to_string());
                        parts.push(app_seg.to_string());
                        table.register_zfn(parts.join("::"));
                    }
                }
            }
            Item::Zfn(f) => {
                table.register_zfn(f.name.to_string());
            }
            Item::Impl(block) => {
                for ii in &block.items {
                    if let crate::syntax::ImplItem::Zfn(f) = ii {
                        table.register_zfn(format!("{}::{}", block.target, f.name));
                    }
                }
            }
            Item::Use(u) if u.kind == crate::syntax::UseKind::Zfn => {
                for leaf in &u.leaves {
                    let local = leaf.alias.as_ref().unwrap_or(&leaf.name);
                    if local != "_" {
                        table.register_zfn(local.to_string());
                    } else if leaf.prefix.is_empty() {
                        table.register_zfn(leaf.name.to_string());
                    }
                    if let Some(prev) = leaf.prefix.last() {
                        table.register_zfn(format!("{prev}::{}", leaf.name));
                    }
                    if !leaf.prefix.is_empty() {
                        let mut parts: Vec<String> =
                            leaf.prefix.iter().map(ToString::to_string).collect();
                        parts.push(leaf.name.to_string());
                        table.register_zfn(parts.join("::"));
                    }
                }
            }
            _ => {}
        }
    }
    table
}

/// Signature information of the enclosing top-level `zfn` for emitting
/// non-vacuous recursive self-call evaluation obligations.
#[derive(Clone)]
pub(crate) struct SelfCallInfo {
    /// Owning `zfn` struct name.
    pub name: Ident,
    /// Enclosing domain name when inside `impl Dom { ... }`.
    pub dom: Option<Ident>,
    /// Number of lifetime parameters on the `zfn`.
    pub lifetimes_count: usize,
    /// Type/term parameters of the `zfn`.
    pub params: Vec<(Ident, TokenStream)>,
    /// Parsed return specification of the `zfn`.
    pub ret: RetSpec,
    /// Validated user `where` predicates of the `zfn`.
    pub user_where: Vec<TokenStream>,
}

/// Shared lowering state for one module: minted child-module counters, child
/// sink, per-`zfn` hole registry, module path from `__fn`, current enclosing
/// hole carrier, recursive self-call info, recursive arm fields, and same-block
/// domain table.
pub(crate) struct LowerCtx<'a> {
    pub match_counter: Rc<Cell<usize>>,
    pub block_counter: Rc<Cell<usize>>,
    pub struct_counter: Rc<Cell<usize>>,
    pub child_mods: Vec<ChildMod>,
    pub mod_path: Vec<Ident>,
    pub hole_enclosing: TokenStream,
    holes: Rc<RefCell<Vec<HoleSpec>>>,
    pub self_call: SelfCallInfo,
    pub eval_fields: Vec<Ident>,
    pub rec: RecContext,
    pub domain_table: &'a DomainIndexTable,
}

impl<'a> LowerCtx<'a> {
    /// Fresh lowering context for a top-level `zfn`.
    pub fn new(
        self_call: SelfCallInfo,
        domain_table: &'a DomainIndexTable,
        hole_enclosing: TokenStream,
    ) -> Self {
        Self {
            match_counter: Rc::new(Cell::new(0)),
            block_counter: Rc::new(Cell::new(0)),
            struct_counter: Rc::new(Cell::new(0)),
            child_mods: Vec::new(),
            mod_path: Vec::new(),
            hole_enclosing,
            holes: Rc::new(RefCell::new(Vec::new())),
            self_call,
            eval_fields: Vec::new(),
            rec: RecContext::none(),
            domain_table,
        }
    }

    /// Spawn a child lowering context for a nested module (`_match_k`,
    /// `_block_k`, `_struct_k`) sharing the same per-`zfn` monotonic counters,
    /// hole registry, self-call info, and domain table, with its own local
    /// child-module sink.
    pub fn child(&self, mod_name: Ident) -> LowerCtx<'a> {
        let mut mod_path = self.mod_path.clone();
        mod_path.push(mod_name);
        LowerCtx {
            match_counter: Rc::clone(&self.match_counter),
            block_counter: Rc::clone(&self.block_counter),
            struct_counter: Rc::clone(&self.struct_counter),
            child_mods: Vec::new(),
            mod_path,
            hole_enclosing: self.hole_enclosing.clone(),
            holes: Rc::clone(&self.holes),
            self_call: self.self_call.clone(),
            eval_fields: self.eval_fields.clone(),
            rec: self.rec.clone(),
            domain_table: self.domain_table,
        }
    }

    /// Register one named hole `?name` in the enclosing `zfn`'s hole registry,
    /// rejecting duplicates inside the same function (normalizing raw `r#`
    /// identifiers so `?x` and `?r#x` cannot collide).
    pub fn push_hole(&self, spec: HoleSpec) -> Result<(), Error> {
        let mut holes = self.holes.borrow_mut();
        let spec_raw = spec.name.to_string();
        let spec_key = spec_raw.strip_prefix("r#").unwrap_or(&spec_raw);
        if holes.iter().any(|h| {
            let existing = h.name.to_string();
            existing.strip_prefix("r#").unwrap_or(&existing) == spec_key
        }) {
            return Err(Error::new(
                spec.span,
                format!(
                    "du_t3::program!: duplicate hole name `?{}` in the same function",
                    spec.name
                ),
            ));
        }
        holes.push(spec);
        Ok(())
    }

    /// Drain all registered holes for the enclosing `zfn` in discovery order.
    pub fn take_holes(&self) -> Vec<HoleSpec> {
        std::mem::take(&mut *self.holes.borrow_mut())
    }

    /// Mint the next `_match_k` identifier.
    pub fn next_match(&mut self) -> Ident {
        let k = self.match_counter.get();
        self.match_counter.set(k + 1);
        format_ident!("_match_{k}")
    }

    /// Mint the next `_block_k` identifier.
    pub fn next_block(&mut self) -> Ident {
        let k = self.block_counter.get();
        self.block_counter.set(k + 1);
        format_ident!("_block_{k}")
    }

    /// Mint the next `_struct_k` identifier.
    pub fn next_struct(&mut self) -> Ident {
        let k = self.struct_counter.get();
        self.struct_counter.set(k + 1);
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

/// Lower one top-level `zfn`.
pub fn lower_zfn(f: &Zfn, domain_table: &DomainIndexTable) -> Result<CascadeSpec, Error> {
    if let Some(span) = top_level_receiver_span(f) {
        return Err(Error::new(
            span,
            "du_t3::program!: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`; write the parameter's bound explicitly",
        ));
    }
    lower_standalone_zfn(f, ScopeNesting::TopLevel, domain_table)
}

/// Lower one associated `zfn` inside `impl Dom { ... }`.
pub fn lower_zfn_in(
    f: &Zfn,
    dom: &Ident,
    domain_table: &DomainIndexTable,
) -> Result<CascadeSpec, Error> {
    lower_standalone_zfn(
        f,
        ScopeNesting::InDomain { dom: dom.clone() },
        domain_table,
    )
}

/// Lower a standalone or associated `zfn` into `CascadeSpec`.
fn lower_standalone_zfn(
    f: &Zfn,
    nesting: ScopeNesting,
    domain_table: &DomainIndexTable,
) -> Result<CascadeSpec, Error> {
    let tel_pairs = Param::telescope(&f.args);
    let telescope = Telescope::from_pairs(f.lifetimes.clone(), &tel_pairs);
    let mut where_preds = Vec::with_capacity(f.where_preds.len());
    for wp in &f.where_preds {
        where_preds.push(normalize_where_pred(wp)?);
    }

    let mut ret = ret::parse_ret_spec(&f.ret, domain_table);
    if let (crate::ir::RetKind::Value(info), Body::Match(m)) = (&mut ret.kind, &f.body) {
        if let Some(ty) = &m.ty {
            if let Some(st) = split_scrut_type(ty) {
                let ret_dom = info.dom_segs.last().map(|i| i.to_string());
                let scrut_dom = st.dom.last().map(|i| i.to_string());
                if ret_dom == scrut_dom {
                    for idx in &mut info.indices {
                        if idx.bound.is_none() {
                            if let Some(a) = st.atbs.iter().find(|a| a.name == idx.name) {
                                idx.bound = a.bound.clone();
                            }
                        }
                    }
                }
            }
        }
    }
    let dom_opt = match &nesting {
        ScopeNesting::InDomain { dom } => Some(dom.clone()),
        _ => None,
    };
    let self_call = SelfCallInfo {
        name: f.name.clone(),
        dom: dom_opt,
        lifetimes_count: f.lifetimes.len(),
        params: tel_pairs.clone(),
        ret: ret.clone(),
        user_where: where_preds.clone(),
    };
    let tel_idents: Vec<Ident> = tel_pairs.iter().map(|(n, _)| n.clone()).collect();
    let app_enclosing = holes::carrier_in_path(&[], &f.name, &f.lifetimes, &tel_idents);
    let mut ctx = LowerCtx::new(self_call, domain_table, app_enclosing);

    let top_amb: Vec<Amb> = tel_pairs
        .iter()
        .map(|(n, b)| Amb {
            name: n.clone(),
            bound: b.clone(),
            canon: None,
            is_let: false,
        })
        .collect();
    let is_block_body = matches!(&f.body, Body::Lets(lets, _) if !lets.is_empty());

    let body = lower_top_body(
        &f.body,
        f.name.span(),
        &f.lifetimes,
        &top_amb,
        &f.ret,
        &where_preds,
        &mut ctx,
    )?;
    let holes = ctx.take_holes();

    Ok(CascadeSpec {
        attrs: f.attrs.clone(),
        name: f.name.clone(),
        span: f.name.span(),
        nesting,
        uses: f.uses.clone(),
        telescope,
        where_preds,
        ret,
        is_block_body,
        body,
        child_mods: ctx.child_mods,
        holes,
    })
}

/// Lower the top-level body of a `zfn` into `CascadeBody::Match` (for a
/// top-level parameter `match`) or `CascadeBody::Direct`.
#[allow(clippy::too_many_arguments)]
fn lower_top_body(
    b: &Body,
    fn_span: Span,
    lifetimes: &[LifetimeParam],
    top_amb: &[Amb],
    raw_ret: &TokenStream,
    user_where: &[TokenStream],
    ctx: &mut LowerCtx<'_>,
) -> Result<CascadeBody, Error> {
    if let Body::Match(m) = b {
        let is_param =
            single_ident(&m.scrut).and_then(|id| top_amb.iter().position(|a| a.name == id));
        if let Some(scrut_pos) = is_param {
            let amb_pairs = Amb::as_pairs(top_amb);
            let use_pi_motive = if let Ok(resolved) = crate::analyze::resolve_scrut(m, &amb_pairs) {
                !matches!(ctx.self_call.ret.kind, crate::ir::RetKind::Type)
                    && !m.arms.iter().any(|a| matches!(a.body, Body::Impossible(_)))
                    && crate::analyze::recursion::classify_top_match(
                        m,
                        &resolved.parsed,
                        &ctx.self_call,
                        scrut_pos,
                    ) == crate::analyze::recursion::RecStrategy::PiMotive
            } else {
                false
            };
            if use_pi_motive {
                let pi_mod =
                    pi_motive::lower_pi_motive_match(m, lifetimes, top_amb, raw_ret, ctx)?;
                return Ok(CascadeBody::PiMatch {
                    span: m.span,
                    pi_mod: Box::new(pi_mod),
                });
            }
            let (match_mod, delegation) = match_::lower_top_match(
                m,
                lifetimes,
                top_amb,
                raw_ret,
                user_where,
                ctx,
            )?;
            return Ok(CascadeBody::Match {
                span: m.span,
                scrut_expr: delegation.scrut_expr,
                dom_path: delegation.dom_path,
                dom_elim: delegation.dom_elim,
                dom_params: delegation.dom_params,
                scrut_indices: delegation.scrut_indices,
                matcher_args: delegation.matcher_args,
                kind: match_mod.kind,
                obligs: delegation.obligs,
                match_mod: Box::new(match_mod),
            });
        }
    }

    let lowered = body::lower_body(b, lifetimes, top_amb, raw_ret, ctx)?;
    Ok(CascadeBody::Direct {
        span: body_span(b, fn_span),
        expr: lowered.expr,
        cancalls: lowered.cancalls,
        obligs: dedup_obligs(lowered.obligs),
    })
}
