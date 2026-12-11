//! Program summary, hover, inlay-hint, domain-arm, and goal extraction from
//! a collected [`Program`].

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt};
use rustc_span::{Span, Symbol};

use crate::checks;
use crate::compat;
use crate::diag::{self, SpanInfo};
use crate::pretty;
use crate::program::{Domain, Program, ZfnDef, ZfnKind};

use super::query::{DomainArms, GoalEntry, HoverEntry, inferred_type_in, same_file};
use super::types::{
    AmbientBinding, CtorSummary, DeclZfnSummary, HoverInfo, InlayHintInfo, ProgramSummary,
    StructItemSummary, ZenumSummary, ZfnSummary, ZstructSummary,
};

/// Render the non-lifetime parameters of `def_id` (excluding `Self`).
fn param_names(tcx: TyCtxt<'_>, def_id: DefId) -> Vec<String> {
    tcx.generics_of(def_id)
        .own_params
        .iter()
        .filter(|param| !matches!(param.kind, ty::GenericParamDefKind::Lifetime))
        .filter(|param| param.name.as_str() != "Self")
        .map(|param| param.name.to_string())
        .collect()
}

/// Render the first declared bound on an associated type, if any.
fn assoc_bound(tcx: TyCtxt<'_>, assoc: DefId) -> Option<String> {
    let bounds = tcx.item_bounds(assoc).instantiate_identity().skip_normalization();
    for clause in bounds.iter() {
        let ty::ClauseKind::Trait(predicate) = clause.kind().skip_binder() else {
            continue;
        };
        let rendered = pretty::pretty_trait_ref(tcx, predicate.trait_ref);
        if rendered.ends_with("::Sized") || rendered == "Sized" {
            continue;
        }
        return Some(rendered);
    }
    None
}

/// Render a span through the source map.
fn span_of(tcx: TyCtxt<'_>, span: Span) -> Option<SpanInfo> {
    diag::span_info(tcx.sess.source_map(), span)
}

/// Build the full `ProgramSummary`.
pub(crate) fn build_summary<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    crate_name: &str,
) -> ProgramSummary {
    let mut zenums: Vec<ZenumSummary> = Vec::new();
    let mut zstructs: Vec<ZstructSummary> = Vec::new();
    let mut decl_zfns: Vec<DeclZfnSummary> = Vec::new();
    for domain in prog.domains.values() {
        match domain {
            Domain::Zenum(z) => {
                let name = compat::clean_def_path(tcx, z.mod_id);
                let ctors = z
                    .ctors
                    .iter()
                    .map(|ctor| CtorSummary {
                        name: ctor.name.to_string(),
                        arm_skeleton: checks::ctor_skeleton(tcx, ctor),
                    })
                    .collect();
                zenums.push(ZenumSummary {
                    name,
                    params: param_names(tcx, z.as_trait),
                    indices: z.indices.iter().map(|s| s.to_string()).collect(),
                    ctors,
                    span: span_of(tcx, z.span),
                });
            }
            Domain::Zstruct(s) => {
                let name = compat::clean_def_path(tcx, s.mod_id);
                let items = s
                    .items
                    .iter()
                    .map(|item| StructItemSummary {
                        kind: assoc_kind_name(item.kind),
                        name: item.name.to_string(),
                        has_default: item.has_default,
                    })
                    .collect();
                let has_dyn_trait = compat::find_child(tcx, s.mod_id, "AsDynTrait").is_some();
                zstructs.push(ZstructSummary {
                    name,
                    params: param_names(tcx, s.as_trait),
                    items,
                    has_dyn_trait,
                    span: span_of(tcx, s.span),
                });
            }
            Domain::DeclZfn(d) => {
                let name = compat::clean_def_path(tcx, d.mod_id);
                decl_zfns.push(DeclZfnSummary {
                    name,
                    params: param_names(tcx, d.as_trait),
                    return_bound: d.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc)),
                    span: span_of(tcx, d.span),
                });
            }
        }
    }
    zenums.sort_by(|a, b| a.name.cmp(&b.name));
    zstructs.sort_by(|a, b| a.name.cmp(&b.name));
    decl_zfns.sort_by(|a, b| a.name.cmp(&b.name));

    let mut zfns: Vec<ZfnSummary> = Vec::new();
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let kind = match &zfn.kind {
            ZfnKind::Standalone => "zfn".to_string(),
            ZfnKind::NestedMatch { .. } => continue,
        };
        let mut attached_sigs: Vec<String> = prog
            .attachments
            .iter()
            .filter(|a| !a.is_named_handle && a.fn_def == zfn.mod_id)
            .map(|a| compat::clean_def_path(tcx, a.sig_def))
            .collect();
        attached_sigs.sort();
        attached_sigs.dedup();
        let sig_name = attached_sigs.first().cloned();
        zfns.push(ZfnSummary {
            name: compat::clean_def_path(tcx, zfn.mod_id),
            kind,
            sig_name,
            attached_sigs,
            params: zfn
                .call_alias
                .map(|alias| param_names(tcx, alias))
                .unwrap_or_default(),
            return_bound: zfn.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc)),
            is_matching: zfn.scrut_slot.is_some(),
            scrut_domain: zfn.scrut_dom.map(|id| compat::clean_def_path(tcx, id)),
            span: span_of(tcx, zfn.span),
        });
    }
    zfns.sort_by(|a, b| a.name.cmp(&b.name));

    ProgramSummary {
        crate_name: crate_name.to_string(),
        zenums,
        zstructs,
        decl_zfns,
        zfns,
    }
}

