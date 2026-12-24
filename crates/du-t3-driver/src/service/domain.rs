//! Domain detail extraction and Hoogle-style type search over local and
//! upstream DTT domain/function tables.

use std::collections::BTreeMap;

use rustc_hir::def::DefKind;
use rustc_middle::ty::{self, TyCtxt, TyKind};

use crate::compat;
use crate::pretty::clean_def_path;
use crate::program::{DeclZfnId, DomainId, DomainRef, Program, ZfnTarget};

use super::extract::{
    ambient_bindings, assoc_bound, assoc_kind_name, param_names, span_of, zfn_return_bound,
};
use super::query::AnalysisOutput;
use super::types::{
    AttachmentDetail, CtorFieldDetail, DomainCtorDetail, DomainDetail, DomainItemDetail,
    DomainZfnDetail, FindByTypeResult, ListDomainResult, PiInputDetail, PiSignatureDetail,
    SearchEntry, SearchParam, SuggestArmsResult,
};
use super::WorkspaceService;

/// Render one constructor field bound list from its predicates.
fn ctor_fields<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ctor: &crate::program::CtorDef,
) -> Vec<CtorFieldDetail> {
    let sized_did = tcx.lang_items().sized_trait();
    let bounds_owner = ctor
        .normal_form_impl
        .or(ctor.infer_impl)
        .unwrap_or(ctor.def_id);
    let gens = tcx.generics_of(bounds_owner);
    let preds = compat::predicates_of(tcx, bounds_owner);
    let mut fields = Vec::new();
    for (i, param) in gens.own_params.iter().enumerate() {
        if matches!(param.kind, ty::GenericParamDefKind::Lifetime) || i < ctor.coord_count {
            continue;
        }
        let mut bounds = Vec::new();
        for (clause, _) in &preds {
            if let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
                if let TyKind::Param(p) = tp.self_ty().kind() {
                    if p.index as usize == i && Some(tp.def_id()) != sized_did {
                        let tr_name = clean_def_path(tcx, tp.def_id());
                        let args: Vec<String> = tp
                            .trait_ref
                            .args
                            .types()
                            .skip(1)
                            .map(|t| compat::format_dtt_ty(tcx, prog, t))
                            .collect();
                        if args.is_empty() {
                            bounds.push(tr_name);
                        } else {
                            bounds.push(format!("{tr_name}<{}>", args.join(", ")));
                        }
                    }
                }
            }
        }
        fields.push(CtorFieldDetail {
            name: param.name.to_string(),
            bound: if bounds.is_empty() {
                "...".to_string()
            } else {
                bounds.join(" + ")
            },
        });
    }
    fields
}

/// Discover attached `macro_rules!` surface names on a domain module.
fn domain_macros(tcx: TyCtxt<'_>, mod_id: rustc_hir::def_id::DefId) -> Vec<String> {
    let mut names = Vec::new();
    for (name, _, kind) in compat::module_children(tcx, mod_id) {
        if !matches!(kind, DefKind::Macro(_)) {
            continue;
        }
        let name = name.as_str().to_string();
        if !name.starts_with("__") && !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort();
    names
}

/// Render one trait bound for display, expanding `Dtt::PiArg` argument
/// carriers (`intro::__Arg_k`) to their underlying supertrait via `DefId`
/// reflection.
fn display_trait_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    tp: &ty::TraitPredicate<'tcx>,
) -> String {
    let sized = tcx.lang_items().sized_trait();
    let pi_arg = prog.kernel.dtt_pi_arg;
    let trait_did = tp.def_id();
    if Some(trait_did) == sized || trait_did == pi_arg {
        return String::new();
    }
    let supers = compat::explicit_supertrait_def_ids(tcx, trait_did);
    if supers.contains(&pi_arg) {
        for sup in supers {
            if Some(sup) == sized || sup == pi_arg {
                continue;
            }
            return clean_def_path(tcx, sup);
        }
        return String::new();
    }
    let tr_name = clean_def_path(tcx, trait_did);
    let args: Vec<String> = tp
        .trait_ref
        .args
        .types()
        .skip(1)
        .map(|t| compat::format_dtt_ty(tcx, prog, t))
        .collect();
    if args.is_empty() {
        tr_name
    } else {
        format!("{tr_name}<{}>", args.join(", "))
    }
}

