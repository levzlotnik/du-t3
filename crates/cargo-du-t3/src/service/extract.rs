//! Program summary, hover, inlay-hint, domain-arm, hole, and goal extraction
//! from a collected [`Program`].

use std::collections::BTreeMap;

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt};
use rustc_span::{Span, Symbol};

use crate::checks;
use crate::compat;
use crate::diag::{self, HoleInfoView, SpanInfo};
use crate::pretty;
use crate::program::{DomainRef, HoleId, MatchDef, Program, ZfnBody, ZfnDef, ZfnId};

use super::query::{DomainArms, GoalEntry, HoverEntry, inferred_type_in, same_file};
use super::types::{
    AmbientBinding, CtorSummary, DeclZfnSummary, HoverInfo, InlayHintInfo, ProgramSummary,
    StructItemSummary, ZenumSummary, ZfnSummary, ZstructSummary,
};

/// Render the non-lifetime parameters of `def_id` (excluding `Self`).
pub(crate) fn param_names(tcx: TyCtxt<'_>, def_id: DefId) -> Vec<String> {
    tcx.generics_of(def_id)
        .own_params
        .iter()
        .filter(|param| !matches!(param.kind, ty::GenericParamDefKind::Lifetime))
        .filter(|param| param.name.as_str() != "Self")
        .map(|param| param.name.to_string())
        .collect()
}

/// Render the first declared bound on an associated type, if any.
pub(crate) fn assoc_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    assoc: DefId,
) -> Option<String> {
    let sized_did = tcx.lang_items().sized_trait();
    let bounds = tcx
        .item_bounds(assoc)
        .instantiate_identity()
        .skip_normalization();
    for clause in bounds.iter() {
        let ty::ClauseKind::Trait(predicate) = clause.kind().skip_binder() else {
            continue;
        };
        if Some(predicate.def_id()) == sized_did {
            continue;
        }
        return Some(pretty::pretty_trait_ref(tcx, prog, predicate.trait_ref));
    }
    None
}

/// Render a span through the source map.
pub(crate) fn span_of(tcx: TyCtxt<'_>, span: Span) -> Option<SpanInfo> {
    diag::span_info(tcx.sess.source_map(), span)
}

/// Primary match of a standalone `zfn` (its top-level match when present, else
/// its first direct child match).
fn primary_match<'a, 'tcx>(prog: &'a Program<'tcx>, zfn: &ZfnDef) -> Option<&'a MatchDef<'tcx>> {
    if let ZfnBody::Match { match_id, .. } = zfn.body {
        return prog.matches.get(&match_id);
    }
    zfn.matches
        .first()
        .and_then(|mid| prog.matches.get(mid))
}

/// Recover the declared surface return bound of a `zfn` from its
/// `_ReturnCheck`, `Type` impl, or `InferType` + `Intro` impls.
pub(crate) fn zfn_return_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    zfn: &ZfnDef,
) -> Option<String> {
    if zfn.type_impl.is_some() {
        return Some("Type".to_string());
    }
    if let Some(rc) = zfn.return_check_trait {
        if let Some(ret_assoc) = compat::assoc_items(tcx, rc)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .last()
            .map(|(_, d, _)| d)
        {
            if let Some(b) = assoc_bound(tcx, prog, ret_assoc) {
                return Some(b);
            }
        }
    }
    let infer_impl = zfn.infer_impl?;
    let (_, ret_ty, _) =
        compat::impl_assoc_type_by_def(tcx, infer_impl, prog.kernel.infer_type_assoc)?;
    if let TyKind::Adt(adt, args) = ret_ty.kind() {
        if let Some(&dom_id) = prog.as_type_to_domain.get(&adt.did()) {
            let dom = prog.domain(dom_id)?;
            let dom_path = compat::clean_def_path(tcx, dom_id.def_id());
            let val_arity = tcx
                .generics_of(dom.value_trait())
                .own_params
                .len()
                .saturating_sub(1);
            let mut rendered: Vec<String> = args
                .iter()
                .take(val_arity)
                .filter_map(|a| a.as_type())
                .map(|t| pretty::pretty_ty(tcx, prog, t))
                .collect();
            if let Some(intro_impl) = zfn.intro_impl {
                for item in tcx.associated_items(intro_impl).in_definition_order() {
                    if matches!(item.kind, ty::AssocKind::Type { .. }) {
                        let idx_ty = compat::type_of(tcx, item.def_id);
                        rendered.push(format!(
                            "{} = {}",
                            item.name(),
                            pretty::pretty_ty(tcx, prog, idx_ty)
                        ));
                    }
                }
            }
            return if rendered.is_empty() {
                Some(format!("{dom_path}::Value"))
            } else {
                Some(format!("{dom_path}::Value<{}>", rendered.join(", ")))
            };
        }
    }
    Some(format!("OfType<{}>", pretty::pretty_ty(tcx, prog, ret_ty)))
}

