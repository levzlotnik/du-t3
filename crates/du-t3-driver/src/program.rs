//! Phase 1 — Eager collection of the crate's DTT world (`TyCtxt<'tcx>` →
//! `Program<'tcx>`) using the self-hosted `du_t3_core::Dtt::IsDtt` discovery
//! trait (re-exported as `du_t3::Dtt::IsDtt`).

#![allow(dead_code)]

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_middle::ty::{self, GenericArg, Ty, TyCtxt, TyKind};
use rustc_span::{Span, Symbol};

use crate::compat;

/// Fixed `DefId`s of the `du_t3_core` kernel traits and `Dtt::MetaKind` tags.
#[derive(Clone, Debug)]
pub struct KernelDefs {
    /// Crate number of the kernel crate (`du_t3_core`, or the `du_t3` facade
    /// when only the facade is linked).
    pub kernel_crate: CrateNum,
    /// `du_t3_core::Type` (re-exported as `du_t3::Type`).
    pub type_trait: DefId,
    /// `du_t3_core::InferType` (re-exported as `du_t3::InferType`).
    pub infer_type: DefId,
    /// `du_t3_core::TypeCheck` (re-exported as `du_t3::TypeCheck`).
    pub type_check: DefId,
    /// `du_t3_core::AssertEq` (re-exported as `du_t3::AssertEq`).
    pub assert_eq: DefId,
    /// `Dtt::IsDtt`.
    pub is_dtt: DefId,
    /// `Dtt::IsDttTerm`.
    pub is_dtt_term: DefId,
    /// `Dtt::MetaKind::Zenum`.
    pub kind_zenum: DefId,
    /// `Dtt::MetaKind::Zstruct`.
    pub kind_zstruct: DefId,
    /// `Dtt::MetaKind::DeclZfn`.
    pub kind_decl_zfn: DefId,
    /// `Dtt::MetaKind::Zfn`.
    pub kind_zfn: DefId,
}

/// Discovered DTT domain (`zenum`, `zstruct`, or `decl zfn`), local or upstream.
#[derive(Clone, Debug)]
pub enum Domain {
    /// An inductive `zenum` domain.
    Zenum(ZenumDef),
    /// A record `zstruct` domain.
    Zstruct(ZstructDef),
    /// A first-class `decl zfn` function-signature domain.
    DeclZfn(DeclZfnDef),
}

impl Domain {
    /// Domain module `DefId`.
    pub fn mod_id(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.mod_id,
            Domain::Zstruct(s) => s.mod_id,
            Domain::DeclZfn(d) => d.mod_id,
        }
    }

    /// Domain `AsType` struct `DefId`.
    pub fn as_type(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.as_type,
            Domain::Zstruct(s) => s.as_type,
            Domain::DeclZfn(d) => d.as_type,
        }
    }

    /// Domain `AsTrait` trait `DefId`.
    pub fn as_trait(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.as_trait,
            Domain::Zstruct(s) => s.as_trait,
            Domain::DeclZfn(d) => d.as_trait,
        }
    }

    /// Canonical `intro` module `DefId`.
    pub fn intro_mod(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.intro_mod,
            Domain::Zstruct(s) => s.intro_mod,
            Domain::DeclZfn(d) => d.intro_mod,
        }
    }

    /// Canonical introduction struct `DefId`s allowed to inhabit this domain.
    pub fn canonical_intros(&self) -> Vec<DefId> {
        match self {
            Domain::Zenum(z) => z.ctors.iter().map(|c| c.def_id).collect(),
            Domain::Zstruct(s) => vec![s.data],
            Domain::DeclZfn(d) => vec![d.lambda],
        }
    }
}

/// One constructor of a `zenum` domain.
#[derive(Clone, Debug)]
pub struct CtorDef {
    /// Constructor name.
    pub name: Symbol,
    /// Constructor struct `DefId` inside `{Dom}::intro`.
    pub def_id: DefId,
    /// Canonical `impl InferType for Ctor<...>` `DefId` carrying the
    /// constructor's declared parameter bounds.
    pub infer_impl: Option<DefId>,
    /// Total number of generic parameters on the constructor struct.
    pub param_count: usize,
    /// Number of leading `: Type` domain coordinate parameters.
    pub coord_count: usize,
}

