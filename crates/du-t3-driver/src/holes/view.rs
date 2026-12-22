//! Pure projection from deep-embedded `'tcx` [`HoleInfo`] into serializable
//! surface [`HoleInfoView`] for diagnostics, `WorkspaceService`, MCP, and LSP.

use rustc_middle::ty::{self, GenericArgKind, TyCtxt};

use crate::compat;
use crate::diag::{self, GoalView, HoleContextEntry, HoleInfoView, HoleSiteView, SuggestionsView};
use crate::pretty;
use crate::program::Program;

use super::{
    DirectObligation, HoleBinding, HoleGoal, HoleInfo, HoleSite, HoleSuggestions,
    IndirectObligation, suggest,
};

impl<'tcx> HoleInfo<'tcx> {
    /// Translate this deep-embedded `'tcx` hole record into its serializable
    /// surface [`HoleInfoView`].
    pub fn to_view(&self, tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> HoleInfoView {
        let owner = compat::clean_def_path(tcx, prog.zfn_display_def_id(self.owner_fn));
        let span = diag::span_info(tcx.sess.source_map(), self.span);
        let site = self.site.as_ref().map(|s| render_site(tcx, prog, s));
        let context = self
            .context
            .iter()
            .map(|b| render_binding(tcx, prog, b))
            .collect();
        let goal = render_goal(tcx, prog, &self.goal);
        let suggestions = render_suggestions(tcx, prog, &self.suggestions);
        HoleInfoView {
            name: self.name.as_str().to_string(),
            owner,
            span,
            site,
            context,
            goal,
            suggestions,
        }
    }
}

/// Render a [`HoleSite`] into [`HoleSiteView`].
fn render_site<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    site: &HoleSite<'tcx>,
) -> HoleSiteView {
    let (kind, expr) = match site {
        HoleSite::ZfnBody { enclosing_expr, .. } => ("zfn_body", *enclosing_expr),
        HoleSite::MatchArm { enclosing_expr, .. } => ("match_arm", *enclosing_expr),
        HoleSite::MatchScrutinee { enclosing_expr, .. } => ("match_scrutinee", *enclosing_expr),
        HoleSite::LetRhs { enclosing_expr, .. } => ("let_rhs", *enclosing_expr),
        HoleSite::BlockTail { enclosing_expr, .. } => ("block_tail", *enclosing_expr),
        HoleSite::StructField { enclosing_expr, .. } => ("struct_field", *enclosing_expr),
        HoleSite::StructTypeArg { enclosing_expr, .. } => ("struct_type_arg", *enclosing_expr),
    };
    HoleSiteView {
        kind: kind.to_string(),
        enclosing_expr: pretty::pretty_ty(tcx, prog, expr),
    }
}

/// Render a [`HoleBinding`] into [`HoleContextEntry`], formatting lifetimes
/// with a leading `'` and `__Self` as `Self`.
fn render_binding<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    binding: &HoleBinding<'tcx>,
) -> HoleContextEntry {
    match binding {
        HoleBinding::Lifetime { name, outlives, .. } => {
            let raw = name.as_str();
            let display = if raw.starts_with('\'') {
                raw.to_string()
            } else {
                format!("'{raw}")
            };
            let bounds = outlives.iter().map(|r| r.to_string()).collect();
            HoleContextEntry {
                name: display,
                bounds,
                zenum_domain: None,
            }
        }
        HoleBinding::Type { name, bounds, .. } => {
            let display = if name.as_str() == "__Self" {
                "Self".to_string()
            } else {
                name.as_str().to_string()
            };
            let zenum_domain = bounds.iter().find_map(|ob| match ob {
                DirectObligation::Trait {
                    domain: Some(crate::program::DomainId::Zenum(zid)),
                    ..
                } => Some(pretty::clean_def_path(tcx, zid.0)),
                _ => None,
            });
            let rendered = bounds
                .iter()
                .map(|ob| render_direct_obligation(tcx, prog, ob))
                .collect();
            HoleContextEntry {
                name: display,
                bounds: rendered,
                zenum_domain,
            }
        }
        HoleBinding::Const { name, ty, .. } => HoleContextEntry {
            name: name.as_str().to_string(),
            bounds: vec![pretty::pretty_ty(tcx, prog, *ty)],
            zenum_domain: None,
        },
    }
}

/// Render a [`DirectObligation`] in clean DTT syntax (e.g. `TNat::Value` or
/// `TVec::Value<T, N = M>`).
pub(crate) fn render_direct_obligation<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ob: &DirectObligation<'tcx>,
) -> String {
    match ob {
        DirectObligation::Trait {
            trait_ref,
            assoc_eqs,
            ..
        } => {
            let path = pretty::clean_def_path(tcx, trait_ref.def_id);
            let mut rendered_args: Vec<String> = Vec::new();
            for arg in trait_ref.args.iter().skip(1) {
                match arg.kind() {
                    GenericArgKind::Lifetime(lt) => {
                        if !lt.is_erased() {
                            rendered_args.push(lt.to_string());
                        }
                    }
                    GenericArgKind::Type(t) => rendered_args.push(pretty::pretty_ty(tcx, prog, t)),
                    GenericArgKind::Const(c) => rendered_args.push(c.to_string()),
                }
            }
            for &(_, idx_name, val_ty, _) in assoc_eqs {
                rendered_args.push(format!(
                    "{} = {}",
                    idx_name,
                    pretty::pretty_ty(tcx, prog, val_ty)
                ));
            }
            if rendered_args.is_empty() {
                path
            } else {
                format!("{path}<{}>", rendered_args.join(", "))
            }
        }
        DirectObligation::Outlives(region) => region.to_string(),
    }
}

