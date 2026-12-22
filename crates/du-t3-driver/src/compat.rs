//! Version-isolated `rustc_private` compatibility layer (rustc 1.99.1).
//!
//! Every `rustc_*` API that tends to churn across compiler releases lives in
//! this module so the rest of `du-t3-driver` (`program/`, `checks/*`,
//! `emitter.rs`) works against a small, uniform surface.

use std::sync::Arc;

use rustc_errors::annotate_snippet_emitter_writer::AnnotateSnippetEmitter;
use rustc_errors::emitter::{Destination, stderr_destination};
use rustc_errors::{AutoStream, ColorChoice, ColorConfig, DiagInner};
use rustc_hir::def::{DefKind, Res};
use rustc_hir::Defaultness;
use rustc_hir::def_id::{CrateNum, DefId, LocalDefId, LocalModId, LOCAL_CRATE};
use rustc_hir::ItemKind;
use rustc_infer::infer::TyCtxtInferExt;
use rustc_middle::ty::{
    self, EarlyBinder, GenericArg, GenericArgKind, GenericArgsRef, IsRigid, Ty, TyCtxt, TyKind,
    TypeVisitableExt, TypingMode, Unnormalized,
};
use rustc_span::source_map::SourceMap;
use rustc_span::{Span, Symbol};
use rustc_trait_selection::traits::query::evaluate_obligation::InferCtxtExt;
use rustc_trait_selection::traits::{
    Obligation, ObligationCause, ObligationCtxt, elaborate,
};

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

/// Return the `ParamEnv` of `def_id` built from its elaborated explicit
/// `where`-clauses, never invoking the raw `param_env` query so inspecting
/// ill-formed generated items never raises incidental rustc diagnostics.
pub fn param_env<'tcx>(tcx: TyCtxt<'tcx>, def_id: DefId) -> ty::ParamEnv<'tcx> {
    let clauses: Vec<ty::Clause<'tcx>> = explicit_predicates_of(tcx, def_id)
        .into_iter()
        .map(|(clause, _)| clause)
        .collect();
    elaborated_param_env(tcx, clauses)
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

