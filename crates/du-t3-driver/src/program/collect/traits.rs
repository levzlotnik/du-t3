//! Phase 1 typed global-trait collectors for the 10 `du_t3_core::Dtt::*`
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

/// Discovered `Dom::AsTrait` (subtrait of `Dtt::AsTrait`).
#[derive(Clone, Debug)]
pub struct AsTraitDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::Motive` (subtrait of `Dtt::Motive`).
#[derive(Clone, Debug)]
pub struct MotiveDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::Matcher` (subtrait of `Dtt::Matcher`).
#[derive(Clone, Debug)]
pub struct MatcherDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Dom::elim::HasElim` (subtrait of `Dtt::HasElim`) carrying its
/// mandatory `Elim<M>` GAT and declared ATB index names.
#[derive(Clone, Debug)]
pub struct HasElimDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
    /// Mandatory `Elim<M>` GAT `DefId`.
    pub elim_assoc: DefId,
    /// Declared ATB index names on `HasElim`.
    pub indices: Vec<Symbol>,
}

/// Discovered `Dom::intro::Interface` (subtrait of `Dtt::Interface`).
#[derive(Clone, Debug)]
pub struct InterfaceDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning domain module `DefId`.
    pub owner_mod: DefId,
}

/// Discovered `Fn::CanCall` / `Sig::CanCall` (subtrait of `Dtt::CanCall`).
#[derive(Clone, Debug)]
pub struct CanCallDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `zfn` or `decl zfn` module `DefId`.
    pub owner_mod: DefId,
    /// `CanCall::Out` associated type `DefId`.
    pub out_assoc: Option<DefId>,
}

/// Discovered `_block_k::ComputeBlock` (subtrait of `Dtt::ComputeBlock`) with
/// its `Capture` supertrait, mandatory `__Return` associated type, and ordered
/// `let` binding names.
#[derive(Clone, Debug)]
pub struct ComputeBlockDef {
    /// Trait `DefId`.
    pub def_id: DefId,
    /// Owning `_block_k` module `DefId`.
    pub owner_mod: DefId,
    /// `Capture` supertrait `DefId` in `_block_k`.
    pub capture_trait: Option<DefId>,
    /// Mandatory `__Return` associated type `DefId`.
    pub return_assoc: DefId,
    /// Ordered `let` binding names preceding `__Return`.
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
                tcx.opt_parent(trait_did).and_then(|p| tcx.opt_parent(p))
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

impl_simple_global_trait!(AsTraitDef, dtt_as_trait, direct);
impl_simple_global_trait!(MotiveDef, dtt_motive, submod);
impl_simple_global_trait!(MatcherDef, dtt_matcher, submod);
impl_simple_global_trait!(InterfaceDef, dtt_interface, submod);
impl_simple_global_trait!(MatchInputDef, dtt_match_input, direct);
impl_simple_global_trait!(ArmCheckDef, dtt_arm_check, direct);
impl_simple_global_trait!(ReturnCheckDef, dtt_return_check, direct);

impl GlobalTraitCollect for HasElimDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_has_elim
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        tcx.opt_parent(trait_did).and_then(|p| tcx.opt_parent(p))
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        _kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let assocs = compat::assoc_items(tcx, def_id);
        let Some(elim_assoc) = assocs
            .iter()
            .find(|(_, did, kind)| {
                matches!(kind, ty::AssocKind::Type { .. })
                    && tcx.generics_of(*did).own_params.len() == 1
            })
            .map(|(_, did, _)| *did)
        else {
            return Err(AbiError {
                span: tcx.def_span(def_id),
                message: format!(
                    "[dtt] malformed domain `{}`: `HasElim` is missing its `Elim<M>` eliminator GAT",
                    compat::clean_def_path(tcx, owner_mod)
                ),
            });
        };
        let indices = assocs
            .into_iter()
            .filter(|(_, did, kind)| {
                matches!(kind, ty::AssocKind::Type { .. }) && *did != elim_assoc
            })
            .map(|(n, _, _)| n)
            .collect();
        Ok(Self {
            def_id,
            owner_mod,
            elim_assoc,
            indices,
        })
    }
}

impl GlobalTraitCollect for CanCallDef {
    fn marker(kernel: &KernelDefs) -> DefId {
        kernel.dtt_can_call
    }
    fn owner_mod(tcx: TyCtxt<'_>, trait_did: DefId) -> Option<DefId> {
        tcx.opt_parent(trait_did)
    }
    fn from_trait(
        tcx: TyCtxt<'_>,
        _kernel: &KernelDefs,
        def_id: DefId,
        owner_mod: DefId,
    ) -> Result<Self, AbiError> {
        let out_assoc = compat::assoc_items(tcx, def_id)
            .into_iter()
            .find(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(_, d, _)| d);
        Ok(Self {
            def_id,
            owner_mod,
            out_assoc,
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
            .find(|&sup| sup != kernel.dtt_compute_block && tcx.parent(sup) == owner_mod);
        let assoc_types: Vec<(Symbol, DefId)> = compat::assoc_items(tcx, def_id)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(n, d, _)| (n, d))
            .collect();
        let Some((_, return_assoc)) = assoc_types.last().copied() else {
            return Err(AbiError {
                span: tcx.def_span(def_id),
                message: format!(
                    "[dtt] malformed compute block `{}`: `ComputeBlock` is missing its mandatory `__Return` associated type",
                    compat::clean_def_path(tcx, owner_mod)
                ),
            });
        };
        let let_names = assoc_types[..assoc_types.len() - 1]
            .iter()
            .map(|(n, _)| *n)
            .collect();
        Ok(Self {
            def_id,
            owner_mod,
            capture_trait,
            return_assoc,
            let_names,
        })
    }
}

/// Statically typed database of every subtrait of the 10 global `Dtt::*`
/// kernel marker traits, each keyed by its owning DTT module `DefId`.
#[derive(Clone, Debug)]
pub struct GlobalTraits {
    /// Domain module `DefId` → [`AsTraitDef`].
    pub as_traits: HashMap<DefId, AsTraitDef>,
    /// Domain module `DefId` → [`MotiveDef`].
    pub motives: HashMap<DefId, MotiveDef>,
    /// Domain module `DefId` → [`MatcherDef`].
    pub matchers: HashMap<DefId, MatcherDef>,
    /// Domain module `DefId` → [`HasElimDef`].
    pub has_elims: HashMap<DefId, HasElimDef>,
    /// Domain module `DefId` → [`InterfaceDef`].
    pub interfaces: HashMap<DefId, InterfaceDef>,
    /// `zfn` / `decl zfn` module `DefId` → [`CanCallDef`].
    pub can_calls: HashMap<DefId, CanCallDef>,
    /// `_block_k` module `DefId` → [`ComputeBlockDef`].
    pub compute_blocks: HashMap<DefId, ComputeBlockDef>,
    /// `_match_k` module `DefId` → [`MatchInputDef`].
    pub match_inputs: HashMap<DefId, MatchInputDef>,
    /// `_match_k` module `DefId` → [`ArmCheckDef`].
    pub arm_checks: HashMap<DefId, ArmCheckDef>,
    /// `zfn` / `decl zfn` module `DefId` → [`ReturnCheckDef`].
    pub return_checks: HashMap<DefId, ReturnCheckDef>,
}

impl GlobalTraits {
    /// Discover every subtrait of all 10 global `Dtt::*` kernel marker traits
    /// across the crate graph, returning `(GlobalTraits, Vec<AbiError>)`.
    pub(super) fn discover(tcx: TyCtxt<'_>, kernel: &KernelDefs) -> (Self, Vec<AbiError>) {
        let all_traits: Vec<(DefId, Vec<DefId>)> = compat::all_traits_in_crate_graph(tcx)
            .into_iter()
            .map(|tr_did| (tr_did, compat::explicit_supertrait_def_ids(tcx, tr_did)))
            .collect();

        let as_traits = AsTraitDef::collect_all(tcx, kernel, &all_traits);
        let motives = MotiveDef::collect_all(tcx, kernel, &all_traits);
        let matchers = MatcherDef::collect_all(tcx, kernel, &all_traits);
        let has_elims = HasElimDef::collect_all(tcx, kernel, &all_traits);
        let interfaces = InterfaceDef::collect_all(tcx, kernel, &all_traits);
        let can_calls = CanCallDef::collect_all(tcx, kernel, &all_traits);
        let compute_blocks = ComputeBlockDef::collect_all(tcx, kernel, &all_traits);
        let match_inputs = MatchInputDef::collect_all(tcx, kernel, &all_traits);
        let arm_checks = ArmCheckDef::collect_all(tcx, kernel, &all_traits);
        let return_checks = ReturnCheckDef::collect_all(tcx, kernel, &all_traits);

        let errors: Vec<AbiError> = [
            as_traits.errors,
            motives.errors,
            matchers.errors,
            has_elims.errors,
            interfaces.errors,
            can_calls.errors,
            compute_blocks.errors,
            match_inputs.errors,
            arm_checks.errors,
            return_checks.errors,
        ]
        .into_iter()
        .flatten()
        .collect();

        let traits = Self {
            as_traits: as_traits.items,
            motives: motives.items,
            matchers: matchers.items,
            has_elims: has_elims.items,
            interfaces: interfaces.items,
            can_calls: can_calls.items,
            compute_blocks: compute_blocks.items,
            match_inputs: match_inputs.items,
            arm_checks: arm_checks.items,
            return_checks: return_checks.items,
        };
        (traits, errors)
    }
}
