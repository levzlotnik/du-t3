//! Version-isolated `rustc_private` compatibility layer (rustc 1.99.1).
//!
//! Every `rustc_*` API that tends to churn across compiler releases lives in
//! this module so the rest of `du-t3-driver` (`program.rs`, `checks/*`,
//! `emitter.rs`) works against a small, uniform surface.

use std::sync::Arc;

use rustc_ast::ast::LitKind;
use rustc_errors::annotate_snippet_emitter_writer::AnnotateSnippetEmitter;
use rustc_errors::emitter::stderr_destination;
use rustc_errors::{ColorConfig, DiagInner};
use rustc_hir::def::{DefKind, Res};
use rustc_hir::Defaultness;
use rustc_hir::def_id::{CrateNum, DefId, LocalDefId, LocalModId, LOCAL_CRATE};
use rustc_hir::{ConstItemRhs, ExprKind, ItemKind};
use rustc_infer::infer::TyCtxtInferExt;
use rustc_middle::ty::{
    self, EarlyBinder, GenericArg, GenericArgsRef, IsRigid, Ty, TyCtxt, TyKind, TypingMode,
    Unnormalized,
};
use rustc_span::source_map::SourceMap;
use rustc_span::{Span, Symbol};
use rustc_trait_selection::traits::query::evaluate_obligation::InferCtxtExt;
use rustc_trait_selection::traits::{Obligation, ObligationCause, ObligationCtxt};

/// Drop the leading lifetime arguments of a generic-argument list. Every DTT
/// emitter orders lifetime parameters before type/value parameters, so the
/// remaining slice is exactly the term-level telescope the driver's checks
/// index into.
pub fn term_args<'a, 'tcx>(args: &'a [GenericArg<'tcx>]) -> &'a [GenericArg<'tcx>] {
    let start = args
        .iter()
        .position(|a| !matches!(a.kind(), ty::GenericArgKind::Lifetime(_)))
        .unwrap_or(args.len());
    &args[start..]
}

/// Return the identity-instantiated `TraitRef` of a trait `impl`.
pub fn impl_trait_ref<'tcx>(tcx: TyCtxt<'tcx>, impl_def_id: DefId) -> ty::TraitRef<'tcx> {
    tcx.impl_trait_ref(impl_def_id)
        .instantiate_identity()
        .skip_normalization()
}

/// Return the identity-instantiated `Ty` of any type/impl/alias definition.
pub fn type_of<'tcx>(tcx: TyCtxt<'tcx>, def_id: DefId) -> Ty<'tcx> {
    tcx.type_of(def_id)
        .instantiate_identity()
        .skip_normalization()
}

/// Return all instantiated predicates (`clauses_of`) on `def_id`.
pub fn predicates_of<'tcx>(tcx: TyCtxt<'tcx>, def_id: DefId) -> Vec<(ty::Clause<'tcx>, Span)> {
    let inst = tcx.clauses_of(def_id).instantiate_identity(tcx);
    inst.clauses
        .into_iter()
        .zip(inst.spans)
        .map(|(c, sp)| (c.skip_normalization(), sp))
        .collect()
}

/// Return own (explicit) instantiated predicates on `def_id`.
pub fn explicit_predicates_of<'tcx>(
    tcx: TyCtxt<'tcx>,
    def_id: DefId,
) -> Vec<(ty::Clause<'tcx>, Span)> {
    tcx.clauses_of(def_id)
        .instantiate_own_identity()
        .map(|(c, sp)| (c.skip_normalization(), sp))
        .collect()
}

/// Instantiate `clause` with `args` under `tcx`.
pub fn instantiate_clause<'tcx>(
    tcx: TyCtxt<'tcx>,
    clause: ty::Clause<'tcx>,
    args: GenericArgsRef<'tcx>,
) -> ty::Clause<'tcx> {
    EarlyBinder::bind(tcx, clause)
        .instantiate(tcx, args)
        .skip_normalization()
}