/// Lower a closed surface HIR type node directly into a `ty::Ty<'tcx>`
/// without invoking body `typeck` (so ill-typed obligations never emit
/// incidental rustc diagnostics or `.long-type-*.txt` dumps before Phase 2
/// checks run). Returns `None` for unsupported HIR type forms.
pub fn lower_hir_ty<'tcx>(
    tcx: TyCtxt<'tcx>,
    hir_ty: &'tcx rustc_hir::Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    match hir_ty.kind {
        rustc_hir::TyKind::Never => Some(tcx.types.never),
        rustc_hir::TyKind::Slice(elem) => Some(Ty::new_slice(tcx, lower_hir_ty(tcx, elem)?)),
        rustc_hir::TyKind::Array(elem, len_arg) => {
            let elem_ty = lower_hir_ty(tcx, elem)?;
            let len = lower_hir_array_len(tcx, len_arg)?;
            Some(Ty::new_array(tcx, elem_ty, len))
        }
        rustc_hir::TyKind::Ptr(mut_ty) => {
            Some(Ty::new_ptr(tcx, lower_hir_ty(tcx, mut_ty.ty)?, mut_ty.mutbl))
        }
        rustc_hir::TyKind::Ref(_, mut_ty) => Some(Ty::new_ref(
            tcx,
            tcx.lifetimes.re_erased,
            lower_hir_ty(tcx, mut_ty.ty)?,
            mut_ty.mutbl,
        )),
        rustc_hir::TyKind::FnPtr(fn_ptr) => {
            let mut inputs = Vec::with_capacity(fn_ptr.decl.inputs.len());
            for input in fn_ptr.decl.inputs {
                inputs.push(lower_hir_ty(tcx, input)?);
            }
            let output = match fn_ptr.decl.output {
                rustc_hir::FnRetTy::DefaultReturn(_) => tcx.types.unit,
                rustc_hir::FnRetTy::Return(ret_ty) => lower_hir_ty(tcx, ret_ty)?,
            };
            let kind = ty::FnSigKind::default()
                .set_safety(fn_ptr.safety)
                .set_abi(fn_ptr.abi)
                .set_c_variadic(fn_ptr.decl.c_variadic());
            let sig = tcx.mk_fn_sig(inputs, output, kind);
            Some(Ty::new_fn_ptr(tcx, ty::Binder::dummy(sig)))
        }
        rustc_hir::TyKind::Tup(elems) => {
            let mut lowered = Vec::with_capacity(elems.len());
            for elem in elems {
                lowered.push(lower_hir_ty(tcx, elem)?);
            }
            Some(Ty::new_tup(tcx, &lowered))
        }
        rustc_hir::TyKind::Path(rustc_hir::QPath::Resolved(qself, path)) => match path.res {
            Res::PrimTy(prim) => Some(lower_prim_ty(tcx, prim)),
            Res::Def(DefKind::TyParam, param_did) => {
                let owner = tcx.parent(param_did);
                let gens = tcx.generics_of(owner);
                let idx = gens.param_def_id_to_index(tcx, param_did)?;
                Some(Ty::new_param(tcx, idx, tcx.item_name(param_did)))
            }
            Res::Def(DefKind::Struct | DefKind::Enum | DefKind::Union, did) => {
                let seg_args = path.segments.last().and_then(|s| s.args);
                let args = lower_hir_generic_args(tcx, did, seg_args)?;
                Some(Ty::new_adt(tcx, tcx.adt_def(did), args))
            }
            Res::Def(DefKind::TyAlias, did) => {
                let seg_args = path.segments.last().and_then(|s| s.args);
                let args = lower_hir_generic_args(tcx, did, seg_args)?;
                Some(tcx.type_of(did).instantiate(tcx, args).skip_normalization())
            }
            Res::Def(DefKind::AssocTy, assoc_did) => {
                let self_hir = qself?;
                let self_ty = lower_hir_ty(tcx, self_hir)?;
                let trait_did = tcx.parent(assoc_did);
                let trait_seg = path
                    .segments
                    .len()
                    .checked_sub(2)
                    .and_then(|idx| path.segments.get(idx));
                let assoc_seg = path.segments.last();
                let mut all_args: Vec<GenericArg<'tcx>> = vec![GenericArg::from(self_ty)];
                let trait_gens = tcx.generics_of(trait_did);
                let trait_hir_args = trait_seg.and_then(|s| s.args);
                append_hir_args(
                    tcx,
                    &trait_gens.own_params[1..],
                    trait_hir_args,
                    false,
                    &mut all_args,
                )?;
                let assoc_gens = tcx.generics_of(assoc_did);
                let assoc_hir_args = assoc_seg.and_then(|s| s.args);
                append_hir_args(
                    tcx,
                    &assoc_gens.own_params,
                    assoc_hir_args,
                    false,
                    &mut all_args,
                )?;
                Some(Ty::new_projection_from_args(
                    tcx,
                    IsRigid::No,
                    assoc_did,
                    tcx.mk_args(&all_args),
                ))
            }
            _ => None,
        },
        _ => None,
    }
}

