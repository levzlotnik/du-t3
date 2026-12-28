//! Structured DTT pretty printer translating lowered `rustc` `Ty<'tcx>` and
//! `TraitRef<'tcx>` values back into clean surface DTT syntax using
//! [`Program`] `DefId`s and [`ExprKind`] tags (zero string-based analysis and
//! zero string fallbacks).
//!
//! Folding rules:
//! - Named typed holes (`ExprKind::Hole`) render as `?name`.
//! - `du_t3::std::TNat` / `TFin` / `TList` / `TVec` chains (matched strictly by
//!   `StdDefs` `DefId`s) fold into `TNat::lit!(n)`, `TFin::lit!(i below n)`,
//!   `TList::lit![T; ...]`, and `TVec::lit![T; ...]`.
//! - `<Fn<...> as HasEval>::__NF` projections (matched by
//!   `KernelDefs::nf_assoc` + `ExprKind::ZfnApp` / `PiApp`) render as
//!   `Fn<...>`.
//! - `<V as Dom::intro::Intro<...>>::Idx` projections (matched by
//!   `Program::intro_to_domain`) render as `V::Idx`.
//! - `ComputeBlock` `let`-binding projections (matched by
//!   `Program::compute_block_to_block` / `capture_to_block`) render as their
//!   local binding name.
//! - `_match_k::Input` projections (matched by `Program::match_input_to_match`)
//!   render as their surface parameter name (`__Self` → `Self`).

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    self, GenericArg, GenericArgKind, Ty, TyCtxt, TyKind, TypeVisitableExt,
};

use crate::compat;
use crate::program::{DomainRef, ExprKind, Program, StdDefs};

const ABI_SEGMENTS: [&str; 5] = [
    "::elim::small::",
    "::intro::",
    "::formation::",
    "::elim::",
    "::conv::",
];

/// Strip the internal uniform-ABI submodule segments from a formatted Rust
/// path string.
fn strip_abi_segments(raw: &str) -> String {
    let mut out = raw.to_string();
    for segment in ABI_SEGMENTS {
        out = out.replace(segment, "::");
    }
    out
}

/// Render a `DefId` path stripped of internal `{formation, intro, elim, conv}`
/// segments.
pub fn clean_def_path(tcx: TyCtxt<'_>, def_id: DefId) -> String {
    strip_abi_segments(&tcx.def_path_str(def_id))
}

/// Rendering options controlling surface folding behavior.
#[derive(Copy, Clone)]
struct RenderOpts {
    /// Whether closed `du_t3::std` chains fold into `lit!` forms.
    fold_literals: bool,
}

/// Default folding render options.
const FOLD_OPTS: RenderOpts = RenderOpts {
    fold_literals: true,
};

/// Structural render options preserving constructor chains like `Succ<Zero>`.
const STRUCTURAL_OPTS: RenderOpts = RenderOpts {
    fold_literals: false,
};

/// Format a slice of `GenericArg<'tcx>`, preserving lifetimes first and
/// skipping erased regions.
fn render_args<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    opts: RenderOpts,
    args: &[GenericArg<'tcx>],
) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg.kind() {
            GenericArgKind::Lifetime(r) => {
                if !r.is_erased() {
                    let s = r.to_string();
                    if !s.is_empty() && s != "'_" {
                        out.push(s);
                    }
                }
            }
            GenericArgKind::Type(t) => out.push(pretty_ty_with(tcx, prog, t, opts)),
            GenericArgKind::Const(c) => out.push(c.to_string()),
        }
    }
    out
}

/// Fold a closed `du_t3::std::TNat` Peano chain strictly by `StdDefs` `DefId`s.
fn tnat_depth<'tcx>(std: &StdDefs, ty: Ty<'tcx>) -> Option<usize> {
    let TyKind::Adt(adt, args) = ty.kind() else {
        return None;
    };
    let did = adt.did();
    if did == std.tnat_zero {
        Some(0)
    } else if did == std.tnat_succ {
        let inner = args.types().next()?;
        Some(tnat_depth(std, inner)? + 1)
    } else {
        None
    }
}

