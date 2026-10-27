//! PHASE 2 (the zfn slice, T6) — the match lowering: the construction site
//! of the zfn plan (full_project §`dtt-macros`: analyze decides EVERYTHING;
//! emit is a pure printer).
//!
//! The rulings encoded (tasks/T6 + FINDINGS §7e/§8/§9):
//!   - the surface restates the FULL telescope inline (the local-macro
//!     ruling) and references the decl by name → path only; the telescope
//!     classification is the decl zfn slice's coord-scheme rule
//!     (`Universe`/`Type<W>` binders are COORDINATES; `D::AsTrait<..>`/
//!     `TypeCheck<..>` binders are the `Domain` record's term args) —
//!     `telescope::classify_pi_telescope`;
//!   - **captures**: the telescope names minus the scrutinee, in telescope
//!     order — the motive's `Capture` shape (the FIXED coords plus the
//!     non-matched term args; the scrutinee is bound by the match and
//!     never enters a capture, p16:440);
//!   - the scrutinee must be a TERM arg carrying a `D::AsTrait` membership
//!     (the match eliminates on a domain member) with a COORDINATED
//!     spelling — the domain's leading coord (the AsTrait `U`) is the
//!     level the arms' kernel hooks carry (a fixed-level scrutinee domain
//!     is a future slice);
//!   - **IH detection** (dtt_design law 5): any arm-RHS application of the
//!     zfn's own `{Name}::Apply<..>` is the recursive call; its record args
//!     fill the `InputRec` application and its fiber lowers to the DOUBLE
//!     PROJECTION over it (p16:414-416). **Classification**: *direct-form*
//!     (every record arg a bare in-scope binding/capture ident — the call
//!     shares the per-binding absorber clause's own coordinates; Concat's
//!     call) vs *modified-args* (any arg synthesized — the call mints a
//!     per-call-site clause keyed by its actual coordinates);
//!   - **the recursion clauses** (the p07/p08 absorbers, p16:412/433): one
//!     per distinct call coordinates, assumed at the arm's decl-family impl
//!     AND — the p16 CASCADE BOUND — the arm's ctor-keyed TMD impl (the
//!     TypeInd ATB bound check needs the family impl, whose clauses are
//!     assumed abstract; rustc suggests exactly the clause — see
//!     tmp/probe-16/err-pos-pass1-specform.txt);
//!   - `IH_{Binding}` (law 5, `convention::minted::ih`): one GAT param per
//!     RECURSIVE pattern binding (bound in the scrutinee's domain) on the
//!     scrutinee motive's ctor GAT — the CapMotive's param list mirrors the
//!     domain's motive machinery (T4's zenum emission);
//!   - nested matches and the non-match tactics are FUTURE tasks — the arm
//!     RHS must be an expr, and the top-level body must be a match; both
//!     are rejected with clean spanned errors (the T2 hand-forward: a
//!     top-level expr body is never silently accepted).

use proc_macro2::{Ident, Span};

use crate::analyze::telescope::{check_pi_fixed, classify_pi_telescope, pi_bound_domain};
use crate::convention;
use crate::diagnostics::{Error, ErrorKind};
use crate::plan::zfn::{
    ZfnArm, ZfnBinding, ZfnClause, ZfnField, ZfnIh, ZfnPlan, ZfnRhs, ZfnScrutinee,
};
use crate::plan::zstruct::{SiteArg, SiteBound, SiteExpr};
use crate::syntax::expr::{AsArg, Expr};
use crate::syntax::telescope::{Bound, BoundRhs, PatBinding};
use crate::syntax::zenum::CtorArg;
use crate::syntax::zfn::{Arm, Match, ZfnBody, ZfnDef};

/// A spanned analysis error — an emission-law violation.
fn analyze_err(msg: impl Into<String>, span: Span) -> Error {
    Error {
        inner: ErrorKind::Analyze { msg: msg.into() },
        span,
    }
}

/// A `dtt::{name}` path segment pair (the kernel traits the zfn sites spell
/// unqualified, via the module's `use dtt::{..}`).
fn kernel_path(name: &str, span: Span) -> Vec<Ident> {
    vec![
        convention::ident(convention::kernel::CRATE, span),
        convention::ident(name, span),
    ]
}

// ── the in-scope name table ──