/// Lower a HIR primitive type into its `Ty<'tcx>`.
fn lower_prim_ty<'tcx>(tcx: TyCtxt<'tcx>, prim: rustc_hir::PrimTy) -> Ty<'tcx> {
    match prim {
        rustc_hir::PrimTy::Int(i) => match i {
            rustc_ast::IntTy::Isize => tcx.types.isize,
            rustc_ast::IntTy::I8 => tcx.types.i8,
            rustc_ast::IntTy::I16 => tcx.types.i16,
            rustc_ast::IntTy::I32 => tcx.types.i32,
            rustc_ast::IntTy::I64 => tcx.types.i64,
            rustc_ast::IntTy::I128 => tcx.types.i128,
        },
        rustc_hir::PrimTy::Uint(u) => match u {
            rustc_ast::UintTy::Usize => tcx.types.usize,
            rustc_ast::UintTy::U8 => tcx.types.u8,
            rustc_ast::UintTy::U16 => tcx.types.u16,
            rustc_ast::UintTy::U32 => tcx.types.u32,
            rustc_ast::UintTy::U64 => tcx.types.u64,
            rustc_ast::UintTy::U128 => tcx.types.u128,
        },
        rustc_hir::PrimTy::Float(f) => match f {
            rustc_ast::FloatTy::F16 => tcx.types.f16,
            rustc_ast::FloatTy::F32 => tcx.types.f32,
            rustc_ast::FloatTy::F64 => tcx.types.f64,
            rustc_ast::FloatTy::F128 => tcx.types.f128,
        },
        rustc_hir::PrimTy::Str => tcx.types.str_,
        rustc_hir::PrimTy::Bool => tcx.types.bool,
        rustc_hir::PrimTy::Char => tcx.types.char,
    }
}

/// Extract a literal integer array length from a HIR `ConstArg`, if present.
fn lower_hir_array_len<'tcx>(
    tcx: TyCtxt<'tcx>,
    len_arg: &'tcx rustc_hir::ConstArg<'tcx>,
) -> Option<u64> {
    let rustc_hir::ConstArgKind::Anon(anon) = len_arg.kind else {
        return None;
    };
    let expr = tcx.hir_body(anon.body).value;
    let rustc_hir::ExprKind::Lit(lit) = expr.kind else {
        return None;
    };
    match lit.node {
        rustc_ast::LitKind::Int(val, _) => u64::try_from(val.get()).ok(),
        _ => None,
    }
}

/// Lower explicit HIR generic arguments matching `def_id`'s own parameters.
fn lower_hir_generic_args<'tcx>(
    tcx: TyCtxt<'tcx>,
    def_id: DefId,
    hir_args: Option<&'tcx rustc_hir::GenericArgs<'tcx>>,
) -> Option<GenericArgsRef<'tcx>> {
    let gens = tcx.generics_of(def_id);
    if gens.parent.is_some() {
        return None;
    }
    let mut out = Vec::with_capacity(gens.own_params.len());
    append_hir_args(tcx, &gens.own_params, hir_args, false, &mut out)?;
    Some(tcx.mk_args(&out))
}

/// Append lowered HIR generic arguments for `params` into `out`.
///
/// When `allow_inferred` is `true` (used at call sites in Phase 2B `def_eq`),
/// omitted arguments, `_` placeholders, and const-generic parameters lower to
/// symbolic parameter placeholders (`Ty::new_param` / `Const::new_param`) so
/// concrete obligations that do not depend on them are still verified.
pub fn append_hir_args<'tcx>(
    tcx: TyCtxt<'tcx>,
    params: &[ty::GenericParamDef],
    hir_args: Option<&'tcx rustc_hir::GenericArgs<'tcx>>,
    allow_inferred: bool,
    out: &mut Vec<GenericArg<'tcx>>,
) -> Option<()> {
    let raw = hir_args.map(|a| a.args).unwrap_or(&[]);
    let mut iter = raw.iter().peekable();
    for param in params {
        match param.kind {
            ty::GenericParamDefKind::Lifetime => {
                out.push(GenericArg::from(tcx.lifetimes.re_erased));
                if matches!(iter.peek(), Some(rustc_hir::GenericArg::Lifetime(_))) {
                    let _ = iter.next();
                }
            }
            ty::GenericParamDefKind::Type { has_default, .. } => match iter.next() {
                Some(rustc_hir::GenericArg::Type(hir_ty)) => {
                    let unambig = hir_ty.as_unambig_ty();
                    if matches!(unambig.kind, rustc_hir::TyKind::Infer(_)) {
                        if allow_inferred {
                            out.push(GenericArg::from(Ty::new_param(
                                tcx,
                                param.index,
                                param.name,
                            )));
                        } else {
                            return None;
                        }
                    } else if let Some(ty) = lower_hir_ty(tcx, unambig) {
                        out.push(GenericArg::from(ty));
                    } else if allow_inferred {
                        out.push(GenericArg::from(Ty::new_param(tcx, param.index, param.name)));
                    } else {
                        return None;
                    }
                }
                Some(rustc_hir::GenericArg::Infer(_)) if allow_inferred => {
                    out.push(GenericArg::from(Ty::new_param(tcx, param.index, param.name)));
                }
                None if has_default => {
                    let prefix = tcx.mk_args(out);
                    let default_ty = tcx
                        .type_of(param.def_id)
                        .instantiate(tcx, prefix)
                        .skip_normalization();
                    out.push(GenericArg::from(default_ty));
                }
                None if allow_inferred => {
                    out.push(GenericArg::from(Ty::new_param(tcx, param.index, param.name)));
                }
                _ => return None,
            },
            ty::GenericParamDefKind::Const { .. } => {
                if matches!(
                    iter.peek(),
                    Some(rustc_hir::GenericArg::Const(_) | rustc_hir::GenericArg::Infer(_))
                ) {
                    let _ = iter.next();
                }
                if allow_inferred {
                    out.push(GenericArg::from(ty::Const::new_param(
                        tcx,
                        ty::ParamConst::new(param.index, param.name),
                    )));
                } else {
                    return None;
                }
            }
        }
    }
    Some(())
}