/// Render an associated item kind.
fn assoc_kind_name(kind: ty::AssocKind) -> String {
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

/// Render an `AsTrait<...>` type from its non-`Self` parameters and indices.
fn as_trait_type(name: &str, params: &[String], indices: &[String]) -> String {
    let mut args = params.to_vec();
    args.extend(indices.iter().map(|index| format!("{index} = ...")));
    if args.is_empty() {
        format!("{name}::AsTrait")
    } else {
        format!("{name}::AsTrait<{}>", args.join(", "))
    }
}

/// Build hover entries for local `zenum`, `zstruct`, `decl zfn`, and `zfn`
/// definitions.
pub(crate) fn build_definition_hovers<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> Vec<HoverEntry> {
    let mut out = Vec::new();
    for domain in prog.domains.values() {
        match domain {
            Domain::Zenum(z) if z.is_local => {
                let Some(span) = span_of(tcx, z.span) else {
                    continue;
                };
                let name = compat::clean_def_path(tcx, z.mod_id);
                let params = param_names(tcx, z.as_trait);
                let indices: Vec<String> = z.indices.iter().map(|s| s.to_string()).collect();
                let ctors = z
                    .ctors
                    .iter()
                    .map(|ctor| format!("- `{}`", checks::ctor_skeleton(tcx, ctor)))
                    .collect::<Vec<_>>()
                    .join("\n");
                out.push(HoverEntry::new(
                    span,
                    HoverInfo {
                        title: format!("zenum {}", short_name(&name)),
                        dtt_type: Some(as_trait_type(&name, &params, &indices)),
                        normalized: None,
                        detail: Some(format!("Constructors:\n{ctors}")),
                        span: None,
                    },
                ));
            }
            Domain::Zstruct(s) if s.is_local => {
                let Some(span) = span_of(tcx, s.span) else {
                    continue;
                };
                let name = compat::clean_def_path(tcx, s.mod_id);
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
                        dtt_type: Some(as_trait_type(&name, &[], &[])),
                        normalized: None,
                        detail: Some(format!("Record items:\n{items}")),
                        span: None,
                    },
                ));
            }
            Domain::DeclZfn(d) if d.is_local => {
                let Some(span) = span_of(tcx, d.span) else {
                    continue;
                };
                let name = compat::clean_def_path(tcx, d.mod_id);
                let params = param_names(tcx, d.as_trait);
                let detail = d.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc));
                out.push(HoverEntry::new(
                    span,
                    HoverInfo {
                        title: format!("decl zfn {}", short_name(&name)),
                        dtt_type: Some(as_trait_type(&name, &params, &[])),
                        normalized: None,
                        detail: detail.map(|bound| format!("Return bound: `{bound}`")),
                        span: None,
                    },
                ));
            }
            _ => {}
        }
    }

    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        if matches!(zfn.kind, ZfnKind::NestedMatch { .. }) {
            continue;
        }
        let Some(span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let name = compat::clean_def_path(tcx, zfn.mod_id);
        let params = zfn
            .call_alias
            .map(|alias| param_names(tcx, alias))
            .unwrap_or_default();
        let return_bound = zfn.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc));
        let kind = "zfn";
        let call = if params.is_empty() {
            format!("{name}::Call")
        } else {
            format!("{name}::Call<{}>", params.join(", "))
        };
        let dtt_type = match &return_bound {
            Some(bound) => format!("{call} -> {bound}"),
            None => call,
        };
        let mut detail = String::new();
        if !params.is_empty() {
            detail.push_str(&format!("Parameters: {}\n", params.join(", ")));
        }
        if let Some(scrut) = zfn.scrut_dom {
            detail.push_str(&format!(
                "Scrutinee domain: `{}`\n",
                compat::clean_def_path(tcx, scrut)
            ));
        }
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("{kind} {}", short_name(&name)),
                dtt_type: Some(dtt_type),
                normalized: None,
                detail: (!detail.is_empty()).then(|| detail.trim_end().to_string()),
                span: None,
            },
        ));
    }
    out
}