/// Fold a closed `du_t3::std::TFin` index into `(index, bound)` strictly by
/// `StdDefs` `DefId`s.
fn tfin_value<'tcx>(std: &StdDefs, ty: Ty<'tcx>) -> Option<(usize, usize)> {
    let TyKind::Adt(adt, args) = ty.kind() else {
        return None;
    };
    let did = adt.did();
    if did == std.tfin_fzero {
        let k = args.types().next()?;
        Some((0, tnat_depth(std, k)? + 1))
    } else if did == std.tfin_fsucc {
        let inner = args.types().next()?;
        let (i, n) = tfin_value(std, inner)?;
        Some((i + 1, n + 1))
    } else {
        None
    }
}

/// Collect a closed `du_t3::std::TList` chain strictly by `StdDefs` `DefId`s.
fn tlist_chain<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    opts: RenderOpts,
    std: &StdDefs,
    ty: Ty<'tcx>,
) -> Option<(Ty<'tcx>, Vec<String>)> {
    let TyKind::Adt(adt, args) = ty.kind() else {
        return None;
    };
    let did = adt.did();
    if did == std.tlist_nil {
        let elem = args.types().next()?;
        Some((elem, Vec::new()))
    } else if did == std.tlist_cons {
        let mut types = args.types();
        let elem = types.next()?;
        let head = types.next()?;
        let tail = types.next()?;
        let (base, mut elems) = tlist_chain(tcx, prog, opts, std, tail)?;
        if base != elem {
            return None;
        }
        elems.insert(0, pretty_ty_with(tcx, prog, head, opts));
        Some((elem, elems))
    } else {
        None
    }
}

/// Collect a closed `du_t3::std::TVec` chain strictly by `StdDefs` `DefId`s.
fn tvec_chain<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    opts: RenderOpts,
    std: &StdDefs,
    ty: Ty<'tcx>,
) -> Option<(Ty<'tcx>, Vec<String>)> {
    let TyKind::Adt(adt, args) = ty.kind() else {
        return None;
    };
    let did = adt.did();
    if did == std.tvec_vnil {
        let elem = args.types().next()?;
        Some((elem, Vec::new()))
    } else if did == std.tvec_vcons {
        let mut types = args.types();
        let elem = types.next()?;
        let head = types.next()?;
        let tail = types.next()?;
        let (base, mut elems) = tvec_chain(tcx, prog, opts, std, tail)?;
        if base != elem {
            return None;
        }
        elems.insert(0, pretty_ty_with(tcx, prog, head, opts));
        Some((elem, elems))
    } else {
        None
    }
}

/// Render a generic `Path<Args...>` with lifetimes first.
fn generic_path<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    opts: RenderOpts,
    path: &str,
    args: &[GenericArg<'tcx>],
) -> String {
    let rendered = render_args(tcx, prog, opts, args);
    if rendered.is_empty() {
        path.to_string()
    } else {
        format!("{path}<{}>", rendered.join(", "))
    }
}