/// Unify an inherent `impl`'s `Self` type against a concrete receiver type
/// `recv_ty`, returning the `impl`'s generic arguments (falling back to
/// symbolic parameter placeholders for any unconstrained impl parameter).
pub fn unify_inherent_impl_args<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ty::ParamEnv<'tcx>,
    impl_did: DefId,
    recv_ty: Ty<'tcx>,
) -> Option<Vec<GenericArg<'tcx>>> {
    if recv_ty.has_infer() {
        return None;
    }
    let raw_self = type_of(tcx, impl_did);
    let infcx = tcx.infer_ctxt().build(TypingMode::non_body_analysis());
    let fresh = infcx.fresh_args_for_item(rustc_span::DUMMY_SP, impl_did);
    let inst_self = EarlyBinder::bind(tcx, raw_self)
        .instantiate(tcx, fresh)
        .skip_normalization();
    let ocx = ObligationCtxt::new(&infcx);
    ocx.eq(&ObligationCause::dummy(), env, inst_self, recv_ty)
        .ok()?;
    let resolved = infcx.resolve_vars_if_possible(fresh);
    let gens = tcx.generics_of(impl_did);
    let mut out = Vec::with_capacity(gens.own_params.len());
    for (param, arg) in gens.own_params.iter().zip(resolved.iter()) {
        match arg.kind() {
            ty::GenericArgKind::Lifetime(_) => {
                out.push(GenericArg::from(tcx.lifetimes.re_erased));
            }
            ty::GenericArgKind::Type(t) => {
                if matches!(t.kind(), TyKind::Infer(_)) {
                    out.push(GenericArg::from(Ty::new_param(tcx, param.index, param.name)));
                } else if t.has_infer() {
                    return None;
                } else {
                    out.push(GenericArg::from(t));
                }
            }
            ty::GenericArgKind::Const(c) => {
                if matches!(c.kind(), ty::ConstKind::Infer(_)) {
                    out.push(GenericArg::from(ty::Const::new_param(
                        tcx,
                        ty::ParamConst::new(param.index, param.name),
                    )));
                } else if c.has_infer() {
                    return None;
                } else {
                    out.push(GenericArg::from(c));
                }
            }
        }
    }
    Some(out)
}

