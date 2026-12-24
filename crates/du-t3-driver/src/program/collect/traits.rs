//! Phase 1 typed global-trait collectors for all 27 `du_t3_core::Dtt::*`
//! marker supertraits (pure `&` inputs, typed return values, zero `&mut`).

use std::collections::HashMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Symbol;

use crate::compat;
use crate::program::types::{AbiError, KernelDefs};

use super::Collected;

/// Uniform collector for subtraits of one global `Dtt::*` kernel marker trait.
pub(super) trait GlobalTraitCollect: Sized {
    /// The global marker trait `DefId` in [`KernelDefs`] identifying `Self`.
    fn marker(kernel: &KernelDefs) -> DefId;

    /// Whether `trait_did` is itself another kernel marker trait to skip.
    fn skip_trait(_kernel: &KernelDefs, _trait_did: DefId) -> bool {
        false
    }

    /// Resolve the owning DTT module `DefId` from a discovered subtrait `DefId`.
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId>;

    /// Construct `Self` from `(tcx, kernel, trait_did, owner_mod)`.
    fn from_trait(
        tcx: TyCtxt<'_>,
        kernel: &KernelDefs,
        trait_did: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError>;

    /// Collect all instances of `Self` keyed by owning module `DefId`.
    fn collect_all(
        tcx: TyCtxt<'_>,
        kernel: &KernelDefs,
        all_traits: &[(DefId, Vec<DefId>)],
    ) -> Collected<DefId, Self> {
        let marker = Self::marker(kernel);
        let mut items = HashMap::new();
        let mut errors = Vec::new();
        for (tr_did, supers) in all_traits {
            if Self::skip_trait(kernel, *tr_did) {
                continue;
            }
            if supers.contains(&marker) {
                if let Some(owner) = Self::owner_mod(tcx, *tr_did) {
                    match Self::from_trait(tcx, kernel, *tr_did, owner) {
                        Ok(def) => {
                            items.entry(owner).or_insert(def);
                        }
                        Err(err) => errors.push(err),
                    }
                }
            }
        }
        Collected { items, errors }
    }
}

/// Discovered `Dom::intro::Intro` (subtrait of `Dtt::Intro`) carrying declared
/// ATB index names.
#[derive(Clone, Debug)]
pub struct IntroDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
    /// Declared ATB index names on `Intro`.
    pub indices: Vec<Symbol>,
}

/// Discovered `Dom::Canonical` (subtrait of `Dtt::Canonical`).
#[derive(Clone, Debug)]
pub struct CanonicalDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::Term` (subtrait of `Dtt::Term`).
#[derive(Clone, Debug)]
pub struct TermDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::Expr` judgement (subtrait of `Dtt::Expr`), indexed into
/// `Program::value_to_domain` (the field name is historical).
#[derive(Clone, Debug)]
pub struct ValueDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::small::Motive` (or `Dtt::ExprKind::elim::Motive`).
#[derive(Clone, Debug)]
pub struct MotiveDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::large::Motive` (subtrait of `Dtt::LargeMotive`).
#[derive(Clone, Debug)]
pub struct LargeMotiveDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::small::Matcher` (or `Dtt::ExprKind::elim::Matcher`).
#[derive(Clone, Debug)]
pub struct MatcherDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::large::Matcher` (subtrait of `Dtt::LargeMatcher`).
#[derive(Clone, Debug)]
pub struct LargeMatcherDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::small::Elim` (or `Dtt::ExprKind::elim::Elim`) carrying
/// its mandatory `Rec<M>` GAT.
#[derive(Clone, Debug)]
pub struct ElimDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
    /// Mandatory `Rec<M>` GAT `DefId`.
    pub elim_assoc: DefId,
}

/// Discovered `Dom::elim::large::Elim` carrying its mandatory `Rec<M>` GAT.
#[derive(Clone, Debug)]
pub struct LargeElimDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
    /// Mandatory `Rec<M>` GAT `DefId`.
    pub elim_assoc: DefId,
}

/// Discovered `Dom::elim::large::LargerType` (subtrait of `Dtt::LargerType`).
#[derive(Clone, Debug)]
pub struct LargerTypeDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::large::LargeInfer` (subtrait of `Dtt::LargeInfer`)
/// carrying its mandatory `__DttUnwrap` associated type.
#[derive(Clone, Debug)]
pub struct LargeInferDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
    /// Mandatory `__DttUnwrap` associated type `DefId`.
    pub unwrap_assoc: DefId,
}