/// Collect the rendered trait bounds declared on generic parameter `index` of
/// `def_id`.
fn bounds_for_param<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    def_id: rustc_hir::def_id::DefId,
    index: u32,
) -> Vec<String> {
    let mut out = Vec::new();
    for (clause, _) in compat::predicates_of(tcx, def_id) {
        if let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
            if let TyKind::Param(p) = tp.self_ty().kind() {
                if p.index == index {
                    let rendered = display_trait_bound(tcx, prog, &tp);
                    if !rendered.is_empty() && !out.contains(&rendered) {
                        out.push(rendered);
                    }
                }
            }
        }
    }
    out
}

/// Extract the input arguments and return bound of a `decl zfn` signature
/// from its `Interface::Apply` GAT (the sole associated type on `d.iface`
/// absent from `d.intro_trait`).
fn decl_zfn_signature<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    d: &crate::program::DeclZfnDef,
) -> (Vec<String>, Vec<PiInputDetail>, Option<String>) {
    let intro_index_names: std::collections::HashSet<rustc_span::Symbol> =
        compat::assoc_items(tcx, d.intro_trait)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(name, _, _)| name)
            .collect();
    let mut indices = Vec::new();
    let mut apply_did = None;
    for (name, did, kind) in compat::assoc_items(tcx, d.iface) {
        if !matches!(kind, ty::AssocKind::Type { .. }) {
            continue;
        }
        if intro_index_names.contains(&name) {
            indices.push(name.as_str().to_string());
        } else {
            apply_did = Some(did);
        }
    }
    if let Some(apply_did) = apply_did {
        let inputs: Vec<PiInputDetail> = tcx
            .generics_of(apply_did)
            .own_params
            .iter()
            .filter(|param| !matches!(param.kind, ty::GenericParamDefKind::Lifetime))
            .map(|param| {
                let bounds = bounds_for_param(tcx, prog, apply_did, param.index);
                PiInputDetail {
                    name: param.name.to_string(),
                    bound: (!bounds.is_empty()).then(|| bounds.join(" + ")),
                }
            })
            .collect();
        let return_bound = assoc_bound(tcx, prog, apply_did);
        if !inputs.is_empty() || return_bound.is_some() {
            return (indices, inputs, return_bound);
        }
    }
    let inputs = d
        .input_trait
        .map(|input| {
            compat::assoc_items(tcx, input)
                .into_iter()
                .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                .map(|(name, did, _)| PiInputDetail {
                    name: name.to_string(),
                    bound: assoc_bound(tcx, prog, did),
                })
                .collect()
        })
        .unwrap_or_default();
    let return_bound = d.return_check.and_then(|rc| {
        compat::assoc_items(tcx, rc)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .last()
            .and_then(|(_, assoc, _)| assoc_bound(tcx, prog, assoc))
    });
    (indices, inputs, return_bound)
}

/// Source snippet of an associated item's default, when available.
fn item_default(tcx: TyCtxt<'_>, def_id: rustc_hir::def_id::DefId, has_default: bool) -> Option<String> {
    if !has_default {
        return None;
    }
    let span = tcx.def_span(def_id);
    tcx.sess
        .source_map()
        .span_to_snippet(span)
        .ok()
        .map(|s| s.trim().to_string())
}