/// Build per-hole specialized `zenum` arm skeletons keyed by hole key then
/// surface binding name, instantiating coordinate parameters from each
/// binding's maximal domain obligation.
pub(crate) fn build_hole_binding_arms<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> BTreeMap<String, BTreeMap<String, Vec<String>>> {
    let mut out = BTreeMap::new();
    for &hid in &prog.local_holes {
        let Some(hole) = prog.holes.get(&hid) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(hole.owner_fn));
        let mut per_binding = BTreeMap::new();
        for binding in &hole.context {
            let crate::holes::HoleBinding::Type { name, .. } = binding else {
                continue;
            };
            if let Some(arms) = crate::holes::specialized_zenum_arms(tcx, prog, binding) {
                per_binding.insert(crate::holes::type_binding_display(*name), arms);
            }
        }
        if !per_binding.is_empty() {
            out.insert(format!("{fn_name}::{}", hole.name.as_str()), per_binding);
        }
    }
    out
}

/// Build the full `ProgramSummary` (including `ZfnSummary::holes` and
/// `ProgramSummary::holes`).
pub(crate) fn build_summary<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_infos: &BTreeMap<HoleId, HoleInfoView>,
    crate_name: &str,
) -> ProgramSummary {
    let mut zenums: Vec<ZenumSummary> = Vec::new();
    let mut zstructs: Vec<ZstructSummary> = Vec::new();
    let mut decl_zfns: Vec<DeclZfnSummary> = Vec::new();

    for z in prog.zenums.values() {
        if prog.is_kernel_meta_domain(z.id.0) {
            continue;
        }
        let name = compat::clean_def_path(tcx, z.id.0);
        let ctors = z
            .ctors
            .iter()
            .map(|ctor| CtorSummary {
                name: ctor.name.to_string(),
                arm_skeleton: checks::ctor_skeleton(tcx, prog, ctor),
            })
            .collect();
        zenums.push(ZenumSummary {
            name,
            params: param_names(tcx, z.value_trait),
            indices: z.indices.iter().map(|s| s.to_string()).collect(),
            ctors,
            span: span_of(tcx, z.span),
        });
    }
    for s in prog.zstructs.values() {
        let name = compat::clean_def_path(tcx, s.id.0);
        let items = s
            .items
            .iter()
            .map(|item| StructItemSummary {
                kind: assoc_kind_name(item.kind),
                name: item.name.to_string(),
                has_default: item.has_default,
            })
            .collect();
        let has_dyn_trait = s.as_dyn_trait.is_some();
        zstructs.push(ZstructSummary {
            name,
            params: param_names(tcx, s.value_trait),
            items,
            has_dyn_trait,
            span: span_of(tcx, s.span),
        });
    }
    for d in prog.decl_zfns.values() {
        if tcx
            .opt_parent(d.id.0)
            .is_some_and(|p| prog.zfns.contains_key(&ZfnId(p)))
        {
            continue;
        }
        let name = compat::clean_def_path(tcx, d.id.0);
        let return_bound = d.return_check.and_then(|rc| {
            compat::assoc_items(tcx, rc)
                .into_iter()
                .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                .last()
                .and_then(|(_, assoc, _)| assoc_bound(tcx, prog, assoc))
        });
        decl_zfns.push(DeclZfnSummary {
            name,
            params: param_names(tcx, d.value_trait),
            return_bound,
            span: span_of(tcx, d.span),
        });
    }
    zenums.sort_by(|a, b| a.name.cmp(&b.name));
    zstructs.sort_by(|a, b| a.name.cmp(&b.name));
    decl_zfns.sort_by(|a, b| a.name.cmp(&b.name));

    let mut crate_holes: BTreeMap<String, HoleInfoView> = BTreeMap::new();
    let mut zfns: Vec<ZfnSummary> = Vec::new();
    for &zid in &prog.local_zfns {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, zfn.display_def_id());
        let mut attached_sigs: Vec<String> = prog
            .attachments_by_zfn
            .get(&zid)
            .into_iter()
            .flatten()
            .filter_map(|aid| prog.attachments.get(aid))
            .map(|a| compat::clean_def_path(tcx, a.sig_id.0))
            .collect();
        attached_sigs.sort();
        attached_sigs.dedup();
        let sig_name = attached_sigs.first().cloned();

        let mut fn_holes: BTreeMap<String, HoleInfoView> = BTreeMap::new();
        for &hid in &zfn.holes {
            if let Some(info) = hole_infos.get(&hid) {
                fn_holes.insert(info.name.clone(), info.clone());
                crate_holes.insert(format!("{fn_name}::{}", info.name), info.clone());
            }
        }

        let pm = primary_match(prog, zfn);
        zfns.push(ZfnSummary {
            name: fn_name,
            kind: "zfn".to_string(),
            sig_name,
            attached_sigs,
            params: zfn
                .app_struct
                .map(|app| param_names(tcx, app))
                .unwrap_or_default(),
            return_bound: zfn_return_bound(tcx, prog, zfn),
            is_matching: pm.is_some(),
            scrut_domain: pm.map(|m| compat::clean_def_path(tcx, m.scrut_dom.def_id())),
            span: span_of(tcx, zfn.span),
            holes: fn_holes,
        });
    }
    zfns.sort_by(|a, b| a.name.cmp(&b.name));

    ProgramSummary {
        crate_name: crate_name.to_string(),
        zenums,
        zstructs,
        decl_zfns,
        zfns,
        holes: crate_holes,
    }
}