/// Discovered `zenum` domain.
#[derive(Clone, Debug)]
pub struct ZenumDef {
    /// Domain module `DefId`.
    pub mod_id: DefId,
    /// Surface span of the domain.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `formation::AsType`.
    pub as_type: DefId,
    /// `AsTrait`.
    pub as_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// Declared ATB index names from `HasElim` (empty for non-indexed `zenum`s).
    pub indices: Vec<Symbol>,
    /// Constructors in declaration order.
    pub ctors: Vec<CtorDef>,
}

/// One item declared on a `zstruct`'s `Interface` trait.
#[derive(Clone, Debug)]
pub struct StructItemDef {
    /// Item name.
    pub name: Symbol,
    /// Associated item `DefId` on `Interface`.
    pub def_id: DefId,
    /// Associated item kind (`Type`, `Const`, `Fn`).
    pub kind: ty::AssocKind,
    /// Whether the trait supplies a default body / value for the item, so an
    /// impl or struct literal may inherit it.
    pub has_default: bool,
}

/// Discovered `zstruct` domain.
#[derive(Clone, Debug)]
pub struct ZstructDef {
    /// Domain module `DefId`.
    pub mod_id: DefId,
    /// Surface span of the domain.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `formation::AsType`.
    pub as_type: DefId,
    /// `AsTrait`.
    pub as_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Data`.
    pub data: DefId,
    /// Canonical `impl InferType for Data<...>` carrying `Data`'s bounds.
    pub data_infer_impl: Option<DefId>,
    /// Declared record items (`type`, `const`, `fn`).
    pub items: Vec<StructItemDef>,
}

/// Discovered `decl zfn` function-signature domain.
#[derive(Clone, Debug)]
pub struct DeclZfnDef {
    /// Domain module `DefId`.
    pub mod_id: DefId,
    /// Surface span of the domain.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `formation::AsType`.
    pub as_type: DefId,
    /// `AsTrait`.
    pub as_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Lambda`.
    pub lambda: DefId,
    /// `Eval` trait.
    pub eval_trait: Option<DefId>,
    /// `Eval::Out` associated type.
    pub out_assoc: Option<DefId>,
}

/// Classification of a `ZfnDef`.
#[derive(Clone, Debug)]
pub enum ZfnKind {
    /// Standalone `zfn F`.
    Standalone,
    /// `zfn as Sig F`, linked to its `DeclZfn` module `DefId` when resolved.
    ImplOf { sig_mod: Option<DefId> },
    /// Lowered child `_match_k` module.
    NestedMatch {
        /// Enclosing function or `_match_j` module.
        parent: DefId,
        /// `true` when lowered from an expression scrutinee (not a bare var).
        is_expr_scrut: bool,
        /// Surface scrutinee text recorded in `__DTT_META`.
        scrut_text: String,
    },
}

/// One lowered `Eval` clause impl of a local `ZfnDef`.
#[derive(Clone, Debug)]
pub struct ClauseDef<'tcx> {
    /// `LocalDefId` of the `impl ... Eval<...> for Body` item.
    pub impl_def_id: LocalDefId,
    /// Surface span of the arm (or body for a direct clause).
    pub span: Span,
    /// Generic args of `Eval<A_0, ..., A_{n-1}>` matched by this clause (excluding `Self`).
    pub eval_args: &'tcx [GenericArg<'tcx>],
    /// `type Out = Rhs;` type and surface span, when present.
    pub out: Option<(Ty<'tcx>, Span)>,
}

/// One lowered `_block_k` compute block inside a local `ZfnDef`.
#[derive(Clone, Debug)]
pub struct ComputeBlockDef<'tcx> {
    /// `_block_k` module `LocalDefId`.
    pub mod_id: LocalDefId,
    /// Enclosing function module `DefId`.
    pub parent_fn: DefId,
    /// Surface span of the compute block.
    pub span: Span,
    /// `ComputeBlock` trait `DefId`.
    pub compute_trait: DefId,
    /// `impl ComputeBlock for LocalCapture<...>` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Generic args of `LocalCapture<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
    /// Ordered `let` binding names (from `__DTT_META`).
    pub let_names: Vec<Symbol>,
}

/// One lowered `_struct_k` struct literal inside a local `ZfnDef`.
#[derive(Clone, Debug)]
pub struct StructLitDef<'tcx> {
    /// `_struct_k` module `LocalDefId`.
    pub mod_id: LocalDefId,
    /// Enclosing function module `DefId`.
    pub parent_fn: DefId,
    /// Surface span of the struct literal.
    pub span: Span,
    /// Resolved target `Zstruct` domain module `DefId`.
    pub target_dom: Option<DefId>,
    /// Instantiated `Dom::Interface<TArgs...>` trait ref on `Carrier`.
    pub iface_trait_ref: ty::TraitRef<'tcx>,
    /// `impl Interface for Carrier<...>` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Generic args of `Carrier<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
}