/// The in-scope names at a resolution site (the telescope names minus the
/// scrutinee, plus the arm's fresh bindings). Every in-scope name prints
/// PLAINLY at the zfn sites (they are param sites).
#[derive(Debug, Clone)]
struct Scope {
    names: Vec<String>,
}

impl Scope {
    fn contains(&self, id: &Ident) -> bool {
        self.names.contains(&id.to_string())
    }

    fn list(&self) -> String {
        self.names.join(", ")
    }
}

/// Resolve one surface expr as a `SiteExpr` (the binding-bound argument
/// form): an in-scope name prints as a bare path; a qualified path passes
/// verbatim (the emission imports the domains); `Self::` mentions are
/// rejected (the zfn surface has no interface).
fn resolve_site(e: &Expr, scope: &Scope) -> Result<SiteExpr, Error> {
    let span = e.span();
    match e {
        Expr::Ident(id) => {
            if scope.contains(id) {
                Ok(SiteExpr::Path {
                    segments: vec![id.clone()],
                    args: Vec::new(),
                    span: id.span(),
                })
            } else {
                Err(analyze_err(
                    format!(
                        "`{id}` is not in scope here — the in-scope names are: {} (the coords \
                         + the captures + the arm's bindings; the scrutinee is bound by the \
                         match)",
                        scope.list()
                    ),
                    id.span(),
                ))
            }
        }
        Expr::SelfPath { span, .. } => Err(analyze_err(
            "`Self::` mentions are the zstruct/Pi interface form; a zfn body names its \
             telescope coordinates, its captures, and its pattern bindings directly",
            *span,
        )),
        Expr::Qualified { path, args, .. } | Expr::Apply { path, args, .. } => {
            Ok(SiteExpr::Path {
                segments: path.segments.clone(),
                args: args
                    .iter()
                    .map(|a| resolve_site(a, scope))
                    .collect::<Result<Vec<_>, _>>()?,
                span,
            })
        }
    }
}

/// A bare-path `ZfnRhs` — the plain spelling of an in-scope name.
fn plain_rhs(id: &Ident) -> ZfnRhs {
    ZfnRhs::Path {
        segments: vec![id.clone()],
        args: Vec::new(),
        span: id.span(),
    }
}

/// Lower a `SiteExpr` to its `ZfnRhs` printing (the plain-path tree).
fn site_to_rhs(s: SiteExpr) -> ZfnRhs {
    match s {
        SiteExpr::Path { segments, args, span } => ZfnRhs::Path {
            segments,
            args: args.into_iter().map(site_to_rhs).collect(),
            span,
        },
        // the interface/projection spellings never occur at the zfn sites
        // (resolve_site rejects their surface forms); the shapes keep their
        // plain printings for completeness.
        SiteExpr::SelfMention { member, span } => ZfnRhs::Path {
            segments: vec![convention::ident("Self", span), member],
            args: Vec::new(),
            span,
        },
        SiteExpr::InterfaceProj { member, span } => ZfnRhs::Path {
            segments: vec![convention::ident(convention::minted::IFACE_PARAM, span), member],
            args: Vec::new(),
            span,
        },
        SiteExpr::AsTraitProj { member, via_super, span } => {
            let head = if via_super {
                convention::ident(convention::user::SUPER, span)
            } else {
                convention::ident(convention::minted::PROJ_PARAM, span)
            };
            ZfnRhs::Path {
                segments: vec![head, member],
                args: Vec::new(),
                span,
            }
        }
        // the zfn analysis never mints the trait projection (resolve_site
        // only produces plain paths; the form is the statement desugar's
        // coordinate spelling, T7's) — an internal invariant, kept loud.
        SiteExpr::TraitProj { .. } => {
            unreachable!("the zfn analysis never mints trait projections")
        }
    }
}