/// Render an associated item kind.
pub(crate) fn assoc_kind_name(kind: ty::AssocKind) -> String {
    match kind {
        ty::AssocKind::Type { .. } => "type".to_string(),
        ty::AssocKind::Const { .. } => "const".to_string(),
        ty::AssocKind::Fn { .. } => "fn".to_string(),
    }
}

/// The final segment of a fully qualified path.
fn short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// Render a `Value<...>` type from its non-`Self` parameters and indices.
fn value_type(name: &str, params: &[String], indices: &[String]) -> String {
    let mut args = params.to_vec();
    args.extend(indices.iter().map(|index| format!("{index} = ...")));
    if args.is_empty() {
        format!("{name}::Value")
    } else {
        format!("{name}::Value<{}>", args.join(", "))
    }
}

/// Build hover entries for local `zenum`, `zstruct`, `decl zfn`, `zfn`, and
/// named typed hole (`?name`) definitions.
pub(crate) fn build_definition_hovers<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_infos: &BTreeMap<HoleId, HoleInfoView>,
) -> Vec<HoverEntry> {
    let mut out = Vec::new();
    for z in prog.zenums.values().filter(|z| z.is_local) {
        let Some(span) = span_of(tcx, z.span) else {
            continue;
        };
        let name = compat::clean_def_path(tcx, z.id.0);
        let params = param_names(tcx, z.value_trait);
        let indices: Vec<String> = z.indices.iter().map(|s| s.to_string()).collect();
        let ctors = z
            .ctors
            .iter()
            .map(|ctor| format!("- `{}`", checks::ctor_skeleton(tcx, prog, ctor)))
            .collect::<Vec<_>>()
            .join("\n");
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("zenum {}", short_name(&name)),
                dtt_type: Some(value_type(&name, &params, &indices)),
                normalized: None,
                detail: Some(format!("Constructors:\n{ctors}")),
                span: None,
            },
        ));
    }
    for s in prog.zstructs.values().filter(|s| s.is_local) {
        let Some(span) = span_of(tcx, s.span) else {
            continue;
        };
        let name = compat::clean_def_path(tcx, s.id.0);
        let params = param_names(tcx, s.value_trait);
        let items = s
            .items
            .iter()
            .map(|item| format!("- `{} {}`", assoc_kind_name(item.kind), item.name))
            .collect::<Vec<_>>()
            .join("\n");
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("zstruct {}", short_name(&name)),
                dtt_type: Some(value_type(&name, &params, &[])),
                normalized: None,
                detail: Some(format!("Record items:\n{items}")),
                span: None,
            },
        ));
    }
    for d in prog.decl_zfns.values().filter(|d| d.is_local) {
        if tcx
            .opt_parent(d.id.0)
            .is_some_and(|p| prog.zfns.contains_key(&ZfnId(p)))
        {
            continue;
        }
        let Some(span) = span_of(tcx, d.span) else {
            continue;
        };
        let name = compat::clean_def_path(tcx, d.id.0);
        let params = param_names(tcx, d.value_trait);
        let detail = d.return_check.and_then(|rc| {
            compat::assoc_items(tcx, rc)
                .into_iter()
                .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                .last()
                .and_then(|(_, assoc, _)| assoc_bound(tcx, prog, assoc))
        });
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("decl zfn {}", short_name(&name)),
                dtt_type: Some(value_type(&name, &params, &[])),
                normalized: None,
                detail: detail.map(|bound| format!("Return bound: `{bound}`")),
                span: None,
            },
        ));
    }

    for &zid in &prog.local_zfns {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        let Some(span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let name = compat::clean_def_path(tcx, zfn.display_def_id());
        let params = zfn
            .app_struct
            .map(|app| param_names(tcx, app))
            .unwrap_or_default();
        let return_bound = zfn_return_bound(tcx, prog, zfn);
        let call = if params.is_empty() {
            name.clone()
        } else {
            format!("{name}<{}>", params.join(", "))
        };
        let dtt_type = match &return_bound {
            Some(bound) => format!("{call} -> {bound}"),
            None => call,
        };
        let mut detail = String::new();
        if !params.is_empty() {
            detail.push_str(&format!("Parameters: {}\n", params.join(", ")));
        }
        if let Some(m) = primary_match(prog, zfn) {
            detail.push_str(&format!(
                "Scrutinee domain: `{}`\n",
                compat::clean_def_path(tcx, m.scrut_dom.def_id())
            ));
        }
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("zfn {}", short_name(&name)),
                dtt_type: Some(dtt_type),
                normalized: None,
                detail: (!detail.is_empty()).then(|| detail.trim_end().to_string()),
                span: None,
            },
        ));
    }

    for info in hole_infos.values() {
        let Some(span) = info.span.clone() else {
            continue;
        };
        let expected = (!info.goal.direct.is_empty()).then(|| info.goal.direct.join(" + "));
        let mut detail = format!("Owner: `{}`", info.owner);
        if let Some(site) = &info.site {
            detail.push_str(&format!("\nSite ({}): `{}`", site.kind, site.enclosing_expr));
        }
        if !info.goal.indirect.is_empty() {
            detail.push_str("\n\nAdditional obligations:\n");
            for ind in &info.goal.indirect {
                detail.push_str(&format!("- `{ind}`\n"));
            }
        }
        if !info.context.is_empty() {
            detail.push_str("\n\nIn scope:\n");
            for entry in &info.context {
                if entry.bounds.is_empty() {
                    detail.push_str(&format!("- `{}`\n", entry.name));
                } else {
                    detail.push_str(&format!(
                        "- `{}: {}`\n",
                        entry.name,
                        entry.bounds.join(" + ")
                    ));
                }
            }
        }
        if !info.suggestions.in_scope.is_empty() {
            if !detail.ends_with('\n') {
                detail.push('\n');
            }
            detail.push_str(&format!(
                "\nMatching in scope: {}",
                info.suggestions.in_scope.join(", ")
            ));
        }
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("typed hole ?{}", info.name),
                dtt_type: expected,
                normalized: None,
                detail: Some(detail.trim_end().to_string()),
                span: None,
            },
        ));
    }
    out
}