/// Discovered `zfn`, `zfn as Sig`, or local `_match_k` function.
#[derive(Clone, Debug)]
pub struct ZfnDef<'tcx> {
    /// Function module `DefId`.
    pub mod_id: DefId,
    /// Function name.
    pub name: Symbol,
    /// Surface span of the function (or `match` keyword for `_match_k`).
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Standalone, `zfn as Sig`, or `_match_k`.
    pub kind: ZfnKind,
    /// Index of the scrutinee slot in `Eval<...>` when this module owns a match.
    pub scrut_slot: Option<usize>,
    /// Resolved scrutinee `Domain` module `DefId` when this module owns a match.
    pub scrut_dom: Option<DefId>,
    /// ATB index names explicitly written in `match ... as Dom::AsTrait<..., Idx = ...>`.
    pub match_atbs: Vec<Symbol>,
    /// `Body` marker struct `DefId`.
    pub body_struct: Option<DefId>,
    /// `Eval` trait `DefId` (`Sig::Eval` for `zfn as Sig`, or local `Eval`).
    pub eval_trait: Option<DefId>,
    /// `Eval::Out` associated type `DefId`.
    pub out_assoc: Option<DefId>,
    /// Local `Eval` clause impls (empty for upstream functions).
    pub clauses: Vec<ClauseDef<'tcx>>,
    /// Direct child `_block_k` modules.
    pub blocks: Vec<ComputeBlockDef<'tcx>>,
    /// Direct child `_struct_k` modules.
    pub struct_lits: Vec<StructLitDef<'tcx>>,
    /// Direct child `_match_k` module `DefId`s (also entered in `Program::functions`).
    pub child_matches: Vec<DefId>,
}

/// One `impl InferType` across the crate graph.
#[derive(Clone, Debug)]
pub struct InferImpl<'tcx> {
    /// Impl `DefId`.
    pub impl_def_id: DefId,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `Self` type of the impl.
    pub self_ty: Ty<'tcx>,
    /// Associated `type Type = ...` value, if resolvable.
    pub target_ty: Option<Ty<'tcx>>,
    /// Span of the impl.
    pub span: Span,
}

/// One local `impl` of a DTT domain's `Gate` or `seal::Sealed`.
#[derive(Clone, Debug)]
pub struct GateImpl<'tcx> {
    /// Local impl `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Target domain module `DefId`.
    pub dom_id: DefId,
    /// `Self` type of the impl.
    pub self_ty: Ty<'tcx>,
    /// Span of the impl.
    pub span: Span,
}

/// Unified cross-linked DTT program IR collected once in `after_expansion`.
pub struct Program<'tcx> {
    /// Kernel `DefId`s.
    pub kernel: KernelDefs,
    /// All discovered DTT domains (local + upstream), keyed by domain module `DefId`.
    pub domains: HashMap<DefId, Domain>,
    /// Reverse index: `AsType` struct `DefId` → domain module `DefId`.
    pub as_type_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: `AsTrait` trait `DefId` → domain module `DefId`.
    pub as_trait_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: `formation::Gate` or `seal::Sealed` trait `DefId` → domain module `DefId`.
    pub gate_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: `zstruct`/`decl zfn` `Interface` trait `DefId` → domain module `DefId`.
    pub iface_to_domain: HashMap<DefId, DefId>,
    /// Reverse index: constructor struct `DefId` → `(domain_mod_id, ctor_index)`.
    pub ctor_to_domain: HashMap<DefId, (DefId, usize)>,
    /// All discovered functions (local + upstream top-level `zfn`/`zfn as` +
    /// local `_match_k`), keyed by function module `DefId`.
    pub functions: HashMap<DefId, ZfnDef<'tcx>>,
    /// Deterministic order of local function module `DefId`s for diagnostics.
    pub local_fn_order: Vec<DefId>,
    /// All `impl InferType` across local + upstream crates.
    pub infer_type_impls: Vec<InferImpl<'tcx>>,
    /// All local impls of any DTT domain's `Gate` or `seal::Sealed`.
    pub local_gate_impls: Vec<GateImpl<'tcx>>,
}