/// Normalize `<ty as du_t3_core::Eval>::__DttEvalOut` in `param_env`, returning
/// `None` if evaluation fails, references an error, or stays unnormalized.
pub fn eval_normalize<'tcx>(
    tcx: TyCtxt<'tcx>,
    eval_out_assoc: DefId,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    if ty.has_infer() {
        return None;
    }
    let proj = new_projection(tcx, eval_out_assoc, ty);
    let norm = normalize_ty(tcx, param_env, proj)?;
    if norm == proj || norm.references_error() || as_projection(norm).is_some() {
        None
    } else {
        Some(norm)
    }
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

/// Return every trait `DefId` across the local crate (including private local
/// modules) and every linked upstream crate.
pub fn all_traits_in_crate_graph(tcx: TyCtxt<'_>) -> Vec<DefId> {
    let mut out = Vec::new();
    for item_id in tcx.hir_crate_items(()).free_items() {
        let did = item_id.owner_id.to_def_id();
        if tcx.def_kind(did) == DefKind::Trait {
            out.push(did);
        }
    }
    for &cnum in tcx.crates(()) {
        out.extend_from_slice(tcx.traits(cnum));
    }
    out
}

/// Return the direct supertrait `DefId`s explicitly declared on `trait_did`.
///
/// For local traits, reads resolved `GenericBound::Trait` paths directly from
/// HIR so mutually recursive `__CanCall` supertrait cycles (`Ping <-> Pong`)
/// never trigger rustc's fatal `E0391` query cycle before SCT runs.
pub fn explicit_supertrait_def_ids(tcx: TyCtxt<'_>, trait_did: DefId) -> Vec<DefId> {
    if let Some(local_id) = trait_did.as_local() {
        let item = tcx.hir_expect_item(local_id);
        if let ItemKind::Trait { bounds, .. } = item.kind {
            let mut out = Vec::new();
            for bound in bounds {
                if let rustc_hir::GenericBound::Trait(poly) = bound {
                    if let Some(did) = poly.trait_ref.path.res.opt_def_id() {
                        out.push(did);
                    }
                }
            }
            return out;
        }
    }
    tcx.explicit_super_clauses_of(trait_did)
        .iter_identity_copied()
        .filter_map(|item| {
            let (clause, _) = item.skip_normalization();
            let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                return None;
            };
            Some(tp.def_id())
        })
        .collect()
}

/// Look up the type RHS and span of an associated `type Name = Rhs;` inside an
/// impl by its trait associated-item `DefId`.
pub fn impl_assoc_type_by_def<'tcx>(
    tcx: TyCtxt<'tcx>,
    impl_def_id: DefId,
    trait_item_def_id: DefId,
) -> Option<(DefId, Ty<'tcx>, Span)> {
    let item = tcx
        .associated_items(impl_def_id)
        .in_definition_order()
        .find(|i| {
            i.trait_item_def_id() == Some(trait_item_def_id)
                && matches!(i.kind, ty::AssocKind::Type { .. })
        })?;
    let ty = type_of(tcx, item.def_id);
    let span = tcx.def_span(item.def_id);
    Some((item.def_id, ty, span))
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
    if predicate.has_infer() {
        return CheckVerdict::OkOrAmbig;
    }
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

/// Construct a `ty::Clause<'tcx>` from an unquantified `ty::ClauseKind<'tcx>`.
pub fn mk_clause<'tcx>(tcx: TyCtxt<'tcx>, kind: ty::ClauseKind<'tcx>) -> ty::Clause<'tcx> {
    tcx.mk_predicate(ty::Binder::dummy(ty::PredicateKind::Clause(kind)))
        .expect_clause()
}

/// Construct a `Target: 'r` type-outlives `ty::Clause<'tcx>`.
pub fn mk_type_outlives_clause<'tcx>(
    tcx: TyCtxt<'tcx>,
    target: Ty<'tcx>,
    region: ty::Region<'tcx>,
) -> ty::Clause<'tcx> {
    mk_clause(
        tcx,
        ty::ClauseKind::TypeOutlives(ty::OutlivesClause(target, region)),
    )
}