/// Render a `TyKind::Alias` structurally using `Program` `DefId` tables.
fn pretty_alias<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    opts: RenderOpts,
    alias: &ty::AliasTy<'tcx>,
) -> String {
    match alias.kind {
        ty::AliasTyKind::Projection { def_id } => {
            let assoc = tcx.item_name(def_id);
            let trait_id = tcx.parent(def_id);

            if def_id == prog.kernel.nf_assoc {
                if let TyKind::Adt(self_adt, self_args) = alias.self_ty().kind() {
                    if let Some(&zid) = prog.app_struct_to_zfn.get(&self_adt.did()) {
                        return generic_path(
                            tcx,
                            prog,
                            opts,
                            &clean_def_path(tcx, prog.zfn_display_def_id(zid)),
                            self_args.as_slice(),
                        );
                    }
                    if let Some(entry) = prog.exprs.get(&self_adt.did()) {
                        if let ExprKind::PiApp(app) = &entry.kind {
                            let fn_path = clean_def_path(tcx, app.sig.mod_id.0);
                            return generic_path(tcx, prog, opts, &fn_path, self_args.as_slice());
                        }
                    }
                }
                return pretty_ty_with(tcx, prog, alias.self_ty(), opts);
            }

            if matches!(
                alias.self_ty().kind(),
                TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator
            ) {
                if let Some(parent_mod) = tcx.opt_parent(trait_id) {
                    if let Some(zfn) = prog.zfns.get(&crate::program::ZfnId(parent_mod)) {
                        return generic_path(
                            tcx,
                            prog,
                            opts,
                            &clean_def_path(tcx, zfn.display_def_id()),
                            &alias.args.as_slice()[1..],
                        );
                    }
                }
            }

            if prog.intro_to_domain.contains_key(&trait_id)
                || prog.elim_to_domain.contains_key(&trait_id)
            {
                return format!(
                    "{}::{}",
                    pretty_ty_with(tcx, prog, alias.self_ty(), opts),
                    assoc
                );
            }

            if let Some(&bid) = prog.compute_block_to_block.get(&trait_id) {
                if prog.blocks.get(&bid).is_some_and(|b| b.return_assoc != def_id) {
                    return assoc.as_str().to_string();
                }
            }
            if prog.capture_to_block.contains_key(&trait_id) {
                return assoc.as_str().to_string();
            }

            if prog.match_input_to_match.contains_key(&trait_id) {
                let name = assoc.as_str();
                return if name == "__Self" {
                    "Self".to_string()
                } else {
                    name.to_string()
                };
            }

            let trait_ref = ty::TraitRef::new_from_args(tcx, trait_id, alias.args);
            format!(
                "<{} as {}>::{}",
                pretty_ty_with(tcx, prog, alias.self_ty(), opts),
                pretty_trait_ref_with(tcx, prog, opts, trait_ref),
                assoc
            )
        }
        ty::AliasTyKind::Inherent { def_id }
        | ty::AliasTyKind::Free { def_id }
        | ty::AliasTyKind::Opaque { def_id } => {
            generic_path(tcx, prog, opts, &clean_def_path(tcx, def_id), alias.args.as_slice())
        }
    }
}