/// Return the instantiated item bounds on an associated type `assoc_def_id`.
pub fn item_bounds<'tcx>(
    tcx: TyCtxt<'tcx>,
    assoc_def_id: DefId,
    trait_args: GenericArgsRef<'tcx>,
) -> Vec<ty::Clause<'tcx>> {
    tcx.item_bounds(assoc_def_id)
        .instantiate(tcx, trait_args)
        .skip_normalization()
        .iter()
        .collect()
}

/// Construct a non-rigid projection type `<self_ty as Trait>::Assoc`.
pub fn new_projection<'tcx>(tcx: TyCtxt<'tcx>, assoc_def_id: DefId, self_ty: Ty<'tcx>) -> Ty<'tcx> {
    Ty::new_projection(tcx, IsRigid::No, assoc_def_id, [self_ty])
}

/// Extract `(assoc_def_id, alias_self_ty)` when `ty` is a projection alias.
pub fn as_projection<'tcx>(ty: Ty<'tcx>) -> Option<(DefId, Ty<'tcx>)> {
    match ty.kind() {
        TyKind::Alias(_, alias) => match alias.kind {
            ty::AliasTyKind::Projection { def_id } => Some((def_id, alias.self_ty())),
            _ => None,
        },
        _ => None,
    }
}

/// Return the `ParamEnv` of `def_id` suitable for non-body analysis queries.
pub fn param_env<'tcx>(tcx: TyCtxt<'tcx>, def_id: DefId) -> ty::ParamEnv<'tcx> {
    tcx.param_env(def_id)
}

/// Find the `CrateNum` of a crate by name (local crate or linked dependency).
pub fn find_crate(tcx: TyCtxt<'_>, name: &str) -> Option<CrateNum> {
    if tcx.crate_name(LOCAL_CRATE).as_str() == name {
        return Some(LOCAL_CRATE);
    }
    tcx.crates(())
        .iter()
        .copied()
        .find(|&cnum| tcx.crate_name(cnum).as_str() == name)
}

/// Enumerate direct items (and re-exports for external crates) inside a module
/// `DefId`, returning `(name, def_id, def_kind)`.
pub fn module_children(tcx: TyCtxt<'_>, mod_id: DefId) -> Vec<(Symbol, DefId, DefKind)> {
    let mut out = Vec::new();
    if let Some(local) = mod_id.as_local() {
        let mod_def_id = LocalModId::new_unchecked(local);
        let items = tcx.hir_module_items(mod_def_id);
        for item_id in items.free_items() {
            let item = tcx.hir_item(item_id);
            let def_id = item_id.owner_id.to_def_id();
            let kind = tcx.def_kind(def_id);
            if matches!(kind, DefKind::Use) {
                continue;
            }
            if let Some(ident) = item.kind.ident() {
                out.push((ident.name, def_id, kind));
            }
        }
    } else {
        for child in tcx.module_children(mod_id) {
            if let Res::Def(kind, def_id) = child.res {
                out.push((child.ident.name, def_id, kind));
            }
        }
    }
    out
}

/// Look up a direct child item in `mod_id` by exact name.
pub fn find_child(tcx: TyCtxt<'_>, mod_id: DefId, name: &str) -> Option<(DefId, DefKind)> {
    module_children(tcx, mod_id)
        .into_iter()
        .find(|(sym, _, _)| sym.as_str() == name)
        .map(|(_, id, kind)| (id, kind))
}

/// Look up a direct submodule in `mod_id` by exact name.
pub fn find_child_mod(tcx: TyCtxt<'_>, mod_id: DefId, name: &str) -> Option<DefId> {
    find_child(tcx, mod_id, name).and_then(|(id, kind)| (kind == DefKind::Mod).then_some(id))
}