/// Discovered `Dom::intro::Interface` (subtrait of `Dtt::Interface` or `Dtt::PiInterface`).
#[derive(Clone, Debug)]
pub struct InterfaceDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Sig::intro::Interface` (subtrait of `Dtt::PiInterface`).
#[derive(Clone, Debug)]
pub struct PiInterfaceDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `decl zfn` module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `_block_k::Block__CanCall` (subtrait of `Dtt::ComputeBlock`) with
/// its optional `_Let_d` layer supertraits, mandatory `__Dtt_Block_Out`
/// associated type, and ordered `let` binding names.
#[derive(Clone, Debug)]
pub struct ComputeBlockDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `_block_k` module `DefId`.
    pub owner_mod: DefId,
    /// Optional top `_Let_d` supertrait `DefId` in `_block_k`.
    pub capture_trait: Option<DefId>,
    /// Mandatory output associated type `DefId` (`__Dtt_Block_Out`).
    pub return_assoc: DefId,
    /// Ordered `let` binding names preceding `__Dtt_Block_Out`.
    pub let_names: Vec<Symbol>,
}

/// Discovered `_match_k::Input` (subtrait of `Dtt::MatchInput`).
#[derive(Clone, Debug)]
pub struct MatchInputDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `_match_k` module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `_match_k::ArmCheck` (subtrait of `Dtt::ArmCheck`).
#[derive(Clone, Debug)]
pub struct ArmCheckDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `_match_k` module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `zfn::_ReturnCheck` / `decl zfn::ReturnCheck` (subtrait of
/// `Dtt::ReturnCheck`).
#[derive(Clone, Debug)]
pub struct ReturnCheckDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `zfn` or `decl zfn` module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::below::MotiveFamily` (subtrait of `Dtt::BelowMotiveFamily`).
#[derive(Clone, Debug)]
pub struct BelowMotiveFamilyDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::below::BRecStep` (subtrait of `Dtt::BRecStep`).
#[derive(Clone, Debug)]
pub struct BRecStepDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `{Expr}__CanCall` trait (subtrait of `Dtt::CanCompute`).
#[derive(Clone, Debug)]
pub struct CanComputeDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Immediate enclosing module `DefId`.
    pub owner_mod: DefId,
}

/// Resolve the 3rd ancestor module (`elim::{small,large}::Trait` → `Dom`).
fn grand_grand_parent(tcx: TyCtxt<'_>, did: DefId) -> Option<DefId> {
    tcx.opt_parent(did)
        .and_then(|p| tcx.opt_parent(p))
        .and_then(|gp| tcx.opt_parent(gp))
}

/// Resolve the 2nd ancestor module (`{intro,elim}::Trait` → `Dom`).
fn grand_parent(tcx: TyCtxt<'_>, did: DefId) -> Option<DefId> {
    tcx.opt_parent(did).and_then(|p| tcx.opt_parent(p))
}

/// Find the mandatory 1-parameter `Rec<M>` GAT on an `Elim` trait.
fn find_elim_rec_assoc(
    tcx: TyCtxt<'_>,
    def_id: DefId,
    owner_mod: DefId,
    label: &str,
) -> Result<DefId, AbiError> {
    compat::assoc_items(tcx, def_id)
        .into_iter()
        .find(|(_, did, kind)| {
            matches!(kind, ty::AssocKind::Type { .. }) && tcx.generics_of(*did).own_params.len() == 1
        })
        .map(|(_, did, _)| did)
        .ok_or_else(|| AbiError {
            span: tcx.def_span(def_id),
            message: format!(
                "[dtt] malformed domain `{}`: `{label}` is missing its `Rec<M>` eliminator GAT",
                compat::clean_def_path(tcx, owner_mod)
            ),
        })
}

/// Collect ordered `let` binding names from the `_Let_0 -> ... -> _Let_d` chain
/// rooted at `top_layer` inside `owner_mod`.
fn collect_block_layer_let_names(
    tcx: TyCtxt<'_>,
    kernel: &KernelDefs,
    owner_mod: DefId,
    top_layer: DefId,
) -> Vec<Symbol> {
    let mut chain = Vec::new();
    let mut cur = Some(top_layer);
    let mut guard = 0usize;
    while let Some(layer) = cur {
        guard += 1;
        if guard > 64 || chain.contains(&layer) {
            break;
        }
        chain.push(layer);
        cur = compat::explicit_supertrait_def_ids(tcx, layer)
            .into_iter()
            .find(|&sup| {
                sup != kernel.dtt_compute_block_layer
                    && sup != kernel.dtt_can_compute
                    && tcx.opt_parent(sup) == Some(owner_mod)
            });
    }
    chain.reverse();
    let mut names = Vec::new();
    for layer in chain {
        for (name, _, kind) in compat::assoc_items(tcx, layer) {
            if matches!(kind, ty::AssocKind::Type { .. }) {
                names.push(name);
            }
        }
    }
    names
}

macro_rules! impl_simple_global_trait {
    ($ty:ident, $marker:ident, direct) => {
        impl GlobalTraitCollect for $ty {
            fn marker(kernel: &KernelDefs) -> DefId {
                kernel.$marker
            }
            fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
                tcx.opt_parent(trait_did)
            }
            fn from_trait(
                _tcx: TyCtxt<'_>,
                _kernel: &KernelDefs,
                def_id: DefId,
                owner_mod: DefId,
            ) -> Result<Self, AbiError> {
                Ok(Self { def_id, owner_mod })
            }
        }
    };
    ($ty:ident, $marker:ident, submod) => {
        impl GlobalTraitCollect for $ty {
            fn marker(kernel: &KernelDefs) -> DefId {
                kernel.$marker
            }
            fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
                grand_parent(tcx, trait_did)
            }
            fn from_trait(
                _tcx: TyCtxt<'_>,
                _kernel: &KernelDefs,
                def_id: DefId,
                owner_mod: DefId,
            ) -> Result<Self, AbiError> {
                Ok(Self { def_id, owner_mod })
            }
        }
    };
    ($ty:ident, $marker:ident, subsubmod) => {
        impl GlobalTraitCollect for $ty {
            fn marker(kernel: &KernelDefs) -> DefId {
                kernel.$marker
            }
            fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
                grand_grand_parent(tcx, trait_did)
            }
            fn from_trait(
                _tcx: TyCtxt<'_>,
                _kernel: &KernelDefs,
                def_id: DefId,
                owner_mod: DefId,
            ) -> Result<Self, AbiError> {
                Ok(Self { def_id, owner_mod })
            }
        }
    };
}

impl_simple_global_trait!(CanonicalDef, dtt_canonical, direct);
impl_simple_global_trait!(TermDef, dtt_term, direct);
impl_simple_global_trait!(ValueDef, dtt_value, direct);
impl_simple_global_trait!(MotiveDef, dtt_small_motive, subsubmod);
impl_simple_global_trait!(LargeMotiveDef, dtt_large_motive, subsubmod);
impl_simple_global_trait!(MatcherDef, dtt_small_matcher, subsubmod);
impl_simple_global_trait!(LargeMatcherDef, dtt_large_matcher, subsubmod);
impl_simple_global_trait!(LargerTypeDef, dtt_larger_type, subsubmod);
impl_simple_global_trait!(InterfaceDef, dtt_interface, submod);
impl_simple_global_trait!(PiInterfaceDef, dtt_pi_interface, submod);
impl_simple_global_trait!(MatchInputDef, dtt_match_input, direct);
impl_simple_global_trait!(ArmCheckDef, dtt_arm_check, direct);
impl_simple_global_trait!(ReturnCheckDef, dtt_return_check, direct);
impl_simple_global_trait!(BelowMotiveFamilyDef, dtt_below_motive_family, submod);
impl_simple_global_trait!(BRecStepDef, dtt_brec_step, submod);

impl GlobalTraitCollect for IntroDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_intro
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        grand_parent(tcx, trait_did)
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        _kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let indices = compat::assoc_items(tcx, def_id)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(n, _, _)| n)
            .collect();
        Ok(Self {
            def_id,
            owner_mod,
            indices,
        })
    }
}

impl GlobalTraitCollect for ElimDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_small_elim
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        grand_grand_parent(tcx, trait_did)
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        _kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let elim_assoc = find_elim_rec_assoc(tcx, def_id, owner_mod, "elim::small::Elim")?;
        Ok(Self {
            def_id,
            owner_mod,
            elim_assoc,
        })
    }
}

impl GlobalTraitCollect for LargeElimDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_large_elim
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        grand_grand_parent(tcx, trait_did)
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        _kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let elim_assoc = find_elim_rec_assoc(tcx, def_id, owner_mod, "elim::large::Elim")?;
        Ok(Self {
            def_id,
            owner_mod,
            elim_assoc,
        })
    }
}

impl GlobalTraitCollect for LargeInferDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_large_infer
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        grand_grand_parent(tcx, trait_did)
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        _kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let Some(unwrap_assoc) = compat::assoc_items(tcx, def_id)
            .into_iter()
            .find(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(_, did, _)| did)
        else {
            return Err(AbiError {
                span: tcx.def_span(def_id),
                message: format!(
                    "[dtt] malformed domain `{}`: `elim::large::LargeInfer` is missing its `__DttUnwrap` associated type",
                    compat::clean_def_path(tcx, owner_mod)
                ),
            });
        };
        Ok(Self {
            def_id,
            owner_mod,
            unwrap_assoc,
        })
    }
}

impl GlobalTraitCollect for ComputeBlockDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_compute_block
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        tcx.opt_parent(trait_did)
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let capture_trait = compat::explicit_supertrait_def_ids(tcx, def_id)
            .into_iter()
            .find(|&sup| {
                sup != kernel.dtt_compute_block
                    && sup != kernel.dtt_can_compute
                    && tcx.opt_parent(sup) == Some(owner_mod)
            });
        let assoc_types: Vec<(Symbol, DefId)> = compat::assoc_items(tcx, def_id)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(n, d, _)| (n, d))
            .collect();
        let Some((_, return_assoc)) = assoc_types.last().copied() else {
            return Err(AbiError {
                span: tcx.def_span(def_id),
                message: format!(
                    "[dtt] malformed compute block `{}`: `Block__CanCall` is missing its mandatory output associated type",
                    compat::clean_def_path(tcx, owner_mod)
                ),
            });
        };
        let mut let_names = capture_trait
            .map(|top| collect_block_layer_let_names(tcx, kernel, owner_mod, top))
            .unwrap_or_default();
        for (n, _) in &assoc_types[..assoc_types.len() - 1] {
            if !let_names.contains(n) {
                let_names.push(*n);
            }
        }
        Ok(Self {
            def_id,
            owner_mod,
            capture_trait,
            return_assoc,
            let_names,
        })
    }
}

/// Statically typed database of every subtrait of the 27 global `Dtt::*`
/// kernel marker traits, each keyed by its owning DTT module `DefId`.
#[derive(Clone, Debug)]
pub struct GlobalTraits {
    /// Domain module `DefId` → [`IntroDef`].
    pub intros: HashMap<DefId, IntroDef>,
    /// Domain module `DefId` → [`CanonicalDef`].
    pub canonicals: HashMap<DefId, CanonicalDef>,
    /// Domain module `DefId` → [`TermDef`].
    pub terms: HashMap<DefId, TermDef>,
    /// Domain module `DefId` → [`ValueDef`].
    pub values: HashMap<DefId, ValueDef>,
    /// Domain module `DefId` → [`MotiveDef`] (`elim::small::Motive` or `ExprKind::elim::Motive`).
    pub small_motives: HashMap<DefId, MotiveDef>,
    /// Domain module `DefId` → [`LargeMotiveDef`].
    pub large_motives: HashMap<DefId, LargeMotiveDef>,
    /// Domain module `DefId` → [`MatcherDef`] (`elim::small::Matcher` or `ExprKind::elim::Matcher`).
    pub small_matchers: HashMap<DefId, MatcherDef>,
    /// Domain module `DefId` → [`LargeMatcherDef`].
    pub large_matchers: HashMap<DefId, LargeMatcherDef>,
    /// Domain module `DefId` → [`ElimDef`] (`elim::small::Elim` or `ExprKind::elim::Elim`).
    pub small_elims: HashMap<DefId, ElimDef>,
    /// Domain module `DefId` → [`LargeElimDef`].
    pub large_elims: HashMap<DefId, LargeElimDef>,
    /// Domain module `DefId` → [`LargerTypeDef`].
    pub larger_types: HashMap<DefId, LargerTypeDef>,
    /// Domain module `DefId` → [`LargeInferDef`].
    pub large_infers: HashMap<DefId, LargeInferDef>,
    /// `zstruct` domain module `DefId` → [`InterfaceDef`].
    pub interfaces: HashMap<DefId, InterfaceDef>,
    /// `decl zfn` Pi domain module `DefId` → [`PiInterfaceDef`].
    pub pi_interfaces: HashMap<DefId, PiInterfaceDef>,
    /// `_block_k` module `DefId` → [`ComputeBlockDef`].
    pub compute_blocks: HashMap<DefId, ComputeBlockDef>,
    /// `_match_k` module `DefId` → [`MatchInputDef`].
    pub match_inputs: HashMap<DefId, MatchInputDef>,
    /// `_match_k` module `DefId` → [`ArmCheckDef`].
    pub arm_checks: HashMap<DefId, ArmCheckDef>,
    /// `zfn` / `decl zfn` module `DefId` → [`ReturnCheckDef`].
    pub return_checks: HashMap<DefId, ReturnCheckDef>,
    /// Domain module `DefId` → [`BelowMotiveFamilyDef`].
    pub below_motive_families: HashMap<DefId, BelowMotiveFamilyDef>,
    /// Domain module `DefId` → [`BRecStepDef`].
    pub brec_steps: HashMap<DefId, BRecStepDef>,
    /// Enclosing module `DefId` → all `Dtt::CanCompute` traits defined directly inside it.
    pub can_computes_by_mod: HashMap<DefId, Vec<DefId>>,
}

impl GlobalTraits {
    /// Discover every subtrait of all 27 global `Dtt::*` kernel marker traits
    /// across the crate graph, returning `(GlobalTraits, Vec<AbiError>)`.
    pub(super) fn discover(tcx: TyCtxt<'_>, kernel: &KernelDefs) -> (Self, Vec<AbiError>) {
        let all_traits: Vec<(DefId, Vec<DefId>)> = compat::all_traits_in_crate_graph(tcx)
            .into_iter()
            .map(|tr_did| (tr_did, compat::explicit_supertrait_def_ids(tcx, tr_did)))
            .collect();

        let intros = IntroDef::collect_all(tcx, kernel, &all_traits);
        let canonicals = CanonicalDef::collect_all(tcx, kernel, &all_traits);
        let terms = TermDef::collect_all(tcx, kernel, &all_traits);
        let values = ValueDef::collect_all(tcx, kernel, &all_traits);
        let mut small_motives = MotiveDef::collect_all(tcx, kernel, &all_traits);
        let large_motives = LargeMotiveDef::collect_all(tcx, kernel, &all_traits);
        let mut small_matchers = MatcherDef::collect_all(tcx, kernel, &all_traits);
        let large_matchers = LargeMatcherDef::collect_all(tcx, kernel, &all_traits);
        let mut small_elims = ElimDef::collect_all(tcx, kernel, &all_traits);
        let large_elims = LargeElimDef::collect_all(tcx, kernel, &all_traits);
        let larger_types = LargerTypeDef::collect_all(tcx, kernel, &all_traits);
        let large_infers = LargeInferDef::collect_all(tcx, kernel, &all_traits);
        let interfaces = InterfaceDef::collect_all(tcx, kernel, &all_traits);
        let pi_interfaces = PiInterfaceDef::collect_all(tcx, kernel, &all_traits);
        let compute_blocks = ComputeBlockDef::collect_all(tcx, kernel, &all_traits);
        let match_inputs = MatchInputDef::collect_all(tcx, kernel, &all_traits);
        let arm_checks = ArmCheckDef::collect_all(tcx, kernel, &all_traits);
        let return_checks = ReturnCheckDef::collect_all(tcx, kernel, &all_traits);
        let below_motive_families = BelowMotiveFamilyDef::collect_all(tcx, kernel, &all_traits);
        let brec_steps = BRecStepDef::collect_all(tcx, kernel, &all_traits);

        let mut can_computes_by_mod: HashMap<DefId, Vec<DefId>> = HashMap::new();
        for (tr_did, supers) in &all_traits {
            if *tr_did == kernel.dtt_pi_apply_where || *tr_did == kernel.dtt_compute_block_layer {
                continue;
            }
            if supers.contains(&kernel.dtt_can_compute)
                || supers.contains(&kernel.dtt_compute_block_layer)
                || supers.contains(&kernel.dtt_pi_apply_where)
            {
                if let Some(owner) = tcx.opt_parent(*tr_did) {
                    can_computes_by_mod.entry(owner).or_default().push(*tr_did);
                }
            }
        }

        let mut meta_errors = Vec::new();
        for (tr_did, supers) in &all_traits {
            let Some(owner) = grand_parent(tcx, *tr_did) else {
                continue;
            };
            if owner != kernel.expr_kind_mod {
                continue;
            }
            if supers.contains(&kernel.dtt_motive) {
                small_motives.items.entry(owner).or_insert(MotiveDef {
                    def_id: *tr_did,
                    owner_mod: owner,
                });
            }
            if supers.contains(&kernel.dtt_matcher) {
                small_matchers.items.entry(owner).or_insert(MatcherDef {
                    def_id: *tr_did,
                    owner_mod: owner,
                });
            }
            if supers.contains(&kernel.dtt_elim) {
                match find_elim_rec_assoc(tcx, *tr_did, owner, "elim::Elim") {
                    Ok(elim_assoc) => {
                        small_elims.items.entry(owner).or_insert(ElimDef {
                            def_id: *tr_did,
                            owner_mod: owner,
                            elim_assoc,
                        });
                    }
                    Err(err) => meta_errors.push(err),
                }
            }
        }

        let errors: Vec<AbiError> = [
            intros.errors,
            canonicals.errors,
            terms.errors,
            values.errors,
            small_motives.errors,
            large_motives.errors,
            small_matchers.errors,
            large_matchers.errors,
            small_elims.errors,
            large_elims.errors,
            larger_types.errors,
            large_infers.errors,
            interfaces.errors,
            pi_interfaces.errors,
            compute_blocks.errors,
            match_inputs.errors,
            arm_checks.errors,
            return_checks.errors,
            below_motive_families.errors,
            brec_steps.errors,
            meta_errors,
        ]
        .into_iter()
        .flatten()
        .collect();

        let traits = Self {
            intros: intros.items,
            canonicals: canonicals.items,
            terms: terms.items,
            values: values.items,
            small_motives: small_motives.items,
            large_motives: large_motives.items,
            small_matchers: small_matchers.items,
            large_matchers: large_matchers.items,
            small_elims: small_elims.items,
            large_elims: large_elims.items,
            larger_types: larger_types.items,
            large_infers: large_infers.items,
            interfaces: interfaces.items,
            pi_interfaces: pi_interfaces.items,
            compute_blocks: compute_blocks.items,
            match_inputs: match_inputs.items,
            arm_checks: arm_checks.items,
            return_checks: return_checks.items,
            below_motive_families: below_motive_families.items,
            brec_steps: brec_steps.items,
            can_computes_by_mod,
        };
        (traits, errors)
    }
}