/// Render one `Ty<'tcx>` structurally in clean surface DTT syntax using `opts`.
fn pretty_ty_with<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
    opts: RenderOpts,
) -> String {
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            let did = adt.did();
            if let Some(ExprKind::Hole(h)) = prog.exprs.get(&did).map(|e| &e.kind) {
                return format!("?{}", h.name.as_str());
            }
            if opts.fold_literals {
                if let Some(std) = &prog.std_defs {
                    if did == std.tnat_zero {
                        return format!("{}::Zero", clean_def_path(tcx, std.tnat.0));
                    }
                    if did == std.tnat_succ {
                        let prefix = clean_def_path(tcx, std.tnat.0);
                        if let Some(depth) = tnat_depth(std, ty) {
                            return format!("{prefix}::lit!({depth})");
                        }
                        if let Some(inner) = args.types().next() {
                            return format!(
                                "{prefix}::Succ<{}>",
                                pretty_ty_with(tcx, prog, inner, opts)
                            );
                        }
                    }
                    if did == std.tfin_fzero || did == std.tfin_fsucc {
                        let prefix = clean_def_path(tcx, std.tfin.0);
                        if let Some((index, bound)) = tfin_value(std, ty) {
                            return format!("{prefix}::lit!({index} below {bound})");
                        }
                    }
                    if did == std.tlist_nil {
                        if let Some(elem) = args.types().next() {
                            return format!(
                                "{}::Nil<{}>",
                                clean_def_path(tcx, std.tlist.0),
                                pretty_ty_with(tcx, prog, elem, opts)
                            );
                        }
                    }
                    if did == std.tlist_cons {
                        if let Some((elem, elems)) = tlist_chain(tcx, prog, opts, std, ty) {
                            if !elems.is_empty() {
                                return format!(
                                    "{}::lit![{}; {}]",
                                    clean_def_path(tcx, std.tlist.0),
                                    pretty_ty_with(tcx, prog, elem, opts),
                                    elems.join(", ")
                                );
                            }
                        }
                    }
                    if did == std.tvec_vnil {
                        if let Some(elem) = args.types().next() {
                            return format!(
                                "{}::VNil<{}>",
                                clean_def_path(tcx, std.tvec.0),
                                pretty_ty_with(tcx, prog, elem, opts)
                            );
                        }
                    }
                    if did == std.tvec_vcons {
                        if let Some((elem, elems)) = tvec_chain(tcx, prog, opts, std, ty) {
                            if !elems.is_empty() {
                                return format!(
                                    "{}::lit![{}; {}]",
                                    clean_def_path(tcx, std.tvec.0),
                                    pretty_ty_with(tcx, prog, elem, opts),
                                    elems.join(", ")
                                );
                            }
                        }
                    }
                }
            }
            let display_did = prog
                .app_struct_to_zfn
                .get(&did)
                .map(|&zid| prog.zfn_display_def_id(zid))
                .unwrap_or(did);
            generic_path(
                tcx,
                prog,
                opts,
                &clean_def_path(tcx, display_did),
                args.as_slice(),
            )
        }
        TyKind::Alias(_, alias) => pretty_alias(tcx, prog, opts, alias),
        TyKind::Param(p) => {
            if p.name.as_str() == "__Self" {
                "Self".to_string()
            } else {
                p.name.as_str().to_string()
            }
        }
        TyKind::Bool => "bool".to_string(),
        TyKind::Char => "char".to_string(),
        TyKind::Int(i) => i.name_str().to_string(),
        TyKind::Uint(u) => u.name_str().to_string(),
        TyKind::Float(f) => f.name_str().to_string(),
        TyKind::Str => "str".to_string(),
        TyKind::Never => "!".to_string(),
        TyKind::Tuple(elems) => {
            if elems.is_empty() {
                "()".to_string()
            } else if elems.len() == 1 {
                format!("({},)", pretty_ty_with(tcx, prog, elems[0], opts))
            } else {
                let parts: Vec<String> = elems
                    .iter()
                    .map(|e| pretty_ty_with(tcx, prog, e, opts))
                    .collect();
                format!("({})", parts.join(", "))
            }
        }
        TyKind::Slice(elem) => format!("[{}]", pretty_ty_with(tcx, prog, *elem, opts)),
        TyKind::Array(elem, len) => {
            format!("[{}; {}]", pretty_ty_with(tcx, prog, *elem, opts), len)
        }
        TyKind::Ref(region, inner, mutbl) => {
            let r = if region.is_erased() {
                String::new()
            } else {
                let s = region.to_string();
                if s.is_empty() || s == "'_" {
                    String::new()
                } else {
                    format!("{s} ")
                }
            };
            let m = if mutbl.is_mut() { "mut " } else { "" };
            format!("&{r}{m}{}", pretty_ty_with(tcx, prog, *inner, opts))
        }
        TyKind::RawPtr(inner, mutbl) => {
            let kw = if mutbl.is_mut() { "mut" } else { "const" };
            format!("*{kw} {}", pretty_ty_with(tcx, prog, *inner, opts))
        }
        TyKind::FnPtr(sig_tys, hdr) => {
            let sig = sig_tys.skip_binder();
            let inputs: Vec<String> = sig
                .inputs()
                .iter()
                .map(|&t| pretty_ty_with(tcx, prog, t, opts))
                .collect();
            let prefix = if hdr.safety().is_unsafe() {
                "unsafe fn"
            } else {
                "fn"
            };
            let out = sig.output();
            if out.is_unit() {
                format!("{prefix}({})", inputs.join(", "))
            } else {
                format!(
                    "{prefix}({}) -> {}",
                    inputs.join(", "),
                    pretty_ty_with(tcx, prog, out, opts)
                )
            }
        }
        TyKind::Foreign(did) => clean_def_path(tcx, *did),
        TyKind::FnDef(did, args) => {
            generic_path(
                tcx,
                prog,
                opts,
                &clean_def_path(tcx, *did),
                args.skip_binder().as_slice(),
            )
        }
        TyKind::Dynamic(preds, region) => {
            let mut parts: Vec<String> = preds
                .iter()
                .map(|p| match p.skip_binder() {
                    ty::ExistentialPredicate::Trait(et) => {
                        let path = clean_def_path(tcx, et.def_id);
                        generic_path(tcx, prog, opts, &path, et.args.as_slice())
                    }
                    ty::ExistentialPredicate::Projection(ep) => {
                        let assoc = tcx.item_name(ep.def_id);
                        match ep.term.as_type() {
                            Some(t) => {
                                format!("{assoc} = {}", pretty_ty_with(tcx, prog, t, opts))
                            }
                            None => format!("{assoc} = {}", ep.term),
                        }
                    }
                    ty::ExistentialPredicate::AutoTrait(did) => clean_def_path(tcx, did),
                })
                .collect();
            if !region.is_erased() {
                let rs = region.to_string();
                if !rs.is_empty() && rs != "'_" {
                    parts.push(rs);
                }
            }
            format!("dyn {}", parts.join(" + "))
        }
        TyKind::Bound(_, _)
        | TyKind::Placeholder(_)
        | TyKind::Infer(_)
        | TyKind::Error(_)
        | TyKind::Closure(_, _)
        | TyKind::Coroutine(_, _)
        | TyKind::CoroutineWitness(_, _)
        | TyKind::CoroutineClosure(_, _)
        | TyKind::Pat(_, _)
        | TyKind::UnsafeBinder(_) => ty.to_string(),
    }
}