/// Render an [`IndirectObligation`] in clean DTT syntax
/// (e.g. `du_t3::std::TNat::Add<?add_arg, MPrev>: NormalForm`).
pub(crate) fn render_indirect_obligation<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ob: &IndirectObligation<'tcx>,
) -> String {
    match ob {
        IndirectObligation::Call { call_ty, .. } => {
            format!("{}: NormalForm", pretty::pretty_ty(tcx, prog, *call_ty))
        }
        IndirectObligation::DefEq { lhs, rhs } => {
            format!(
                "{}: IsDefEq<{}>",
                pretty::pretty_ty(tcx, prog, *lhs),
                pretty::pretty_ty(tcx, prog, *rhs)
            )
        }
        IndirectObligation::Clause(clause) => render_clause(tcx, prog, *clause),
    }
}

/// Render an arbitrary residual `ty::Clause` structurally.
fn render_clause<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    clause: ty::Clause<'tcx>,
) -> String {
    match clause.kind().skip_binder() {
        ty::ClauseKind::Trait(tp) => format!(
            "{}: {}",
            pretty::pretty_ty(tcx, prog, tp.self_ty()),
            pretty::pretty_trait_ref(tcx, prog, tp.trait_ref)
        ),
        ty::ClauseKind::Projection(pp) => {
            let lhs = match pp.projection_term.kind {
                ty::AliasTermKind::ProjectionTy { def_id }
                | ty::AliasTermKind::ProjectionConst { def_id } => format!(
                    "<{} as {}>::{}",
                    pretty::pretty_ty(tcx, prog, pp.projection_term.self_ty()),
                    pretty::clean_def_path(tcx, tcx.parent(def_id)),
                    tcx.item_name(def_id)
                ),
                ty::AliasTermKind::InherentTy { def_id }
                | ty::AliasTermKind::InherentConst { def_id }
                | ty::AliasTermKind::FreeTy { def_id }
                | ty::AliasTermKind::FreeConst { def_id }
                | ty::AliasTermKind::OpaqueTy { def_id }
                | ty::AliasTermKind::AnonConst { def_id } => {
                    pretty::clean_def_path(tcx, def_id)
                }
            };
            let rhs = pp
                .term
                .as_type()
                .map(|t| pretty::pretty_ty(tcx, prog, t))
                .unwrap_or_else(|| pp.term.to_string());
            format!("{lhs} = {rhs}")
        }
        ty::ClauseKind::TypeOutlives(to) => {
            format!("{}: {}", pretty::pretty_ty(tcx, prog, to.0), to.1)
        }
        ty::ClauseKind::RegionOutlives(ro) => format!("{}: {}", ro.0, ro.1),
        ty::ClauseKind::ConstArgHasType(c, ty) => {
            format!("{c}: {}", pretty::pretty_ty(tcx, prog, ty))
        }
        other => format!("{other:?}"),
    }
}

/// Render [`HoleGoal`] into [`GoalView`].
fn render_goal<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    goal: &HoleGoal<'tcx>,
) -> GoalView {
    let mut direct = Vec::new();
    for ob in &goal.direct {
        let s = render_direct_obligation(tcx, prog, ob);
        if !direct.contains(&s) {
            direct.push(s);
        }
    }
    let mut indirect = Vec::new();
    for ob in &goal.indirect {
        let s = render_indirect_obligation(tcx, prog, ob);
        if !indirect.contains(&s) {
            indirect.push(s);
        }
    }
    GoalView { direct, indirect }
}

/// Render [`HoleSuggestions`] into [`SuggestionsView`].
fn render_suggestions<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    sugg: &HoleSuggestions<'tcx>,
) -> SuggestionsView {
    let in_scope = sugg
        .in_scope
        .iter()
        .map(|(name, _)| {
            if name.as_str() == "__Self" {
                "Self".to_string()
            } else {
                name.as_str().to_string()
            }
        })
        .collect();

    let mut constructors = Vec::new();
    for &(zid, idx) in &sugg.ctors {
        if let Some(tpl) = suggest::ctor_template(tcx, prog, zid, idx) {
            if !constructors.contains(&tpl) {
                constructors.push(tpl);
            }
        }
    }
    for &sid in &sugg.zstructs {
        if let Some(zs) = prog.zstructs.get(&sid) {
            let path = compat::clean_def_path(tcx, sid.0);
            let fields: Vec<String> = zs
                .items
                .iter()
                .filter(|i| matches!(i.kind, ty::AssocKind::Type { .. }))
                .map(|i| format!("type {} = ?{};", i.name, i.name.as_str().to_ascii_lowercase()))
                .collect();
            let tpl = if fields.is_empty() {
                format!("{path} {{}}")
            } else {
                format!("{path} {{ {} }}", fields.join(" "))
            };
            if !constructors.contains(&tpl) {
                constructors.push(tpl);
            }
        }
    }
    for &aid in &sugg.attachments {
        if let Some(att) = prog.attachments.get(&aid) {
            let name = match att.target {
                crate::program::ZfnTarget::Standalone(zid) => {
                    compat::clean_def_path(tcx, prog.zfn_display_def_id(zid))
                }
                crate::program::ZfnTarget::NamedHandle(did) => compat::clean_def_path(tcx, did),
            };
            if !constructors.contains(&name) {
                constructors.push(name);
            }
        }
    }

    let mut functions = Vec::new();
    for &zid in &sugg.functions {
        if let Some(tpl) = suggest::fn_template(tcx, prog, zid) {
            if !functions.contains(&tpl) {
                functions.push(tpl);
            }
        }
    }

    SuggestionsView {
        in_scope,
        constructors,
        functions,
    }
}