/// Parsed key-value fields from `pub const __DTT_META: &str = "k1=v1;k2=v2"`.
#[derive(Default, Debug)]
struct MetaMap {
    pairs: Vec<(String, String)>,
}

impl MetaMap {
    fn parse(raw: &str) -> Self {
        let mut pairs = Vec::new();
        for part in raw.split(';') {
            if let Some((k, v)) = part.split_once('=') {
                pairs.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        Self { pairs }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

impl<'tcx> Program<'tcx> {
    /// Eagerly collect the entire DTT program from `tcx`. Returns `None` if
    /// the kernel crate (`du_t3_core`, or the `du_t3` facade re-exporting it)
    /// is not linked (or is the kernel itself before `Dtt` meta-traits apply
    /// to user items).
    pub fn collect(tcx: TyCtxt<'tcx>) -> Option<Self> {
        let kernel = discover_kernel(tcx)?;

        let mut domains: HashMap<DefId, Domain> = HashMap::new();
        let mut as_type_to_domain: HashMap<DefId, DefId> = HashMap::new();
        let mut as_trait_to_domain: HashMap<DefId, DefId> = HashMap::new();
        let mut gate_to_domain: HashMap<DefId, DefId> = HashMap::new();
        let mut iface_to_domain: HashMap<DefId, DefId> = HashMap::new();
        let mut ctor_to_domain: HashMap<DefId, (DefId, usize)> = HashMap::new();

        let mut top_zfn_mods: Vec<(DefId, bool)> = Vec::new();

        let mut infer_type_impls = Vec::new();
        let mut ctor_infer_map: HashMap<DefId, DefId> = HashMap::new();
        for impl_id in tcx.all_impls(kernel.infer_type) {
            let trait_ref = compat::impl_trait_ref(tcx, impl_id);
            let target_ty = compat::impl_assoc_type(tcx, impl_id, "Type").map(|(_, ty, _)| ty);
            if let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() {
                ctor_infer_map.entry(self_adt.did()).or_insert(impl_id);
            }
            infer_type_impls.push(InferImpl {
                impl_def_id: impl_id,
                is_local: impl_id.is_local(),
                self_ty: trait_ref.self_ty(),
                target_ty,
                span: tcx.def_span(impl_id),
            });
        }

        for impl_id in tcx.all_impls(kernel.is_dtt) {
            let trait_ref = compat::impl_trait_ref(tcx, impl_id);
            let self_ty = trait_ref.self_ty();
            let Some(kind_ty) = trait_ref.args.types().nth(1) else {
                continue;
            };
            let TyKind::Adt(kind_adt, _) = kind_ty.kind() else {
                continue;
            };
            let TyKind::Adt(self_adt, _) = self_ty.kind() else {
                continue;
            };
            let kind_did = kind_adt.did();
            let self_did = self_adt.did();

            if kind_did == kernel.kind_zenum {
                if let Some(z) = collect_zenum(tcx, &kernel, self_did, &ctor_infer_map) {
                    let mod_id = z.mod_id;
                    as_type_to_domain.insert(z.as_type, mod_id);
                    as_trait_to_domain.insert(z.as_trait, mod_id);
                    if let Some(g) = z.gate {
                        gate_to_domain.insert(g, mod_id);
                    }
                    if let Some(s) = z.sealed {
                        gate_to_domain.insert(s, mod_id);
                    }
                    for (idx, c) in z.ctors.iter().enumerate() {
                        ctor_to_domain.insert(c.def_id, (mod_id, idx));
                    }
                    domains.insert(mod_id, Domain::Zenum(z));
                }
            } else if kind_did == kernel.kind_zstruct {
                if let Some(s) = collect_zstruct(tcx, self_did, &ctor_infer_map) {
                    let mod_id = s.mod_id;
                    as_type_to_domain.insert(s.as_type, mod_id);
                    as_trait_to_domain.insert(s.as_trait, mod_id);
                    if let Some(g) = s.gate {
                        gate_to_domain.insert(g, mod_id);
                    }
                    if let Some(se) = s.sealed {
                        gate_to_domain.insert(se, mod_id);
                    }
                    iface_to_domain.insert(s.iface, mod_id);
                    ctor_to_domain.insert(s.data, (mod_id, 0));
                    domains.insert(mod_id, Domain::Zstruct(s));
                }
            } else if kind_did == kernel.kind_decl_zfn {
                if let Some(d) = collect_decl_zfn(tcx, self_did) {
                    let mod_id = d.mod_id;
                    as_type_to_domain.insert(d.as_type, mod_id);
                    as_trait_to_domain.insert(d.as_trait, mod_id);
                    if let Some(g) = d.gate {
                        gate_to_domain.insert(g, mod_id);
                    }
                    if let Some(se) = d.sealed {
                        gate_to_domain.insert(se, mod_id);
                    }
                    iface_to_domain.insert(d.iface, mod_id);
                    domains.insert(mod_id, Domain::DeclZfn(d));
                }
            } else if kind_did == kernel.kind_zfn {
                let fn_mod = tcx.parent(self_did);
                if tcx.def_kind(fn_mod) == DefKind::Mod {
                    let is_as_sig = if fn_mod.is_local() {
                        compat::read_local_meta_const(tcx, fn_mod)
                            .map(|s| MetaMap::parse(&s).get("kind") == Some("zfn_as"))
                            .unwrap_or(false)
                    } else {
                        compat::find_child(tcx, fn_mod, "AsTerm").is_some()
                    };
                    top_zfn_mods.push((fn_mod, is_as_sig));
                }
            }
        }

        let mut functions: HashMap<DefId, ZfnDef<'tcx>> = HashMap::new();
        let mut local_fn_order: Vec<DefId> = Vec::new();

        top_zfn_mods.sort_by_key(|(did, _)| (did.is_local(), tcx.def_span(*did).lo()));

        for (fn_mod, is_as_sig) in top_zfn_mods {
            collect_zfn_tree(
                tcx,
                fn_mod,
                is_as_sig,
                None,
                &domains,
                &as_type_to_domain,
                &as_trait_to_domain,
                &iface_to_domain,
                &mut functions,
                &mut local_fn_order,
            );
        }

        let mut local_gate_impls = Vec::new();
        for item_id in tcx.hir_crate_items(()).free_items() {
            let impl_local = item_id.owner_id.def_id;
            if !matches!(tcx.def_kind(impl_local), DefKind::Impl { .. }) {
                continue;
            }
            if !tcx.impl_is_of_trait(impl_local) {
                continue;
            }
            let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
            if let Some(&dom_id) = gate_to_domain.get(&trait_ref.def_id) {
                local_gate_impls.push(GateImpl {
                    impl_def_id: impl_local,
                    dom_id,
                    self_ty: trait_ref.self_ty(),
                    span: tcx.def_span(impl_local),
                });
            }
        }

        Some(Program {
            kernel,
            domains,
            as_type_to_domain,
            as_trait_to_domain,
            gate_to_domain,
            iface_to_domain,
            ctor_to_domain,
            functions,
            local_fn_order,
            infer_type_impls,
            local_gate_impls,
        })
    }

    /// Resolve a trait `DefId` (or `TypeCheck<Dom::AsType<...>>`) to its
    /// owning DTT `Domain` module `DefId`.
    pub fn domain_of_bound(&self, clause: ty::Clause<'tcx>) -> Option<DefId> {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            return None;
        };
        let tr = tp.def_id();
        if let Some(&dom) = self.as_trait_to_domain.get(&tr) {
            return Some(dom);
        }
        if tr == self.kernel.type_check {
            if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                if let TyKind::Adt(adt, _) = arg_ty.kind() {
                    return self.as_type_to_domain.get(&adt.did()).copied();
                }
            }
        }
        None
    }
}

/// Locate the kernel crate and all fixed kernel/meta `DefId`s. The kernel
/// lives in `du_t3_core`; the `du_t3` facade re-exports every kernel item, so
/// it serves as a fallback for compilations that link only the facade.
fn discover_kernel(tcx: TyCtxt<'_>) -> Option<KernelDefs> {
    let kernel_crate = compat::find_crate(tcx, "du_t3_core")
        .or_else(|| compat::find_crate(tcx, "du_t3"))?;
    let root = kernel_crate.as_def_id();

    let type_trait = compat::find_child(tcx, root, "Type")?.0;
    let infer_type = compat::find_child(tcx, root, "InferType")?.0;
    let type_check = compat::find_child(tcx, root, "TypeCheck")?.0;
    let assert_eq = compat::find_child(tcx, root, "AssertEq")?.0;

    let meta_mod = compat::find_child_mod(tcx, root, "Dtt")?;
    let is_dtt = compat::find_child(tcx, meta_mod, "IsDtt")?.0;
    let is_dtt_term = compat::find_child(tcx, meta_mod, "IsDttTerm")?.0;

    let meta_kind_mod = compat::find_child_mod(tcx, meta_mod, "MetaKind")?;
    let mk_intro = compat::find_child_mod(tcx, meta_kind_mod, "intro")?;
    let kind_zenum = compat::find_child(tcx, mk_intro, "Zenum")?.0;
    let kind_zstruct = compat::find_child(tcx, mk_intro, "Zstruct")?.0;
    let kind_decl_zfn = compat::find_child(tcx, mk_intro, "DeclZfn")?.0;
    let kind_zfn = compat::find_child(tcx, mk_intro, "Zfn")?.0;

    Some(KernelDefs {
        kernel_crate,
        type_trait,
        infer_type,
        type_check,
        assert_eq,
        is_dtt,
        is_dtt_term,
        kind_zenum,
        kind_zstruct,
        kind_decl_zfn,
        kind_zfn,
    })
}

/// Collect a `zenum` domain from its `formation::AsType` struct `DefId`.
fn collect_zenum(
    tcx: TyCtxt<'_>,
    _kernel: &KernelDefs,
    as_type: DefId,
    ctor_infer_map: &HashMap<DefId, DefId>,
) -> Option<ZenumDef> {
    let formation_mod = tcx.parent(as_type);
    let mod_id = tcx.parent(formation_mod);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let elim_mod = compat::find_child_mod(tcx, mod_id, "elim");
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));