/// Render one `Ty<'tcx>` structurally in clean surface DTT syntax.
pub fn pretty_ty<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, ty: Ty<'tcx>) -> String {
    pretty_ty_with(tcx, prog, ty, FOLD_OPTS)
}

/// Render one `Ty<'tcx>` structurally without folding closed constructor
/// chains into `lit!` forms.
pub fn pretty_ty_structural<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
) -> String {
    pretty_ty_with(tcx, prog, ty, STRUCTURAL_OPTS)
}

/// Maximum recursive `zstruct` unfolding depth before falling back to plain
/// structural rendering.
const MAX_ZSTRUCT_UNFOLD_DEPTH: usize = 8;

/// Render a normalized type, unfolding `zstruct` data carriers into
/// `Dom { Field = Value, ... }` records using `Program` `DefId` tables.
pub fn pretty_normal_ty<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> String {
    pretty_normal_ty_at(tcx, prog, param_env, ty, 0)
}

/// Render `ty` at unfold recursion depth `depth`.
fn pretty_normal_ty_at<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
    depth: usize,
) -> String {
    let normalized = compat::normalize_ty_for_display(tcx, param_env, ty).unwrap_or(ty);
    if depth < MAX_ZSTRUCT_UNFOLD_DEPTH {
        if let Some(unfolded) =
            unfold_zstruct_data(tcx, prog, param_env, normalized, depth)
        {
            return unfolded;
        }
    }
    pretty_ty_with(tcx, prog, normalized, FOLD_OPTS)
}