/// Normalize `ty` in `param_env` and render it, returning `None` on error types.
fn normalized_term<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<String> {
    let normalized = compat::normalize_ty(tcx, param_env, ty);
    if normalized.references_error() {
        None
    } else {
        Some(pretty::pretty_ty(tcx, normalized))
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
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };

        for block in &zfn.blocks {
            let impl_did = block.impl_def_id.to_def_id();
            let param_env = compat::param_env(tcx, impl_did);
            for &let_name in &block.let_names {
                let Some((_, rhs_ty, rhs_span)) =
                    compat::impl_assoc_type(tcx, impl_did, let_name.as_str())
                else {
                    continue;
                };
                let Some(span) = span_of(tcx, rhs_span) else {
                    continue;
                };
                let normalized = normalized_term(tcx, param_env, rhs_ty);
                let dtt_type = inferred_type_in(tcx, param_env, rhs_ty);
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

        let mut return_impls: Vec<(rustc_hir::def_id::LocalDefId, &str)> = Vec::new();
        if let Some(im) = zfn.return_check_impl {
            return_impls.push((im, "_Ret"));
        }
        for arm in &zfn.arms {
            if let Some(im) = arm.arm_check_impl {
                return_impls.push((im, "Result"));
            }
        }
        for (impl_local, assoc_name) in return_impls {
            let impl_did = impl_local.to_def_id();
            let Some((_, out_ty, out_span)) = compat::impl_assoc_type(tcx, impl_did, assoc_name)
            else {
                continue;
            };
            if matches!(compat::as_projection(out_ty), Some((did, _)) if {
                let p = tcx.parent(tcx.parent(did));
                let n = tcx.opt_item_name(p).map(|s| s.as_str().to_string());
                matches!(n.as_deref(), Some(s) if s.starts_with("_match_") || s.starts_with("_block_") || s.starts_with("_struct_"))
            }) {
                continue;
            }
            let Some(span) = span_of(tcx, out_span) else {
                continue;
            };
            let param_env = compat::param_env(tcx, impl_did);
            let normalized = normalized_term(tcx, param_env, out_ty);
            let dtt_type = inferred_type_in(tcx, param_env, out_ty);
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

        if matches!(zfn.kind, ZfnKind::NestedMatch { .. }) {
            continue;
        }
        let Some(scrut_dom) = zfn.scrut_dom else {
            continue;
        };
        let Some(span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let dom_name = compat::clean_def_path(tcx, scrut_dom);
        let atbs: Vec<String> = zfn
            .match_atbs
            .iter()
            .map(|index| format!("{index} = ..."))
            .collect();
        let mut label = format!(": {dom_name}::AsTrait");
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
    for domain in prog.domains.values() {
        match domain {
            Domain::Zenum(z) => {
                let name = compat::clean_def_path(tcx, z.mod_id);
                let indices: Vec<String> = z.indices.iter().map(|s| s.to_string()).collect();
                let arms: Vec<String> = z
                    .ctors
                    .iter()
                    .map(|ctor| checks::ctor_skeleton(tcx, ctor))
                    .collect();
                let atb = if indices.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", {}",
                        indices
                            .iter()
                            .map(|index| format!("{index} = ..."))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                let hint = format!("{name}::AsTrait<...{atb}>");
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
            Domain::Zstruct(s) => {
                let name = compat::clean_def_path(tcx, s.mod_id);
                let arm = format!("{name}::Data<..., I: {name}::Interface<...>> => ...");
                let hint = format!("{name}::AsTrait<...>");
                out.push(DomainArms {
                    domain: name,
                    indices: Vec::new(),
                    arms: vec![arm.clone()],
                    scrutinee_hint: Some(hint.clone()),
                    snippet: format!("match <scrutinee> as {hint} {{\n    {arm},\n}}"),
                });
            }
            Domain::DeclZfn(d) => {
                let name = compat::clean_def_path(tcx, d.mod_id);
                let arm = format!("{name}::Lambda<..., I: {name}::Interface<...>> => ...");
                let hint = format!("{name}::AsTrait<...>");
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

/// Walk a function's parent `_match_k` chain to its top-level function.
fn top_level<'a, 'tcx>(prog: &'a Program<'tcx>, zfn: &'a ZfnDef<'tcx>) -> &'a ZfnDef<'tcx> {
    let mut current = zfn;
    while let ZfnKind::NestedMatch { parent, .. } = current.kind {
        let Some(next) = prog.functions.get(&parent) else {
            break;
        };
        current = next;
    }
    current
}

/// Render ambient bindings from a function's `App` struct.
fn ambient_bindings(tcx: TyCtxt<'_>, app_struct: Option<DefId>) -> Vec<AmbientBinding> {
    let Some(app_struct) = app_struct else {
        return Vec::new();
    };
    let predicates = compat::predicates_of(tcx, app_struct);
    let mut out = Vec::new();
    for param in &tcx.generics_of(app_struct).own_params {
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
                let TyKind::Param(self_param) = predicate.self_ty().kind() else {
                    return None;
                };
                (self_param.index == param.index)
                    .then(|| pretty::pretty_trait_ref(tcx, predicate.trait_ref))
            })
            .unwrap_or_else(|| "Type".to_string());
        out.push(AmbientBinding {
            name: param.name.to_string(),
            bound,
        });
    }
    out
}

/// Constructors not covered by a matching function's compute arms.
fn missing_arms<'tcx>(prog: &Program<'tcx>, zfn: &ZfnDef<'tcx>) -> Vec<String> {
    let Some(domain_id) = zfn.scrut_dom else {
        return Vec::new();
    };
    let Some(Domain::Zenum(z)) = prog.domains.get(&domain_id) else {
        return Vec::new();
    };
    let Some((_, arms)) = crate::checks::match_source(prog, zfn) else {
        return Vec::new();
    };
    let seen: Vec<Symbol> = arms.iter().map(|arm| arm.name).collect();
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

/// Build the per-function goal table.
///
/// A generated `zfn` module's own span covers only its name (the macro emits
/// the module with the name's span), so the recorded span is the hull of the
/// name plus every arm, compute block, and struct literal of that function.
/// That makes the goal span the full surface range a cursor can sit in.
pub(crate) fn build_goals<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<GoalEntry> {
    let mut out = Vec::new();
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let Some(mut span) = span_of(tcx, zfn.span) else {
            continue;
        };
        for arm in &zfn.arms {
            if let Some(arm_span) = span_of(tcx, arm.span) {
                span = hull_span(span, arm_span);
            }
        }
        if let Some(im) = zfn.eval_impl {
            if let Some(compute_span) = span_of(tcx, tcx.def_span(im)) {
                span = hull_span(span, compute_span);
            }
        }
        for block in &zfn.blocks {
            if let Some(block_span) = span_of(tcx, block.span) {
                span = hull_span(span, block_span);
            }
        }
        for lit in &zfn.struct_lits {
            if let Some(lit_span) = span_of(tcx, lit.span) {
                span = hull_span(span, lit_span);
            }
        }
        let top = top_level(prog, zfn);
        out.push(GoalEntry {
            file: span.file,
            start_line: span.line,
            start_col: span.col,
            end_line: span.end_line.max(span.line),
            end_col: span.end_col.max(span.col),
            enclosing_fn: compat::clean_def_path(tcx, top.mod_id),
            return_bound: top.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc)),
            ambient_bindings: ambient_bindings(tcx, top.app_struct),
            scrutinee_domain: zfn.scrut_dom.map(|id| compat::clean_def_path(tcx, id)),
            missing_arms: missing_arms(prog, zfn),
        });
    }
    out
}