/// Normalize `ty` in `param_env` and render it, returning `None` on error types.
fn normalized_term<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<String> {
    let normalized = compat::normalize_ty_for_display(tcx, param_env, ty)?;
    if normalized.references_error() {
        None
    } else {
        Some(pretty::pretty_ty(tcx, prog, normalized))
    }
}

/// Build hover entries and inlay hints for `ComputeBlock` `let` bindings,
/// `zfn` clause returns, and matching functions' scrutinee domains.
pub(crate) fn build_inlay_hints<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hovers: &mut Vec<HoverEntry>,
) -> Vec<InlayHintInfo> {
    let mut hints = Vec::new();

    for &bid in &prog.local_blocks {
        let Some(block) = prog.blocks.get(&bid) else {
            continue;
        };
        let Some(local_mod) = bid.0.as_local() else {
            continue;
        };
        let block_impls: Vec<DefId> = compat::local_impls_in_mod(tcx, local_mod)
            .into_iter()
            .filter(|im| tcx.impl_is_of_trait(*im))
            .map(LocalDefId::to_def_id)
            .collect();
        for &let_name in &block.let_names {
            let Some((impl_did, rhs_ty, rhs_span)) = block_impls.iter().find_map(|&im| {
                compat::impl_assoc_type(tcx, im, let_name.as_str())
                    .map(|(_, ty, sp)| (im, ty, sp))
            }) else {
                continue;
            };
            let Some(span) = span_of(tcx, rhs_span) else {
                continue;
            };
            let param_env = compat::param_env(tcx, impl_did);
            let normalized = normalized_term(tcx, prog, param_env, rhs_ty);
            let dtt_type = inferred_type_in(tcx, prog, param_env, rhs_ty);
            let label = match (&dtt_type, &normalized) {
                (Some(ty), _) => format!(": {ty}"),
                (None, Some(term)) => format!("= {term}"),
                (None, None) => continue,
            };
            hovers.push(HoverEntry::new(
                span.clone(),
                HoverInfo {
                    title: format!("let {let_name}"),
                    dtt_type: dtt_type.clone(),
                    normalized: normalized.clone(),
                    detail: normalized
                        .as_ref()
                        .map(|term| format!("Reduces to `{term}`")),
                    span: None,
                },
            ));
            hints.push(InlayHintInfo {
                file: span.file,
                line: span.line,
                col: span.col,
                label,
                kind: "type".to_string(),
                tooltip: normalized,
            });
        }
    }

    let mut return_impls: Vec<LocalDefId> = Vec::new();
    for &zid in &prog.local_zfns {
        if let Some(zfn) = prog.zfns.get(&zid) {
            if let ZfnBody::Direct {
                return_check_impl: Some(im),
                ..
            } = zfn.body
            {
                return_impls.push(im);
            }
        }
    }
    for &mid in &prog.local_matches {
        if let Some(m) = prog.matches.get(&mid) {
            for arm in &m.arms {
                if let Some(im) = arm.arm_check_impl {
                    return_impls.push(im);
                }
            }
        }
    }
    for impl_local in return_impls {
        let impl_did = impl_local.to_def_id();
        let impl_tr = compat::impl_trait_ref(tcx, impl_did);
        let Some(out_assoc) = compat::assoc_items(tcx, impl_tr.def_id)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .last()
            .map(|(_, d, _)| d)
        else {
            continue;
        };
        let Some((_, out_ty, out_span)) =
            compat::impl_assoc_type_by_def(tcx, impl_did, out_assoc)
        else {
            continue;
        };
        if prog.is_child_helper_proj(tcx, out_ty) {
            continue;
        }
        let Some(span) = span_of(tcx, out_span) else {
            continue;
        };
        let param_env = compat::param_env(tcx, impl_did);
        let normalized = normalized_term(tcx, prog, param_env, out_ty);
        let dtt_type = inferred_type_in(tcx, prog, param_env, out_ty);
        let label = match (&dtt_type, &normalized) {
            (Some(ty), _) => format!(": {ty}"),
            (None, Some(term)) => format!("= {term}"),
            (None, None) => continue,
        };
        hovers.push(HoverEntry::new(
            span.clone(),
            HoverInfo {
                title: "return".to_string(),
                dtt_type: dtt_type.clone(),
                normalized: normalized.clone(),
                detail: normalized.as_ref().map(|term| format!("Returns `{term}`")),
                span: None,
            },
        ));
        hints.push(InlayHintInfo {
            file: span.file,
            line: span.line,
            col: span.col,
            label,
            kind: "type".to_string(),
            tooltip: normalized,
        });
    }

    for &zid in &prog.local_zfns {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        let Some(m) = primary_match(prog, zfn) else {
            continue;
        };
        let Some(span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let dom_name = compat::clean_def_path(tcx, m.scrut_dom.def_id());
        let atbs: Vec<String> = m
            .match_atbs
            .iter()
            .map(|index| format!("{index} = ..."))
            .collect();
        let mut label = format!(": {dom_name}::Value");
        if !atbs.is_empty() {
            label.push('<');
            label.push_str(&atbs.join(", "));
            label.push('>');
        }
        hints.push(InlayHintInfo {
            file: span.file,
            line: span.line,
            col: span.col,
            label,
            kind: "parameter".to_string(),
            tooltip: Some(format!("Inferred match domain `{dom_name}`")),
        });
    }
    hints
}

/// Build the domain arm suggestion table.
pub(crate) fn build_domains<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<DomainArms> {
    let mut out = Vec::new();
    for domain in prog.all_domains() {
        match domain {
            DomainRef::Zenum(z) => {
                if prog.is_kernel_meta_domain(z.id.0) {
                    continue;
                }
                let name = compat::clean_def_path(tcx, z.id.0);
                let indices: Vec<String> = z.indices.iter().map(|s| s.to_string()).collect();
                let arms: Vec<String> = z
                    .ctors
                    .iter()
                    .map(|ctor| checks::ctor_skeleton(tcx, prog, ctor))
                    .collect();
                let hint = if indices.is_empty() {
                    format!("{name}::Value")
                } else {
                    let atb = indices
                        .iter()
                        .map(|index| format!("{index} = ..."))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{name}::Value<..., {atb}>")
                };
                let snippet = format!(
                    "match <scrutinee> as {hint} {{\n    {},\n}}",
                    arms.join(",\n    ")
                );
                out.push(DomainArms {
                    domain: name,
                    indices,
                    arms,
                    scrutinee_hint: Some(hint),
                    snippet,
                });
            }
            DomainRef::Zstruct(s) => {
                let name = compat::clean_def_path(tcx, s.id.0);
                let arm = format!("{name}::Data<..., I: {name}::Interface<...>> => ...");
                let hint = format!("{name}::Value<...>");
                out.push(DomainArms {
                    domain: name,
                    indices: Vec::new(),
                    arms: vec![arm.clone()],
                    scrutinee_hint: Some(hint.clone()),
                    snippet: format!("match <scrutinee> as {hint} {{\n    {arm},\n}}"),
                });
            }
            DomainRef::DeclZfn(d) => {
                if tcx
                    .opt_parent(d.id.0)
                    .is_some_and(|p| prog.zfns.contains_key(&ZfnId(p)))
                {
                    continue;
                }
                let name = compat::clean_def_path(tcx, d.id.0);
                let arm = format!("{name}::Lambda<..., I: {name}::Interface<...>> => ...");
                let hint = format!("{name}::Value<...>");
                out.push(DomainArms {
                    domain: name,
                    indices: Vec::new(),
                    arms: vec![arm.clone()],
                    scrutinee_hint: Some(hint.clone()),
                    snippet: format!("match <scrutinee> as {hint} {{\n    {arm},\n}}"),
                });
            }
        }
    }
    out.sort_by(|a, b| a.domain.cmp(&b.domain));
    out
}

/// Render ambient bindings from a function's `HasEval` (or `InferType`) impl.
pub(crate) fn ambient_bindings<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    zfn: &ZfnDef,
) -> Vec<AmbientBinding> {
    let Some(bounds_owner) = zfn.normal_form_impl.or(zfn.infer_impl).or(zfn.app_struct) else {
        return Vec::new();
    };
    let sized_did = tcx.lang_items().sized_trait();
    let predicates = compat::predicates_of(tcx, bounds_owner);
    let mut out = Vec::new();
    for param in &tcx.generics_of(bounds_owner).own_params {
        if matches!(param.kind, ty::GenericParamDefKind::Lifetime)
            || param.name.as_str() == "Self"
        {
            continue;
        }
        let bound = predicates
            .iter()
            .find_map(|(clause, _)| {
                let ty::ClauseKind::Trait(predicate) = clause.kind().skip_binder() else {
                    return None;
                };
                if Some(predicate.def_id()) == sized_did {
                    return None;
                }
                let TyKind::Param(self_param) = predicate.self_ty().kind() else {
                    return None;
                };
                (self_param.index == param.index)
                    .then(|| pretty::pretty_trait_ref(tcx, prog, predicate.trait_ref))
            })
            .unwrap_or_else(|| "Type".to_string());
        out.push(AmbientBinding {
            name: param.name.to_string(),
            bound,
        });
    }
    out
}