/// Read a local `const __DTT_META: &str = "..."` item's string literal directly
/// from HIR without running const-eval.
pub fn read_local_meta_const(tcx: TyCtxt<'_>, mod_id: DefId) -> Option<String> {
    let local_mod = mod_id.as_local()?;
    let (const_def, kind) = find_child(tcx, local_mod.to_def_id(), "__DTT_META")?;
    if !matches!(kind, DefKind::Const { .. }) {
        return None;
    }
    let local_const = const_def.as_local()?;
    let item = tcx.hir_expect_item(local_const);
    let ItemKind::Const(_, _, _, rhs) = item.kind else {
        return None;
    };
    let ConstItemRhs::Body(body_id) = rhs else {
        return None;
    };
    let body = tcx.hir_body(body_id);
    if let ExprKind::Lit(lit) = &body.value.kind {
        if let LitKind::Str(sym, _) = lit.node {
            return Some(sym.as_str().to_string());
        }
    }
    None
}

/// Return all direct local `impl` items inside `mod_id`.
pub fn local_impls_in_mod(tcx: TyCtxt<'_>, mod_id: LocalDefId) -> Vec<LocalDefId> {
    let mut out = Vec::new();
    let mod_def_id = LocalModId::new_unchecked(mod_id);
    for item_id in tcx.hir_module_items(mod_def_id).free_items() {
        let item = tcx.hir_item(item_id);
        if matches!(item.kind, ItemKind::Impl(_)) {
            out.push(item_id.owner_id.def_id);
        }
    }
    out
}

/// Return all direct local child submodules inside `mod_id`.
pub fn local_submods_in_mod(tcx: TyCtxt<'_>, mod_id: LocalDefId) -> Vec<(Symbol, LocalDefId)> {
    let mut out = Vec::new();
    let mod_def_id = LocalModId::new_unchecked(mod_id);
    for item_id in tcx.hir_module_items(mod_def_id).free_items() {
        let item = tcx.hir_item(item_id);
        if let ItemKind::Mod(ident, _) = item.kind {
            out.push((ident.name, item_id.owner_id.def_id));
        }
    }
    out
}

/// Return all associated items declared on a trait or impl, as
/// `(name, def_id, kind)`.
pub fn assoc_items(tcx: TyCtxt<'_>, container: DefId) -> Vec<(Symbol, DefId, ty::AssocKind)> {
    tcx.associated_items(container)
        .in_definition_order()
        .map(|item| (item.name(), item.def_id, item.kind))
        .collect()
}

/// Whether an associated item carries a default (`fn` body, default type, or
/// default const) on its trait, so an impl or struct literal may omit it.
pub fn assoc_item_has_default(tcx: TyCtxt<'_>, def_id: DefId) -> bool {
    matches!(
        tcx.associated_item(def_id).defaultness(tcx),
        Defaultness::Default { has_value: true }
    )
}

/// Look up the type RHS and span of an associated `type Name = Rhs;` inside a
/// local impl.
pub fn impl_assoc_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    impl_def_id: DefId,
    name: &str,
) -> Option<(DefId, Ty<'tcx>, Span)> {
    let item = tcx
        .associated_items(impl_def_id)
        .in_definition_order()
        .find(|i| i.name().as_str() == name && matches!(i.kind, ty::AssocKind::Type { .. }))?;
    let ty = type_of(tcx, item.def_id);
    let span = tcx.def_span(item.def_id);
    Some((item.def_id, ty, span))
}

/// Verdict of evaluating a single trait predicate in `param_env`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CheckVerdict {
    /// Obligation is proven or deferred-ambiguous (do not emit a false positive).
    OkOrAmbig,
    /// Obligation definitely does not hold.
    Unsatisfied,
    /// Obligation overflowed evaluation.
    Overflow,
}

/// Check a single predicate in `param_env` via rustc's trait solver.
pub fn check_predicate<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    predicate: ty::Predicate<'tcx>,
) -> CheckVerdict {
    let infcx = tcx.infer_ctxt().build(TypingMode::non_body_analysis());
    let obligation = Obligation::new(tcx, ObligationCause::dummy(), param_env, predicate);
    match infcx.evaluate_obligation(&obligation) {
        Ok(res) => {
            if res.may_apply() {
                CheckVerdict::OkOrAmbig
            } else {
                CheckVerdict::Unsatisfied
            }
        }
        Err(_overflow) => CheckVerdict::Overflow,
    }
}