/// Whether `predicate` is definitely proven (`must_apply_modulo_regions`) in
/// `param_env` by rustc's trait solver.
pub fn predicate_must_hold<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    predicate: ty::Predicate<'tcx>,
) -> bool {
    if predicate.has_infer() {
        return false;
    }
    let infcx = tcx.infer_ctxt().build(TypingMode::non_body_analysis());
    let obligation = Obligation::new(tcx, ObligationCause::dummy(), param_env, predicate);
    matches!(
        infcx.evaluate_obligation(&obligation),
        Ok(res) if res.must_apply_modulo_regions()
    )
}

/// Transitively elaborate all supertrait / outlives clauses implied by
/// `clauses`.
pub fn elaborate_clauses<'tcx>(
    tcx: TyCtxt<'tcx>,
    clauses: impl IntoIterator<Item = ty::Clause<'tcx>>,
) -> Vec<ty::Clause<'tcx>> {
    elaborate(tcx, clauses).collect()
}

/// Build a `ParamEnv` containing `clauses` and all of their transitively
/// elaborated supertrait clauses.
pub fn elaborated_param_env<'tcx>(
    tcx: TyCtxt<'tcx>,
    clauses: impl IntoIterator<Item = ty::Clause<'tcx>>,
) -> ty::ParamEnv<'tcx> {
    let all = elaborate_clauses(tcx, clauses);
    ty::ParamEnv::new(tcx.mk_clauses_from_iter(all.into_iter()))
}

/// If `trait_ref` matches **exactly one** concrete (non-blanket) `impl` of
/// `trait_ref.def_id` whose generic parameters all resolve through unification
/// with `trait_ref`, return that impl's instantiated `explicit_predicates_of`.
pub fn unique_impl_obligations<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
) -> Option<Vec<ty::Clause<'tcx>>> {
    if trait_ref.has_infer() {
        return None;
    }

    let mut matched: Option<Vec<ty::Clause<'tcx>>> = None;
    for impl_did in tcx.all_impls(trait_ref.def_id) {
        let raw_tr = impl_trait_ref(tcx, impl_did);
        if matches!(raw_tr.self_ty().kind(), TyKind::Param(_)) {
            continue;
        }
        let infcx = tcx.infer_ctxt().build(TypingMode::non_body_analysis());
        let args = infcx.fresh_args_for_item(rustc_span::DUMMY_SP, impl_did);
        let inst_tr = EarlyBinder::bind(tcx, raw_tr)
            .instantiate(tcx, args)
            .skip_normalization();
        let ocx = ObligationCtxt::new(&infcx);
        if ocx
            .eq(&ObligationCause::dummy(), param_env, inst_tr, trait_ref)
            .is_err()
        {
            continue;
        }
        let resolved_args = infcx.resolve_vars_if_possible(args);
        if resolved_args.has_infer_types() {
            return None;
        }
        let mut obligs = Vec::new();
        for (clause, _) in explicit_predicates_of(tcx, impl_did) {
            let inst = EarlyBinder::bind(tcx, clause)
                .instantiate(tcx, resolved_args)
                .skip_normalization();
            if inst.has_infer_types() {
                return None;
            }
            obligs.push(inst);
        }
        if matched.is_some() {
            return None;
        }
        matched = Some(obligs);
    }
    matched
}

/// Normalize `ty` as far as possible in `param_env` using `ObligationCtxt`.
///
/// Returns `None` when `ty` already contains an inference variable or when
/// normalization fails, overflows, or would leak an unresolved inference
/// variable out of this fresh `InfCx`.
pub fn normalize_ty<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    if ty.has_infer() {
        return None;
    }
    let infcx = tcx.infer_ctxt().build(TypingMode::non_body_analysis());
    let ocx = ObligationCtxt::new(&infcx);
    let normalized = ocx.normalize(&ObligationCause::dummy(), param_env, Unnormalized::new(ty));
    let errs = ocx.try_evaluate_obligations();
    if !errs.no_errors() {
        return None;
    }
    let resolved = infcx.resolve_vars_if_possible(normalized);
    if resolved.has_infer() {
        None
    } else {
        Some(resolved)
    }
}