/// Constructors not covered by a match's arms.
fn missing_arms_for_match<'tcx>(prog: &Program<'tcx>, m: &MatchDef<'tcx>) -> Vec<String> {
    let Some(DomainRef::Zenum(z)) = prog.domain(m.scrut_dom) else {
        return Vec::new();
    };
    let seen: Vec<Symbol> = m.arms.iter().map(|arm| arm.name).collect();
    z.ctors
        .iter()
        .filter(|ctor| !seen.contains(&ctor.name))
        .map(|ctor| ctor.name.to_string())
        .collect()
}

/// Grow `span` so it also covers `other` when both live in the same file.
fn hull_span(mut span: SpanInfo, other: SpanInfo) -> SpanInfo {
    if !same_file(&span.file, &other.file) {
        return span;
    }
    if (other.line, other.col) < (span.line, span.col) {
        span.line = other.line;
        span.col = other.col;
    }
    let end = (span.end_line.max(span.line), span.end_col);
    let other_end = (other.end_line.max(other.line), other.end_col);
    if other_end > end {
        span.end_line = other.end_line.max(other.line);
        span.end_col = other.end_col;
    }
    span
}

/// Build the per-function and per-match goal table.
pub(crate) fn build_goals<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_infos: &BTreeMap<HoleId, HoleInfoView>,
) -> Vec<GoalEntry> {
    let mut out = Vec::new();

    for &zid in &prog.local_zfns {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        let Some(mut span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let eval_impl = match zfn.body {
            ZfnBody::Direct { eval_impl, .. } | ZfnBody::Match { eval_impl, .. } => eval_impl,
        };
        if let Some(im) = eval_impl {
            if let Some(sp) = span_of(tcx, tcx.def_span(im)) {
                span = hull_span(span, sp);
            }
        }
        for &mid in &zfn.matches {
            if let Some(m) = prog.matches.get(&mid) {
                if let Some(sp) = span_of(tcx, m.span) {
                    span = hull_span(span, sp);
                }
                for arm in &m.arms {
                    if let Some(sp) = span_of(tcx, arm.span) {
                        span = hull_span(span, sp);
                    }
                }
            }
        }
        for &bid in &zfn.blocks {
            if let Some(b) = prog.blocks.get(&bid) {
                if let Some(sp) = span_of(tcx, b.span) {
                    span = hull_span(span, sp);
                }
            }
        }
        for &sid in &zfn.struct_lits {
            if let Some(s) = prog.struct_lits.get(&sid) {
                if let Some(sp) = span_of(tcx, s.span) {
                    span = hull_span(span, sp);
                }
            }
        }
        let mut fn_holes = BTreeMap::new();
        for &hid in &zfn.holes {
            if let Some(info) = hole_infos.get(&hid) {
                if let Some(sp) = info.span.clone() {
                    span = hull_span(span, sp);
                }
                fn_holes.insert(info.name.clone(), info.clone());
            }
        }
        let pm = primary_match(prog, zfn);
        out.push(GoalEntry {
            file: span.file,
            start_line: span.line,
            start_col: span.col,
            end_line: span.end_line.max(span.line),
            end_col: span.end_col.max(span.col),
            enclosing_fn: compat::clean_def_path(tcx, zfn.display_def_id()),
            return_bound: zfn_return_bound(tcx, prog, zfn),
            ambient_bindings: ambient_bindings(tcx, prog, zfn),
            scrutinee_domain: pm.map(|m| compat::clean_def_path(tcx, m.scrut_dom.def_id())),
            missing_arms: pm
                .map(|m| missing_arms_for_match(prog, m))
                .unwrap_or_default(),
            holes: fn_holes,
        });
    }

    for &mid in &prog.local_matches {
        let Some(m) = prog.matches.get(&mid) else {
            continue;
        };
        let Some(top) = prog.zfns.get(&m.root_fn) else {
            continue;
        };
        let Some(mut span) = span_of(tcx, m.span) else {
            continue;
        };
        for arm in &m.arms {
            if let Some(sp) = span_of(tcx, arm.span) {
                span = hull_span(span, sp);
            }
        }
        let mut fn_holes = BTreeMap::new();
        for &hid in &top.holes {
            if let Some(info) = hole_infos.get(&hid) {
                fn_holes.insert(info.name.clone(), info.clone());
            }
        }
        out.push(GoalEntry {
            file: span.file,
            start_line: span.line,
            start_col: span.col,
            end_line: span.end_line.max(span.line),
            end_col: span.end_col.max(span.col),
            enclosing_fn: compat::clean_def_path(tcx, top.display_def_id()),
            return_bound: zfn_return_bound(tcx, prog, top),
            ambient_bindings: ambient_bindings(tcx, prog, top),
            scrutinee_domain: Some(compat::clean_def_path(tcx, m.scrut_dom.def_id())),
            missing_arms: missing_arms_for_match(prog, m),
            holes: fn_holes,
        });
    }

    out
}