/// Unfold a `zstruct` `Dom::Data<..., I>` carrier into `Dom { Field = Value }`.
fn unfold_zstruct_data<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
    depth: usize,
) -> Option<String> {
    let TyKind::Adt(adt, args) = ty.kind() else {
        return None;
    };
    let sid = *prog.data_to_zstruct.get(&adt.did())?;
    let zs = prog.zstructs.get(&sid)?;
    let witness = args.types().last()?;
    let iface_args = if let Some(trait_ref) = prog
        .struct_lits
        .values()
        .find(|sl| {
            matches!(
                sl.iface_trait_ref.self_ty().kind(),
                TyKind::Adt(carrier, _)
                    if matches!(witness.kind(), TyKind::Adt(w, _) if w.did() == carrier.did())
            )
        })
        .map(|sl| sl.iface_trait_ref.args)
    {
        trait_ref
    } else {
        let mut all = Vec::with_capacity(args.len());
        all.push(GenericArg::from(witness));
        all.extend(args.iter().take(args.len().saturating_sub(1)));
        tcx.mk_args(&all)
    };

    let mut fields = Vec::new();
    for item in &zs.items {
        if !matches!(item.kind, ty::AssocKind::Type { .. })
            || !tcx.generics_of(item.def_id).own_params.is_empty()
        {
            continue;
        }
        let projection = Ty::new_projection_from_args(
            tcx,
            ty::IsRigid::No,
            item.def_id,
            iface_args,
        );
        let mut field_ty =
            compat::normalize_ty_for_display(tcx, param_env, projection).unwrap_or(projection);
        if field_ty == projection
            || field_ty.references_error()
            || compat::as_projection(field_ty).is_some()
        {
            if let Some(evaluated) =
                compat::eval_normalize(tcx, prog.kernel.nf_assoc, param_env, projection)
            {
                field_ty = evaluated;
            }
        }
        if !field_ty.references_error() {
            if let Some(evaluated) =
                compat::eval_normalize(tcx, prog.kernel.nf_assoc, param_env, field_ty)
            {
                field_ty = evaluated;
            }
        }
        let rendered = if field_ty.references_error() {
            "?".to_string()
        } else {
            pretty_normal_ty_at(tcx, prog, param_env, field_ty, depth + 1)
        };
        fields.push(format!("{} = {}", item.name, rendered));
    }
    let dom_path = clean_def_path(tcx, zs.id.0);
    if fields.is_empty() {
        Some(format!("{dom_path} {{}}"))
    } else {
        Some(format!("{dom_path} {{ {} }}", fields.join(", ")))
    }
}

/// Render a `TraitRef<'tcx>` using `opts`, excluding `Self` and preserving
/// leading lifetimes.
fn pretty_trait_ref_with<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    opts: RenderOpts,
    tr: ty::TraitRef<'tcx>,
) -> String {
    let path = clean_def_path(tcx, tr.def_id);
    let args = render_args(tcx, prog, opts, &tr.args.as_slice()[1..]);
    if args.is_empty() {
        path
    } else {
        format!("{path}<{}>", args.join(", "))
    }
}

/// Render a `TraitRef<'tcx>` as `Path<Args...>`, excluding `Self` and
/// preserving leading lifetimes.
pub fn pretty_trait_ref<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    tr: ty::TraitRef<'tcx>,
) -> String {
    pretty_trait_ref_with(tcx, prog, FOLD_OPTS, tr)
}

/// Render a `TraitRef<'tcx>` structurally without literal folding.
pub fn pretty_trait_ref_structural<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    tr: ty::TraitRef<'tcx>,
) -> String {
    pretty_trait_ref_with(tcx, prog, STRUCTURAL_OPTS, tr)
}

/// Render a domain's `AsType` former as the surface `<Domain>::Value<...>`
/// judgement, using `Program` `DefId` tables to identify the domain and its
/// leading parameter arguments. Returns `None` when `ty` is not a domain
/// `AsType` ADT.
pub fn pretty_domain_value_of_as_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
) -> Option<String> {
    let TyKind::Adt(adt, args) = ty.kind() else {
        return None;
    };
    let dom_id = *prog.as_type_to_domain.get(&adt.did())?;
    let value_trait = match prog.domain(dom_id)? {
        DomainRef::Zenum(z) => z.canonical_trait,
        DomainRef::Zstruct(s) => s.canonical_trait,
        DomainRef::DeclZfn(d) => d.canonical_trait,
    };
    let arity = tcx
        .generics_of(value_trait)
        .own_params
        .len()
        .saturating_sub(1);
    let prefix = args.as_slice().get(..arity.min(args.len()))?;
    Some(generic_path(
        tcx,
        prog,
        FOLD_OPTS,
        &clean_def_path(tcx, value_trait),
        prefix,
    ))
}