/// Normalize `ty` as far as possible in `param_env` using `ObligationCtxt`
/// (returning the original `ty` if normalization fails or overflows).
pub fn normalize_ty<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Ty<'tcx> {
    let infcx = tcx.infer_ctxt().build(TypingMode::non_body_analysis());
    let ocx = ObligationCtxt::new(&infcx);
    let normalized = ocx.normalize(&ObligationCause::dummy(), param_env, Unnormalized::new(ty));
    let errs = ocx.try_evaluate_obligations();
    if errs.no_errors() {
        infcx.resolve_vars_if_possible(normalized)
    } else {
        ty
    }
}

/// Construct rustc's standard `AnnotateSnippetEmitter` for wrapping inside
/// `DttEmitter`.
pub fn make_snippet_emitter(color: ColorConfig, sm: Arc<SourceMap>) -> AnnotateSnippetEmitter {
    AnnotateSnippetEmitter::new(stderr_destination(color)).sm(Some(sm))
}

/// Extract plain concatenated message text from a `DiagInner` for diagnostic
/// classification.
pub fn diag_plain_text(diag: &DiagInner) -> String {
    let mut out = String::new();
    for (msg, _) in &diag.messages {
        if let Some(s) = msg.as_str() {
            out.push_str(s);
            out.push('\n');
        }
    }
    for child in &diag.children {
        for (msg, _) in &child.messages {
            if let Some(s) = msg.as_str() {
                out.push_str(s);
                out.push('\n');
            }
        }
    }
    out
}

/// Pretty-print a `Ty<'tcx>` in clean DTT surface notation (stripping
/// `::intro::`, `::formation::`, and redundant internal segments).
pub fn format_dtt_ty<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> String {
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            let path = clean_def_path(tcx, adt.did());
            let ty_args: Vec<String> = args.types().map(|t| format_dtt_ty(tcx, t)).collect();
            if ty_args.is_empty() {
                path
            } else {
                format!("{path}<{}>", ty_args.join(", "))
            }
        }
        TyKind::Alias(_, alias) => {
            if let ty::AliasTyKind::Projection { def_id } = alias.kind {
                let assoc_name = tcx.item_name(def_id);
                let trait_id = tcx.parent(def_id);
                let trait_name = tcx.opt_item_name(trait_id).map(|s| s.as_str().to_string());
                if assoc_name.as_str() == "Out" && trait_name.as_deref() == Some("Eval") {
                    let fn_mod = tcx.parent(trait_id);
                    let fn_path = clean_def_path(tcx, fn_mod);
                    let self_ty = alias.self_ty();
                    if let TyKind::Adt(_, ind_args) = self_ty.kind() {
                        let call_args: Vec<String> =
                            ind_args.types().map(|t| format_dtt_ty(tcx, t)).collect();
                        if !call_args.is_empty() {
                            return format!("{fn_path}::Call<{}>", call_args.join(", "));
                        }
                    }
                }
            }
            format_dtt_string(&ty.to_string())
        }
        TyKind::Param(p) => p.name.as_str().to_string(),
        _ => format_dtt_string(&ty.to_string()),
    }
}

/// Render a `DefId` path stripped of internal `::intro::` / `::formation::` /
/// `::elim::` segments.
pub fn clean_def_path(tcx: TyCtxt<'_>, def_id: DefId) -> String {
    format_dtt_string(&tcx.def_path_str(def_id))
}

/// Strip internal uniform-ABI submodule noise from a formatted Rust path/type
/// string.
pub fn format_dtt_string(raw: &str) -> String {
    raw.replace("::intro::", "::")
        .replace("::formation::", "::")
        .replace("::elim::", "::")
}