    let indices: Vec<Symbol> = elim_mod
        .and_then(|em| compat::find_child(tcx, em, "HasElim").map(|(d, _)| d))
        .map(|he| {
            compat::assoc_items(tcx, he)
                .into_iter()
                .filter(|(n, _, kind)| {
                    matches!(kind, ty::AssocKind::Type { .. }) && n.as_str() != "Elim"
                })
                .map(|(n, _, _)| n)
                .collect()
        })
        .unwrap_or_default();

    let domain_param_count = tcx
        .generics_of(as_trait)
        .own_params
        .len()
        .saturating_sub(1);

    let mut ctors = Vec::new();
    for (name, did, kind) in compat::module_children(tcx, intro_mod) {
        if kind != DefKind::Struct || tcx.parent(did) != intro_mod {
            continue;
        }
        let infer_impl = ctor_infer_map.get(&did).copied();
        let param_count = tcx.generics_of(did).own_params.len();
        let coord_count = domain_param_count.min(param_count);
        ctors.push(CtorDef {
            name,
            def_id: did,
            infer_impl,
            param_count,
            coord_count,
        });
    }

    Some(ZenumDef {
        mod_id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        indices,
        ctors,
    })
}

/// Collect a `zstruct` domain from its `formation::AsType` struct `DefId`.
fn collect_zstruct(
    tcx: TyCtxt<'_>,
    as_type: DefId,
    ctor_infer_map: &HashMap<DefId, DefId>,
) -> Option<ZstructDef> {
    let formation_mod = tcx.parent(as_type);
    let mod_id = tcx.parent(formation_mod);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));
    let iface = compat::find_child(tcx, intro_mod, "Interface")?.0;
    let data = compat::find_child(tcx, intro_mod, "Data")?.0;
    let data_infer_impl = ctor_infer_map.get(&data).copied();

    let items = compat::assoc_items(tcx, iface)
        .into_iter()
        .map(|(name, def_id, kind)| StructItemDef {
            name,
            def_id,
            kind,
            has_default: compat::assoc_item_has_default(tcx, def_id),
        })
        .collect();

    Some(ZstructDef {
        mod_id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        iface,
        data,
        data_infer_impl,
        items,
    })
}