/// Normalize `ty` for display-only hover/inlay output, skipping nested
/// projection graphs whose solver normalization can expand exponentially.
pub fn normalize_ty_for_display<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    if ty.has_infer() || ty.references_error() {
        return None;
    }
    if !ty.has_aliases() {
        return Some(ty);
    }
    let mut aliases = 0usize;
    for sub in ty.walk() {
        if let GenericArgKind::Type(sub_ty) = sub.kind() {
            if matches!(sub_ty.kind(), TyKind::Alias(..)) {
                aliases += 1;
                if aliases > 1 {
                    return None;
                }
            }
        }
    }
    normalize_ty(tcx, param_env, ty)
}

/// Construct rustc's standard `AnnotateSnippetEmitter` for wrapping inside
/// `DttEmitter`.
pub fn make_snippet_emitter(color: ColorConfig, sm: Arc<SourceMap>) -> AnnotateSnippetEmitter {
    AnnotateSnippetEmitter::new(stderr_destination(color)).sm(Some(sm))
}

/// Construct an `AnnotateSnippetEmitter` that discards all rendered text while
/// still carrying the `SourceMap` needed to resolve spans.
///
/// Used by [`crate::run_collecting`] so in-process library calls never write to
/// stdout/stderr, while `DttEmitter` still records structured diagnostics.
pub fn make_silent_snippet_emitter(sm: Arc<SourceMap>) -> AnnotateSnippetEmitter {
    let writer: Box<dyn std::io::Write + Send> = Box::new(std::io::sink());
    let destination: Destination = AutoStream::new(writer, ColorChoice::Never);
    AnnotateSnippetEmitter::new(destination).sm(Some(sm))
}

/// Shared in-memory byte writer feeding [`make_capturing_snippet_emitter`].
struct SharedBufWriter(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for SharedBufWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Build a plain-text snippet emitter writing into `buf`, so in-process
/// queries capture full Fluent-translated `rustc` error messages (codes,
/// spans, and snippets) without touching stderr.
pub fn make_capturing_snippet_emitter(
    sm: Arc<SourceMap>,
    buf: Arc<std::sync::Mutex<Vec<u8>>>,
) -> AnnotateSnippetEmitter {
    let writer: Box<dyn std::io::Write + Send> = Box::new(SharedBufWriter(buf));
    let destination: Destination = AutoStream::new(writer, ColorChoice::Never);
    AnnotateSnippetEmitter::new(destination).sm(Some(sm))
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

/// Extend a hole's identifier span leftwards to include its leading `?` token.
///
/// On stable Rust, `proc_macro2::Span::join` returns `None`, so `du-t3-macros`
/// falls back to the identifier's span (`name`) without the preceding `?`.
/// Extending to `?` through rustc's `SourceMap` ensures diagnostics, LSP
/// ranges, and `fill_holes` splices always cover the full `?name` surface token
/// identically on both stable and bootstrap builds.
pub fn hole_surface_span(tcx: TyCtxt<'_>, span: rustc_span::Span) -> rustc_span::Span {
    let sm = tcx.sess.source_map();
    if sm
        .span_to_snippet(span)
        .is_ok_and(|snippet| snippet.starts_with('?'))
    {
        return span;
    }
    let Ok(prev) = sm.span_to_prev_source(span) else {
        return span;
    };
    let trimmed = prev.trim_end_matches(|c: char| c.is_ascii_whitespace());
    if !trimmed.ends_with('?') {
        return span;
    }
    let delta = (prev.len() - trimmed.len() + 1) as u32;
    span.with_lo(rustc_span::BytePos(span.lo().0.saturating_sub(delta)))
}

/// Pretty-print a `Ty<'tcx>` in clean DTT surface notation.
pub use crate::pretty::pretty_ty as format_dtt_ty;

/// Render a `DefId` path stripped of internal ABI segments.
pub use crate::pretty::clean_def_path;