/// The zfn analysis: the restated telescope (the shared classification,
/// re-spelled for the zfn sites), the scrutinee, the arms (bindings + RHS +
/// clauses) — the plan that decides the entire probe-16 Concat emission.
pub fn plan_zfn(def: &ZfnDef) -> Result<ZfnPlan, Error> {
    // ── the body: a match, top-level (nested matches + tactics are future). ──
    let m: &Match = match &def.body {
        ZfnBody::Match(m) => m,
        ZfnBody::Expr(e) => {
            return Err(analyze_err(
                "the zfn body must be a `match {var} as {Domain}::AsTrait<{coords}> { .. }` — \
                 a bare expr body is a future slice (the T2 hand-forward: never silently \
                 accepted)",
                e.span(),
            ));
        }
        ZfnBody::Tactic(t) => {
            return Err(analyze_err(
                "the tactic bodies (`Eq::congr!` — the Eq-point delegation regime) are a \
                 future slice; T6 lowers the match (the induction regime) only",
                t.span,
            ));
        }
    };

    // ── the restated telescope: the shared coord-scheme classification. ──
    let tel = classify_pi_telescope(&def.restated_telescope)?;
    let coords = tel.coords;
    let coord_names: Vec<String> = coords.iter().map(|c| c.name.to_string()).collect();

    // ── the scrutinee: a term arg carrying a `D::AsTrait` membership. ──
    let scrutinee_name = m.scrutinee.to_string();
    let scrutinee_bound = tel
        .fields
        .iter()
        .find(|f| f.name.to_string() == scrutinee_name)
        .map(|f| f.bound.clone())
        .ok_or_else(|| {
            analyze_err(
                format!(
                    "the scrutinee `{scrutinee_name}` is not a term argument of the restated \
                     telescope — the match eliminates on a `{{Domain}}::AsTrait<..>` field"
                ),
                m.scrutinee.span(),
            )
        })?;
    let scrutinee_domain = pi_bound_domain(&scrutinee_bound)
        .ok_or_else(|| {
            analyze_err(
                format!(
                    "the scrutinee `{scrutinee_name}` must carry a `{{Domain}}::AsTrait<..>` \
                     membership (the match eliminates on a domain member), not a `TypeCheck` \
                     judgement"
                ),
                m.scrutinee.span(),
            )
        })?
        .clone();
    if m.scrutinee_ty.domain.to_string() != scrutinee_domain.to_string() {
        return Err(analyze_err(
            format!(
                "the match's scrutinee spelling `{}::AsTrait<..>` does not match the \
                 scrutinee's telescope bound `{}::AsTrait<..>`",
                m.scrutinee_ty.domain, scrutinee_domain
            ),
            m.scrutinee_ty.span,
        ));
    }

    // ── the fields, re-spelled for the zfn sites (2-segment membership
    //    bounds — the emission imports the domains). ──
    let telescope_names: Vec<String> = coord_names
        .iter()
        .cloned()
        .chain(tel.fields.iter().map(|f| f.name.to_string()))
        .collect();
    let base_scope = Scope {
        names: telescope_names,
    };
    let mut fields: Vec<ZfnField> = Vec::new();
    for b in &def.restated_telescope.bounds {
        if matches!(b.rhs, BoundRhs::Universe { .. } | BoundRhs::Type(_)) {
            continue; // a coordinate (classified already)
        }
        fields.push(ZfnField {
            name: b.ident.clone(),
            span: b.span,
            bound: field_bound(b, &base_scope)?,
            scrutinee: b.ident.to_string() == scrutinee_name,
        });
    }

    // ── the scrutinee's coord VALUES (a coordinated spelling carries the
    //    domain's leading coord — the level the arms' kernel hooks carry). ──
    if m.scrutinee_ty.args.is_empty() {
        return Err(analyze_err(
            format!(
                "the scrutinee's spelling `{}::AsTrait<..>` carries no coordinates — a \
                 fixed-level scrutinee domain is a future slice (the arms' kernel hooks \
                 carry the domain's level, which T6 derives from the leading coord)",
                m.scrutinee_ty.domain
            ),
            m.scrutinee_ty.span,
        ));
    }
    let mut coord_values: Vec<ZfnRhs> = Vec::new();
    for a in &m.scrutinee_ty.args {
        let e = match a {
            AsArg::Expr(e) => e,
            AsArg::Coord(c) => &c.expr,
        };
        coord_values.push(site_to_rhs(resolve_site(e, &base_scope)?));
    }

    // ── the arms. ──
    let arm_base = Scope {
        names: coord_names
            .iter()
            .cloned()
            .chain(
                fields
                    .iter()
                    .filter(|f| !f.scrutinee)
                    .map(|f| f.name.to_string()),
            )
            .collect(),
    };
    let mut arms: Vec<ZfnArm> = Vec::new();
    let mut seen_ctors: Vec<String> = Vec::new();
    for arm in &m.arms {
        let arm_plan = plan_arm(def, arm, &coord_names, &coord_values, &scrutinee_domain, &arm_base)?;
        if seen_ctors.contains(&arm_plan.ctor.to_string()) {
            return Err(analyze_err(
                format!(
                    "duplicate arm at the ctor `{}` — two arms at one ctor point are E0119 \
                     downstream (the emitted ctor-keyed TMD impls would conflict)",
                    arm_plan.ctor
                ),
                arm_plan.span,
            ));
        }
        seen_ctors.push(arm_plan.ctor.to_string());
        arms.push(arm_plan);
    }

    // ── the emission's domain imports: the scrutinee's domain, the decl,
    //    and every other domain a bound or the RHS mentions (deduped). ──
    let mut import_domains: Vec<Ident> = vec![scrutinee_domain.clone(), def.decl.clone()];
    for f in &fields {
        collect_bound_domains(&f.bound, &mut import_domains);
    }
    for v in &coord_values {
        collect_rhs_domains(v, &mut import_domains);
    }
    for arm in &arms {
        for b in &arm.bindings {
            collect_bound_domains(&b.bound, &mut import_domains);
        }
        collect_rhs_domains(&arm.rhs, &mut import_domains);
    }
    let mut imports: Vec<Ident> = Vec::new();
    for d in import_domains {
        if !imports.iter().any(|i| i.to_string() == d.to_string()) {
            imports.push(d);
        }
    }

    Ok(ZfnPlan {
        name: def.name.clone(),
        decl: def.decl.clone(),
        span: def.span,
        coords,
        fields,
        imports,
        scrutinee: ZfnScrutinee {
            field: m.scrutinee.clone(),
            domain: scrutinee_domain,
            coord_values,
            span: m.span,
        },
        arms,
    })
}