/// Collect a `decl zfn` domain from its `formation::AsType` struct `DefId`.
fn collect_decl_zfn(tcx: TyCtxt<'_>, as_type: DefId) -> Option<DeclZfnDef> {
    let formation_mod = tcx.parent(as_type);
    let mod_id = tcx.parent(formation_mod);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));
    let iface = compat::find_child(tcx, intro_mod, "Interface")?.0;
    let lambda = compat::find_child(tcx, intro_mod, "Lambda")?.0;
    let eval_trait = compat::find_child(tcx, mod_id, "Eval").map(|(d, _)| d);
    let out_assoc = eval_trait.and_then(|ev| {
        compat::assoc_items(tcx, ev)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });

    Some(DeclZfnDef {
        mod_id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        iface,
        lambda,
        eval_trait,
        out_assoc,
    })
}

/// Recursively collect a `zfn` / `zfn as Sig` module and (when local) its
/// clauses, `_block_k`, `_struct_k`, and nested `_match_k` child modules.
#[allow(clippy::too_many_arguments)]
fn collect_zfn_tree<'tcx>(
    tcx: TyCtxt<'tcx>,
    mod_id: DefId,
    is_as_sig: bool,
    nested_parent: Option<(DefId, bool, String)>,
    domains: &HashMap<DefId, Domain>,
    as_type_to_domain: &HashMap<DefId, DefId>,
    as_trait_to_domain: &HashMap<DefId, DefId>,
    iface_to_domain: &HashMap<DefId, DefId>,
    functions: &mut HashMap<DefId, ZfnDef<'tcx>>,
    local_fn_order: &mut Vec<DefId>,
) {
    let name = tcx.item_name(mod_id);
    let span = tcx.def_span(mod_id);
    let is_local = mod_id.is_local();

    let meta = compat::read_local_meta_const(tcx, mod_id)
        .map(|s| MetaMap::parse(&s))
        .unwrap_or_default();
    let scrut_slot = meta
        .get("scrut_slot")
        .and_then(|v| v.parse::<usize>().ok());
    let match_atbs: Vec<Symbol> = meta
        .get("atbs")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(Symbol::intern)
        .collect();

    let mut eval_trait = compat::find_child(tcx, mod_id, "Eval").map(|(d, _)| d);
    let body_struct = compat::find_child(tcx, mod_id, "Body").map(|(d, _)| d);

    let mut sig_mod: Option<DefId> = None;
    let mut clauses = Vec::new();
    let mut blocks = Vec::new();
    let mut struct_lits = Vec::new();
    let mut child_matches = Vec::new();

    if let Some(local_mod) = mod_id.as_local() {
        for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
            if !tcx.impl_is_of_trait(impl_local) {
                continue;
            }
            let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
            let tr_did = trait_ref.def_id;
            let tr_name = tcx.item_name(tr_did);

            if is_as_sig && tr_name.as_str() == "Interface" {
                if let Some(&dom_id) = iface_to_domain.get(&tr_did) {
                    sig_mod = Some(dom_id);
                    if let Some(Domain::DeclZfn(d)) = domains.get(&dom_id) {
                        if eval_trait.is_none() {
                            eval_trait = d.eval_trait;
                        }
                    }
                }
                continue;
            }

            if tr_name.as_str() != "Eval" {
                continue;
            }

            if eval_trait.is_none() {
                eval_trait = Some(tr_did);
            }

            let eval_args = if trait_ref.args.len() > 1 {
                compat::term_args(&trait_ref.args.as_slice()[1..])
            } else {
                &[]
            };

            let out = compat::impl_assoc_type(tcx, impl_local.to_def_id(), "Out")
                .map(|(_, ty, sp)| (ty, sp));
            clauses.push(ClauseDef {
                impl_def_id: impl_local,
                span: tcx.def_span(impl_local),
                eval_args,
                out,
            });
        }

        for (sub_name, sub_local) in compat::local_submods_in_mod(tcx, local_mod) {
            let sub_str = sub_name.as_str();
            let sub_def = sub_local.to_def_id();
            if sub_str.starts_with("_match_") && !sub_str.ends_with("_check") {
                let sub_meta = compat::read_local_meta_const(tcx, sub_def)
                    .map(|s| MetaMap::parse(&s))
                    .unwrap_or_default();
                let is_expr_scrut = sub_meta.get("mode") == Some("expr_scrut");
                let scrut_text = sub_meta.get("scrut").unwrap_or("").to_string();
                child_matches.push(sub_def);
                collect_zfn_tree(
                    tcx,
                    sub_def,
                    false,
                    Some((mod_id, is_expr_scrut, scrut_text)),
                    domains,
                    as_type_to_domain,
                    as_trait_to_domain,
                    iface_to_domain,
                    functions,
                    local_fn_order,
                );
            } else if sub_str.starts_with("_block_") {
                if let Some(blk) = collect_block(tcx, sub_local, mod_id) {
                    blocks.push(blk);
                }
            } else if sub_str.starts_with("_struct_") {
                if let Some(sl) = collect_struct_lit(tcx, sub_local, mod_id, iface_to_domain) {
                    struct_lits.push(sl);
                }
            }
        }
    }

    let out_assoc = eval_trait.and_then(|ev| {
        compat::assoc_items(tcx, ev)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });

    let scrut_dom = scrut_slot.and_then(|slot| {
        let ev_did = eval_trait?;
        resolve_slot_domain(tcx, ev_did, slot, as_type_to_domain, as_trait_to_domain)
    });

    let kind = match nested_parent {
        Some((parent, is_expr_scrut, scrut_text)) => ZfnKind::NestedMatch {
            parent,
            is_expr_scrut,
            scrut_text,
        },
        None if is_as_sig => ZfnKind::ImplOf { sig_mod },
        None => ZfnKind::Standalone,
    };

    if is_local {
        local_fn_order.push(mod_id);
    }

    functions.insert(
        mod_id,
        ZfnDef {
            mod_id,
            name,
            span,
            is_local,
            kind,
            scrut_slot,
            scrut_dom,
            match_atbs,
            body_struct,
            eval_trait,
            out_assoc,
            clauses,
            blocks,
            struct_lits,
            child_matches,
        },
    );
}