/// Build the fully detailed domain list for `list_domain`.
pub(crate) fn build_domain_details<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> Vec<DomainDetail> {
    let mut out = Vec::with_capacity(prog.zenums.len() + prog.zstructs.len() + prog.decl_zfns.len());
    for domain in prog.all_domains() {
        let dom_id = domain.id();
        if prog.is_kernel_meta_domain(dom_id.def_id()) {
            continue;
        }
        let mod_id = domain.mod_id();
        let name = clean_def_path(tcx, mod_id);
        let macros = domain_macros(tcx, mod_id);
        let zfns = domain_zfns(tcx, prog, dom_id);
        let (kind, params, indices, constructors, items, pi_signature, attachments, has_dyn, span) =
            match domain {
                DomainRef::Zenum(z) => {
                    let constructors = z
                        .ctors
                        .iter()
                        .map(|ctor| DomainCtorDetail {
                            name: ctor.name.to_string(),
                            fields: ctor_fields(tcx, prog, ctor),
                            skeleton: crate::checks::ctor_skeleton(tcx, prog, ctor),
                        })
                        .collect();
                    (
                        "zenum".to_string(),
                        param_names(tcx, z.value_trait),
                        z.indices.iter().map(|s| s.to_string()).collect(),
                        constructors,
                        Vec::new(),
                        None,
                        Vec::new(),
                        false,
                        span_of(tcx, z.span),
                    )
                }
                DomainRef::Zstruct(s) => {
                    let items = s
                        .items
                        .iter()
                        .map(|item| DomainItemDetail {
                            kind: assoc_kind_name(item.kind),
                            name: item.name.to_string(),
                            bound: if matches!(item.kind, ty::AssocKind::Type { .. }) {
                                assoc_bound(tcx, prog, item.def_id)
                            } else {
                                None
                            },
                            has_default: item.has_default,
                            default: item_default(tcx, item.def_id, item.has_default),
                        })
                        .collect();
                    (
                        "zstruct".to_string(),
                        param_names(tcx, s.value_trait),
                        Vec::new(),
                        Vec::new(),
                        items,
                        None,
                        Vec::new(),
                        s.as_dyn_trait.is_some(),
                        span_of(tcx, s.span),
                    )
                }
                DomainRef::DeclZfn(d) => {
                    let (sig_indices, inputs, return_bound) =
                        decl_zfn_signature(tcx, prog, d);
                    let attachments = prog
                        .attachments_by_sig
                        .get(&DeclZfnId(d.id.0))
                        .into_iter()
                        .flatten()
                        .filter_map(|aid| prog.attachments.get(aid))
                        .map(|att| {
                            let (lambda, target) = match att.target {
                                ZfnTarget::Standalone(zid) => {
                                    let target = clean_def_path(tcx, prog.zfn_display_def_id(zid));
                                    (format!("{target}__Lambda"), target)
                                }
                                ZfnTarget::NamedHandle(did) => {
                                    let handle = clean_def_path(tcx, did);
                                    (handle.clone(), handle)
                                }
                            };
                            AttachmentDetail {
                                lambda,
                                target,
                                span: span_of(tcx, att.span),
                            }
                        })
                        .collect();
                    (
                        "decl_zfn".to_string(),
                        param_names(tcx, d.value_trait),
                        sig_indices,
                        Vec::new(),
                        Vec::new(),
                        Some(PiSignatureDetail {
                            params: param_names(tcx, d.value_trait),
                            inputs,
                            return_bound,
                        }),
                        attachments,
                        false,
                        span_of(tcx, d.span),
                    )
                }
            };
        out.push(DomainDetail {
            name,
            kind,
            params,
            indices,
            constructors,
            items,
            pi_signature,
            zfns,
            macros,
            attachments,
            has_dyn_trait: has_dyn,
            span,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Collect `zfn`s defined inside a domain's `impl Dom { ... }` module.
fn domain_zfns<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    dom_id: DomainId,
) -> Vec<DomainZfnDetail> {
    let mut out = Vec::new();
    for &zid in prog.zfns_by_domain.get(&dom_id).into_iter().flatten() {
        let Some(zfn) = prog.zfns.get(&zid) else {
            continue;
        };
        let holes = zfn
            .holes
            .iter()
            .filter(|hid| prog.holes.get(hid).is_some_and(|h| h.is_local))
            .count();
        out.push(DomainZfnDetail {
            name: clean_def_path(tcx, zfn.display_def_id()),
            is_local: zfn.is_local,
            params: zfn
                .app_struct
                .map(|app| param_names(tcx, app))
                .unwrap_or_default(),
            return_bound: zfn_return_bound(tcx, prog, zfn),
            holes,
        });
    }
    out.sort_by(|a, b| (!a.is_local, &a.name).cmp(&(!b.is_local, &b.name)));
    out
}

/// Build searchable entries for every `zfn`, constructor, and `decl zfn`.
pub(crate) fn build_search_entries<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> Vec<SearchEntry> {
    let mut out = Vec::new();
    for zfn in prog.zfns.values() {
        let return_domain = zfn.infer_impl.and_then(|infer_impl| {
            let (_, ret_ty, _) =
                compat::impl_assoc_type_by_def(tcx, infer_impl, prog.kernel.infer_type_assoc)?;
            let TyKind::Adt(adt, _) = ret_ty.kind() else {
                return None;
            };
            let dom_id = *prog.as_type_to_domain.get(&adt.did())?;
            prog.domain(dom_id)
                .map(|dom| clean_def_path(tcx, dom.mod_id()))
        });
        let params = ambient_bindings(tcx, prog, zfn)
            .into_iter()
            .map(|b| SearchParam {
                name: b.name,
                bound: b.bound,
            })
            .collect();
        out.push(SearchEntry {
            name: clean_def_path(tcx, zfn.display_def_id()),
            kind: "zfn".to_string(),
            params,
            return_domain,
            return_bound: zfn_return_bound(tcx, prog, zfn),
            is_local: zfn.is_local,
            span: span_of(tcx, zfn.span),
        });
    }
    for (_, z) in prog.zenums.iter() {
        if prog.is_kernel_meta_domain(z.id.0) {
            continue;
        }
        let dom_name = clean_def_path(tcx, z.id.0);
        for ctor in &z.ctors {
            let params = ctor_fields(tcx, prog, ctor)
                .into_iter()
                .map(|f| SearchParam {
                    name: f.name,
                    bound: f.bound,
                })
                .collect();
            out.push(SearchEntry {
                name: clean_def_path(tcx, ctor.def_id),
                kind: "ctor".to_string(),
                params,
                return_domain: Some(dom_name.clone()),
                return_bound: Some(format!("{dom_name}::Value")),
                is_local: z.is_local,
                span: span_of(tcx, tcx.def_span(ctor.def_id)),
            });
        }
    }
    for d in prog.decl_zfns.values() {
        if tcx
            .opt_parent(d.id.0)
            .is_some_and(|p| prog.zfns.contains_key(&crate::program::ZfnId(p)))
        {
            continue;
        }
        let (_, inputs, return_bound) = decl_zfn_signature(tcx, prog, d);
        let params = inputs
            .into_iter()
            .map(|input| SearchParam {
                name: input.name,
                bound: input.bound.unwrap_or_else(|| "...".to_string()),
            })
            .collect();
        out.push(SearchEntry {
            name: clean_def_path(tcx, d.id.0),
            kind: "decl_zfn".to_string(),
            params,
            return_domain: None,
            return_bound,
            is_local: d.is_local,
            span: span_of(tcx, d.span),
        });
    }
    out.sort_by(|a, b| (!a.is_local, &a.kind, &a.name).cmp(&(!b.is_local, &b.kind, &b.name)));
    out
}

/// Match a short or qualified name against a fully qualified path.
pub(crate) fn name_matches(candidate: &str, query: &str) -> bool {
    candidate == query
        || candidate
            .rsplit("::")
            .next()
            .is_some_and(|short| short == query)
        || candidate.ends_with(&format!("::{query}"))
}

/// Format an actionable error when a requested DTT domain is not found.
fn unknown_domain_error(domain: &str, available: &[&str]) -> String {
    if available.is_empty() {
        format!(
            "unknown DTT domain `{domain}` (no DTT domains are loaded in this crate yet; \
             add `du_t3::setup!();` to load `du_t3::std` domains)"
        )
    } else {
        let mut names: Vec<&str> = available.to_vec();
        names.sort_unstable();
        names.dedup();
        format!(
            "unknown DTT domain `{domain}`; available domains: {}",
            names.join(", ")
        )
    }
}

/// Case-insensitive substring test used by Hoogle-style search.
fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

impl WorkspaceService {
    /// Return full details of a local or upstream DTT domain.
    pub fn list_domain(
        &self,
        domain: &str,
        package: Option<&str>,
    ) -> Result<ListDomainResult, String> {
        let analysis = self.analysis(package)?;
        if let Some(found) = analysis
            .domain_details
            .iter()
            .find(|candidate| name_matches(&candidate.name, domain))
        {
            return Ok(found.clone());
        }
        let available: Vec<&str> = analysis
            .domain_details
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        Err(unknown_domain_error(domain, &available))
    }

    /// Hoogle-by-domain search over local and upstream functions, constructors,
    /// and `decl zfn` signatures.
    pub fn find_by_type(
        &self,
        returns: Option<&str>,
        takes: Option<&str>,
        file: Option<&str>,
        limit: usize,
        package: Option<&str>,
    ) -> Result<FindByTypeResult, String> {
        let analysis = self.analysis(package)?;
        let returns = returns.map(str::trim).filter(|s| !s.is_empty());
        let takes = takes.map(str::trim).filter(|s| !s.is_empty());
        let matches: Vec<SearchEntry> = analysis
            .search_entries
            .iter()
            .filter(|entry| {
                if let Some(file) = file {
                    let Some(span) = &entry.span else {
                        return false;
                    };
                    if !super::same_file(&span.file, file) {
                        return false;
                    }
                }
                if let Some(q) = returns {
                    let hit = entry
                        .return_domain
                        .as_deref()
                        .is_some_and(|dom| contains_ci(dom, q))
                        || entry
                            .return_bound
                            .as_deref()
                            .is_some_and(|b| contains_ci(b, q));
                    if !hit {
                        return false;
                    }
                }
                if let Some(q) = takes {
                    if !entry.params.iter().any(|p| contains_ci(&p.bound, q)) {
                        return false;
                    }
                }
                true
            })
            .cloned()
            .collect();
        let total = matches.len();
        let items = if limit == 0 || limit >= total {
            matches
        } else {
            matches.into_iter().take(limit).collect()
        };
        Ok(FindByTypeResult { total, items })
    }

    /// Suggest paste-ready match arms for a local or stdlib `zenum` domain.
    pub fn suggest_arms(
        &self,
        domain: &str,
        package: Option<&str>,
    ) -> Result<SuggestArmsResult, String> {
        let analysis = self.analysis(package)?;
        let Some(found) = analysis
            .domains
            .iter()
            .find(|candidate| name_matches(&candidate.domain, domain))
        else {
            let available: Vec<&str> = analysis
                .domains
                .iter()
                .map(|d| d.domain.as_str())
                .collect();
            return Err(unknown_domain_error(domain, &available));
        };
        Ok(SuggestArmsResult {
            domain: found.domain.clone(),
            indices: found.indices.clone(),
            scrutinee_hint: found.scrutinee_hint.clone(),
            arms: found.arms.clone(),
            snippet: found.snippet.clone(),
        })
    }

    /// Build `matchable_bindings` for a hole's in-scope `zenum` bindings using
    /// the `DefId`-derived `zenum_domain` recorded on each context entry and
    /// any per-hole coordinate-specialized arm skeletons.
    pub(crate) fn matchable_bindings(
        analysis: &AnalysisOutput,
        hole_key: &str,
        context: &[crate::diag::HoleContextEntry],
    ) -> Vec<super::types::MatchableBinding> {
        let specialized = analysis.hole_binding_arms.get(hole_key);
        let mut out = Vec::new();
        for entry in context {
            let Some(domain) = entry.zenum_domain.as_deref() else {
                continue;
            };
            let Some(arms) = analysis
                .domains
                .iter()
                .find(|candidate| candidate.domain == domain)
            else {
                continue;
            };
            let arm_list = specialized
                .and_then(|bindings| bindings.get(&entry.name))
                .cloned()
                .unwrap_or_else(|| arms.arms.clone());
            let snippet = match &arms.scrutinee_hint {
                Some(hint) => format!(
                    "match {} as {} {{\n    {},\n}}",
                    entry.name,
                    hint,
                    arm_list.join(",\n    ")
                ),
                None => format!(
                    "match {} {{\n    {},\n}}",
                    entry.name,
                    arm_list.join(",\n    ")
                ),
            };
            out.push(super::types::MatchableBinding {
                name: entry.name.clone(),
                domain: arms.domain.clone(),
                indices: arms.indices.clone(),
                scrutinee_hint: arms.scrutinee_hint.clone(),
                arms: arm_list,
                snippet,
            });
        }
        out
    }
}

/// Module path of a fully qualified item name (everything before the last `::`).
pub(crate) fn item_module(name: &str) -> String {
    name.rsplit_once("::")
        .map(|(module, _)| module.to_string())
        .unwrap_or_default()
}

/// Accumulate counts per module into a sorted `BTreeMap`-backed table.
pub(crate) struct ModuleAccumulator {
    entries: BTreeMap<String, super::types::ModuleCount>,
}

impl ModuleAccumulator {
    /// Create an empty module accumulator.
    pub(crate) fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Record one item of `kind` in `module` with `holes` named holes.
    pub(crate) fn add(&mut self, module: &str, kind: &str, holes: usize) {
        let entry = self
            .entries
            .entry(module.to_string())
            .or_insert_with(|| super::types::ModuleCount {
                module: module.to_string(),
                ..super::types::ModuleCount::default()
            });
        match kind {
            "zenum" => entry.zenums += 1,
            "zstruct" => entry.zstructs += 1,
            "decl_zfn" => entry.decl_zfns += 1,
            "zfn" => entry.zfns += 1,
            _ => {}
        }
        entry.holes += holes;
    }

    /// Consume the accumulator into sorted module counts.
    pub(crate) fn into_vec(self) -> Vec<super::types::ModuleCount> {
        self.entries.into_values().collect()
    }
}