// ── the fields ──

/// One term-arg bound, re-spelled for the zfn sites: a `D::AsTrait<..>`
/// membership prints 2-segment (`{D}::AsTrait<..>` — the emission imports
/// the domain) with its args as plain in-scope paths; a `TypeCheck<..>`
/// judgement goes through `dtt::TypeCheck` (unqualified at the sites).
fn field_bound(b: &Bound, scope: &Scope) -> Result<SiteBound, Error> {
    let span = b.span;
    match &b.rhs {
        BoundRhs::AsTrait(r) => as_trait_bound(r, scope),
        BoundRhs::TypeCheck(ty) => Ok(SiteBound {
            chain: vec![kernel_path(convention::kernel::TYPE_CHECK, span)],
            args: vec![SiteArg::Pos(resolve_site(ty, scope)?)],
            span,
        }),
        _ => Err(analyze_err(
            "the term args of a zfn telescope are `D::AsTrait<..>` memberships or \
             `TypeCheck<..>` judgements",
            span,
        )),
    }
}

/// `{D}::AsTrait<{args}>` — the 2-segment membership bound at the zfn sites
/// (the emission imports `crate::{D}`).
fn as_trait_bound(r: &crate::syntax::expr::AsTraitRef, scope: &Scope) -> Result<SiteBound, Error> {
    let span = r.span;
    let args = r
        .args
        .iter()
        .map(|a| match a {
            AsArg::Expr(e) => Ok(SiteArg::Pos(resolve_site(e, scope)?)),
            AsArg::Coord(c) => Ok(SiteArg::Named {
                name: c.ident.clone(),
                expr: resolve_site(&c.expr, scope)?,
            }),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SiteBound {
        chain: vec![vec![
            r.domain.clone(),
            convention::ident(convention::traits::AS_TRAIT, span),
        ]],
        args,
        span,
    })
}

// ── the arms ──

/// The per-arm resolution context: the scope (the telescope names minus the
/// scrutinee + the arm's bindings), the direct-form classification tables,
/// and the clause accumulator (the absorbers).
struct ArmCtx {
    scope: Scope,
    /// The zfn's own name (the recursive-call detection key).
    own: String,
    /// The arm's fresh binding names (the direct-form test — a binding arg).
    bindings: Vec<String>,
    /// The capture names (the direct-form test — a capture arg).
    captures: Vec<String>,
    /// The coordinate names (the long-form call's coord prefix).
    coord_names: Vec<String>,
    /// The telescope's field count (the call's record-arg arity).
    n_fields: usize,
    /// The recursion clauses, deduped by their canonical key.
    clauses: Vec<ZfnClause>,
}

/// One arm → the plan arm: the ctor-keyed handler's bindings, the resolved
/// RHS (the `type Out` value), and the recursion clauses.
fn plan_arm(
    def: &ZfnDef,
    arm: &Arm,
    coord_names: &[String],
    coord_values: &[ZfnRhs],
    scrutinee_domain: &Ident,
    base: &Scope,
) -> Result<ZfnArm, Error> {
    // the pattern's domain prefix (optional at the surface) must name the
    // scrutinee's domain.
    if let Some(d) = &arm.pattern.domain {
        if d.to_string() != scrutinee_domain.to_string() {
            return Err(analyze_err(
                format!(
                    "the arm's pattern domain `{d}` does not match the scrutinee's domain \
                     `{scrutinee_domain}`"
                ),
                d.span(),
            ));
        }
    }

    // ── the pattern args: a prefix of coordinate re-instantiations (each
    //    must equal the scrutinee's corresponding coord VALUE — the ctor
    //    point inherits the scrutinee's coords), then the fresh bindings. ──
    let mut bindings: Vec<ZfnBinding> = Vec::new();
    let mut scope = base.clone();
    let mut seen_coords = 0usize;
    for a in &arm.pattern.args {
        match a {
            CtorArg::Expr(e) => {
                let Expr::Ident(id) = e else {
                    return Err(analyze_err(
                        "a ctor-pattern arg re-instantiates a coordinate (a bare name) or \
                         binds a fresh pattern (`Name: Bound`)",
                        e.span(),
                    ));
                };
                if seen_coords == coord_values.len() {
                    return Err(analyze_err(
                        format!(
                            "ctor `{}` re-instantiates more coordinates than the scrutinee's \
                             spelling carries ({}) — the fresh bindings come after them",
                            arm.pattern.name,
                            coord_values.len()
                        ),
                        id.span(),
                    ));
                }
                let expected = coord_values[seen_coords]
                    .plain_ident()
                    .map(|i| i.to_string())
                    .unwrap_or_else(|| coord_values[seen_coords].key());
                if id.to_string() != expected {
                    return Err(analyze_err(
                        format!(
                            "ctor `{}` must re-instantiate the scrutinee's coordinates in \
                             order — position {} is `{expected}`, not `{}`",
                            arm.pattern.name,
                            seen_coords + 1,
                            id
                        ),
                        id.span(),
                    ));
                }
                seen_coords += 1;
            }
            CtorArg::Binding(b) => {
                // name hygiene: no fixed-name collisions, no telescope
                // shadowing, pairwise distinct in the arm.
                check_pi_fixed(&b.ident)?;
                if scope.contains(&b.ident) {
                    return Err(analyze_err(
                        format!(
                            "the pattern binding `{}` shadows a telescope name — a fresh \
                             binding needs a distinct name",
                            b.ident
                        ),
                        b.span,
                    ));
                }
                let (bound, recursive) = binding_bound(b, scrutinee_domain, &scope)?;
                bindings.push(ZfnBinding {
                    name: b.ident.clone(),
                    span: b.span,
                    bound,
                    recursive,
                });
                scope.names.push(b.ident.to_string());
            }
        }
    }

    // ── the RHS: an expr (nested matches + tactics are future slices). ──
    let rhs_expr = match &arm.rhs {
        ZfnBody::Expr(e) => e,
        ZfnBody::Match(inner) => {
            return Err(analyze_err(
                "nested matches are a future slice (the `match_{Var}` module tree — fresh \
                 captures per match); T6 lowers the single top-level match only",
                inner.span,
            ));
        }
        ZfnBody::Tactic(t) => {
            return Err(analyze_err(
                "the tactic arm RHS (`Eq::congr!` — the Eq-point delegation regime) is a \
                 future slice; T6 arms are exprs (the induction regime)",
                t.span,
            ));
        }
    };

    // ── the RHS resolution: the IH detection + the clause minting. ──
    let n_fields = def
        .restated_telescope
        .bounds
        .iter()
        .filter(|b| matches!(b.rhs, BoundRhs::AsTrait(_) | BoundRhs::TypeCheck(_)))
        .count();
    let mut ctx = ArmCtx {
        scope,
        own: def.name.to_string(),
        bindings: bindings.iter().map(|b| b.name.to_string()).collect(),
        captures: base
            .names
            .iter()
            .filter(|n| !coord_names.contains(n))
            .cloned()
            .collect(),
        coord_names: coord_names.to_vec(),
        n_fields,
        clauses: Vec::new(),
    };
    let rhs = ctx.resolve(rhs_expr)?;

    Ok(ZfnArm {
        ctor: arm.pattern.name.clone(),
        span: arm.span,
        bindings,
        rhs,
        clauses: ctx.clauses,
    })
}

/// One pattern binding's bound, with the recursion flag (a binding in the
/// scrutinee's own domain is a recursive occurrence — it mints an
/// `IH_{name}` motive GAT param and is carried by the recursion clauses).
fn binding_bound(
    b: &PatBinding,
    scrutinee_domain: &Ident,
    scope: &Scope,
) -> Result<(SiteBound, bool), Error> {
    let span = b.span;
    match &b.rhs {
        BoundRhs::TypeCheck(ty) => Ok((
            SiteBound {
                chain: vec![kernel_path(convention::kernel::TYPE_CHECK, span)],
                args: vec![SiteArg::Pos(resolve_site(ty, scope)?)],
                span,
            },
            false,
        )),
        BoundRhs::AsTrait(r) => {
            let recursive = r.domain.to_string() == scrutinee_domain.to_string();
            Ok((as_trait_bound(r, scope)?, recursive))
        }
        _ => Err(analyze_err(
            "the ctor-pattern bindings are `TypeCheck<..>` judgements or \
             `{{Domain}}::AsTrait<..>` memberships",
            span,
        )),
    }
}

impl ArmCtx {
    /// Resolve one surface expr at the arm's plain sites: an in-scope name
    /// prints as a bare path; a qualified path passes verbatim (the emission
    /// imports the domains); `{Own}::Apply<..>` is the RECURSIVE CALL (the
    /// IH — law 5); a foreign `Apply` head is a future form.
    fn resolve(&mut self, e: &Expr) -> Result<ZfnRhs, Error> {
        let span = e.span();
        match e {
            Expr::Ident(id) => {
                if self.scope.contains(id) {
                    Ok(plain_rhs(id))
                } else {
                    Err(analyze_err(
                        format!(
                            "`{id}` is not in scope at this arm — the in-scope names are: {} \
                             (the coords + the captures + the arm's bindings; the scrutinee is \
                             bound by the match)",
                            self.scope.list()
                        ),
                        id.span(),
                    ))
                }
            }
            Expr::SelfPath { span, .. } => Err(analyze_err(
                "`Self::` mentions are the zstruct/Pi interface form; a zfn body names its \
                 telescope coordinates, its captures, and its pattern bindings directly",
                *span,
            )),
            Expr::Qualified { path, args, .. } => {
                let args = args
                    .iter()
                    .map(|a| self.resolve(a))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(ZfnRhs::Path {
                    segments: path.segments.clone(),
                    args,
                    span,
                })
            }
            Expr::Apply { path, args, .. } => {
                let head = path.segments.first().map(|s| s.to_string()).unwrap_or_default();
                let tail = path.segments.get(1).map(|s| s.to_string()).unwrap_or_default();
                if head == self.own && tail == convention::minted::APPLY {
                    self.recursive_call(args, span)
                } else {
                    Err(analyze_err(
                        format!(
                            "`{head}::{tail}<..>` — a foreign `Apply` call (another zfn's call \
                             surface) is a future form; T6 lowers only the zfn's own recursive \
                             calls (`{}`::Apply<..>)",
                            self.own
                        ),
                        span,
                    ))
                }
            }
        }
    }

    /// The recursive call — `{Own}::Apply<{args}>`: the args fill the record
    /// (one per telescope field, in field order — or the fully explicit form
    /// prefixed by the coords); the fiber lowers to the double projection
    /// over `InputRec<{args}>`, and the call mints its recursion clause
    /// (deduped — the direct-form calls share the per-binding shape).
    fn recursive_call(&mut self, args: &[Expr], span: Span) -> Result<ZfnRhs, Error> {
        let n_coords = self.coord_names.len();
        let record_args: &[Expr] = if args.len() == self.n_fields {
            args
        } else if args.len() == n_coords + self.n_fields {
            // the fully explicit form: the coord prefix must name the
            // ambient coordinates, in order.
            for (i, a) in args[..n_coords].iter().enumerate() {
                let ok = matches!(a, Expr::Ident(id) if id.to_string() == self.coord_names[i]);
                if !ok {
                    let found = match a {
                        Expr::Ident(id) => id.to_string(),
                        _ => "not a bare name".to_string(),
                    };
                    return Err(analyze_err(
                        format!(
                            "the fully explicit call form prefixes the record args with the \
                             coordinates ({}) — position {} is `{}`, not `{}`",
                            self.coord_names.join(", "),
                            i + 1,
                            self.coord_names[i],
                            found
                        ),
                        a.span(),
                    ));
                }
            }
            &args[n_coords..]
        } else {
            return Err(analyze_err(
                format!(
                    "the recursive call surface takes the record args ({} — one per \
                     telescope field) or the fully explicit form ({} coordinates + {} record \
                     args); found {}",
                    self.n_fields,
                    n_coords,
                    self.n_fields,
                    args.len()
                ),
                span,
            ));
        };

        // resolve (nested calls allowed — each mints its own clause).
        let resolved = record_args
            .iter()
            .map(|a| self.resolve(a))
            .collect::<Result<Vec<_>, _>>()?;

        // the classification: DIRECT-FORM iff every record arg is a bare
        // in-scope BINDING or CAPTURE ident (the per-binding absorber
        // clause's own coordinates); any synthesized arg is MODIFIED-ARGS
        // (the per-call-site clause keyed by the actual coordinates).
        let direct_form = resolved.iter().all(|r| {
            r.plain_ident()
                .map(|id| {
                    let n = id.to_string();
                    self.bindings.contains(&n) || self.captures.contains(&n)
                })
                .unwrap_or(false)
        });

        // the clause (the absorber), deduped by the canonical coordinates.
        let key = resolved.iter().map(|r| r.key()).collect::<Vec<_>>().join(", ");
        if !self.clauses.iter().any(|c| c.key == key) {
            self.clauses.push(ZfnClause {
                args: resolved.clone(),
                key,
                span,
            });
        }

        Ok(ZfnRhs::Ih(Box::new(ZfnIh {
            args: resolved,
            direct_form,
            span,
        })))
    }
}

// ── the domain import collection ──

/// The multi-segment path heads a resolved bound mentions — the domains the
/// emission imports (`use crate::{..}`) for the verbatim spellings. The
/// `dtt::`-headed paths print QUALIFIED (never imported); the chain's
/// kernel heads go through the `use dtt::{..}` scan (emit-side).
fn collect_bound_domains(b: &SiteBound, out: &mut Vec<Ident>) {
    for link in &b.chain {
        if link.len() >= 2 && link[0].to_string() != convention::kernel::CRATE {
            push_domain(&link[0], out);
        }
    }
    for a in &b.args {
        match a {
            SiteArg::Pos(e) => collect_site_domains(e, out),
            SiteArg::Named { expr, .. } => collect_site_domains(expr, out),
        }
    }
}

/// The multi-segment path heads a `SiteExpr` tree mentions.
fn collect_site_domains(e: &SiteExpr, out: &mut Vec<Ident>) {
    match e {
        SiteExpr::Path { segments, args, .. } => {
            if segments.len() >= 2 && segments[0].to_string() != convention::kernel::CRATE {
                push_domain(&segments[0], out);
            }
            for a in args {
                collect_site_domains(a, out);
            }
        }
        _ => {}
    }
}

/// The multi-segment path heads of a resolved RHS tree — the domains the
/// verbatim spellings need imported.
fn collect_rhs_domains(rhs: &ZfnRhs, out: &mut Vec<Ident>) {
    match rhs {
        ZfnRhs::Path { segments, args, .. } => {
            if segments.len() >= 2 && segments[0].to_string() != convention::kernel::CRATE {
                push_domain(&segments[0], out);
            }
            for a in args {
                collect_rhs_domains(a, out);
            }
        }
        ZfnRhs::Ih(ih) => {
            for a in &ih.args {
                collect_rhs_domains(a, out);
            }
        }
    }
}

fn push_domain(head: &Ident, out: &mut Vec<Ident>) {
    let name = head.to_string();
    if !out.iter().any(|d| d.to_string() == name) {
        out.push(head.clone());
    }
}