/// Resolve the DTT domain module `DefId` of argument `slot` on `Eval<A0, ...>`
/// (where `Self` is generic param index 0, so argument `slot` is param index
/// `slot + 1`).
fn resolve_slot_domain(
    tcx: TyCtxt<'_>,
    eval_did: DefId,
    slot: usize,
    as_type_to_domain: &HashMap<DefId, DefId>,
    as_trait_to_domain: &HashMap<DefId, DefId>,
) -> Option<DefId> {
    let lifetime_count = tcx
        .generics_of(eval_did)
        .own_params
        .iter()
        .filter(|p| matches!(p.kind, ty::GenericParamDefKind::Lifetime))
        .count();
    let target_param_idx = 1 + lifetime_count + slot;
    for (clause, _) in compat::predicates_of(tcx, eval_did) {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        let TyKind::Param(p) = tp.self_ty().kind() else {
            continue;
        };
        if p.index as usize != target_param_idx {
            continue;
        }
        if let Some(&dom) = as_trait_to_domain.get(&tp.def_id()) {
            return Some(dom);
        }
        if tcx.item_name(tp.def_id()).as_str() == "TypeCheck" {
            if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                if let TyKind::Adt(adt, _) = arg_ty.kind() {
                    if let Some(&dom) = as_type_to_domain.get(&adt.did()) {
                        return Some(dom);
                    }
                }
            }
        }
    }
    None
}

/// Collect one `_block_k` compute block module.
fn collect_block<'tcx>(
    tcx: TyCtxt<'tcx>,
    mod_local: LocalDefId,
    parent_fn: DefId,
) -> Option<ComputeBlockDef<'tcx>> {
    let mod_def = mod_local.to_def_id();
    let compute_trait = compat::find_child(tcx, mod_def, "ComputeBlock")?.0;
    let meta = compat::read_local_meta_const(tcx, mod_def)
        .map(|s| MetaMap::parse(&s))
        .unwrap_or_default();
    let let_names: Vec<Symbol> = meta
        .get("lets")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(Symbol::intern)
        .collect();

    for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if trait_ref.def_id != compute_trait {
            continue;
        }
        let carrier_args = match trait_ref.self_ty().kind() {
            TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
            _ => &[],
        };
        return Some(ComputeBlockDef {
            mod_id: mod_local,
            parent_fn,
            span: tcx.def_span(mod_local),
            compute_trait,
            impl_def_id: impl_local,
            carrier_args,
            let_names,
        });
    }
    None
}

/// Collect one `_struct_k` struct-literal module.
fn collect_struct_lit<'tcx>(
    tcx: TyCtxt<'tcx>,
    mod_local: LocalDefId,
    parent_fn: DefId,
    iface_to_domain: &HashMap<DefId, DefId>,
) -> Option<StructLitDef<'tcx>> {
    for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        let target_dom = iface_to_domain.get(&trait_ref.def_id).copied();
        let carrier_args = match trait_ref.self_ty().kind() {
            TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
            _ => &[],
        };
        return Some(StructLitDef {
            mod_id: mod_local,
            parent_fn,
            span: tcx.def_span(mod_local),
            target_dom,
            iface_trait_ref: trait_ref,
            impl_def_id: impl_local,
            carrier_args,
        });
    }
    None
}
