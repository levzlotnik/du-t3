//! Statically typed module IDs and tagged references for [`super::Program`].
//!
//! Every DTT module category carries its own newtype ID (`ZenumId`,
//! `ZstructId`, `DeclZfnId`, `ZfnId`, `MatchId`, `BlockId`, `StructLitId`,
//! `AttachmentId`, `HoleId`), eliminating arity-0 kind enums and untyped
//! `DefId` mixing.

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::Ty;
use rustc_span::Symbol;

use crate::holes::HoleInfo;

use super::types::{
    AttachmentDef, BlockDef, DeclZfnDef, MatchDef, StructLitDef, ZenumDef, ZfnDef, ZstructDef,
};

/// Module `DefId` of a `zenum` inductive domain.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ZenumId(pub DefId);

/// Module `DefId` of a `zstruct` record domain.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ZstructId(pub DefId);

/// Module `DefId` of a `decl zfn` Pi signature domain.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct DeclZfnId(pub DefId);

/// Module `DefId` of a standalone `zfn` clause-function.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ZfnId(pub DefId);

/// Module `DefId` of a lowered `_match_k` capture module.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatchId(pub DefId);

/// Module `DefId` of a lowered `_block_k` compute-block module.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub DefId);

/// Module `DefId` of a lowered `_struct_k` struct-literal carrier module.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct StructLitId(pub DefId);

/// Module `DefId` of a lowered `adapters::pi_<hash>` attachment module.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct AttachmentId(pub DefId);

/// Module `DefId` of a lowered `holes::<name>` named typed-hole module.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct HoleId(pub DefId);

macro_rules! impl_id_def_id {
    ($($ty:ident),* $(,)?) => {
        $(
            impl $ty {
                /// Underlying rustc `DefId`.
                pub fn def_id(self) -> DefId {
                    self.0
                }
            }

            impl PartialOrd for $ty {
                fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
                    Some(self.cmp(other))
                }
            }

            impl Ord for $ty {
                fn cmp(&self, other: &Self) -> std::cmp::Ordering {
                    (self.0.krate.as_u32(), self.0.index.as_u32())
                        .cmp(&(other.0.krate.as_u32(), other.0.index.as_u32()))
                }
            }
        )*
    };
}

impl_id_def_id!(
    ZenumId,
    ZstructId,
    DeclZfnId,
    ZfnId,
    MatchId,
    BlockId,
    StructLitId,
    AttachmentId,
    HoleId,
);

/// Typed domain module identifier (`zenum`, `zstruct`, or `decl zfn`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum DomainId {
    /// An inductive `zenum` domain.
    Zenum(ZenumId),
    /// A record `zstruct` domain.
    Zstruct(ZstructId),
    /// A first-class `decl zfn` Pi signature domain.
    DeclZfn(DeclZfnId),
}

impl DomainId {
    /// Underlying rustc module `DefId`.
    pub fn def_id(self) -> DefId {
        match self {
            DomainId::Zenum(id) => id.0,
            DomainId::Zstruct(id) => id.0,
            DomainId::DeclZfn(id) => id.0,
        }
    }
}

/// Owner of a `CanCall` trait (`zfn` module or `decl zfn` Pi signature).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum CanCallOwner {
    /// A standalone `zfn` module.
    Zfn(ZfnId),
    /// A first-class `decl zfn` Pi signature module.
    DeclZfn(DeclZfnId),
}

impl CanCallOwner {
    /// Underlying module `DefId` owning `CanCall`.
    pub fn mod_id(self) -> DefId {
        match self {
            CanCallOwner::Zfn(id) => id.0,
            CanCallOwner::DeclZfn(id) => id.0,
        }
    }
}

/// Target of a `Dtt::ExprKind::Zfn` term token: either a standalone `zfn`'s
/// `AsTerm` or a named attachment handle struct.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ZfnTarget {
    /// A standalone `zfn` module (`Fn::AsTerm`).
    Standalone(ZfnId),
    /// A named attachment handle struct (`impl Name = ... as Sig(...)`).
    NamedHandle(DefId),
}

impl ZfnTarget {
    /// Underlying `DefId` (the `zfn` module or the handle struct).
    pub fn def_id(self) -> DefId {
        match self {
            ZfnTarget::Standalone(id) => id.0,
            ZfnTarget::NamedHandle(id) => id,
        }
    }

    /// Extract the owning standalone [`ZfnId`], if this target is not a named handle.
    pub fn as_zfn(self) -> Option<ZfnId> {
        match self {
            ZfnTarget::Standalone(id) => Some(id),
            ZfnTarget::NamedHandle(_) => None,
        }
    }
}

/// Immediate module enclosing a `_match_k` capture module.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchOwner {
    /// Directly inside a standalone `zfn`.
    Zfn(ZfnId),
    /// Nested inside an outer `_match_j` arm.
    Match(MatchId),
    /// Nested inside a `_block_k` compute block.
    Block(BlockId),
    /// Nested inside a `_struct_k` struct literal.
    StructLit(StructLitId),
}

impl MatchOwner {
    /// Underlying module `DefId`.
    pub fn def_id(self) -> DefId {
        match self {
            MatchOwner::Zfn(id) => id.0,
            MatchOwner::Match(id) => id.0,
            MatchOwner::Block(id) => id.0,
            MatchOwner::StructLit(id) => id.0,
        }
    }
}

/// Scrutinee classification of a `_match_k` module, recovered directly from
/// `_match_k::Input`, `_match_k::Matcher`, and the enclosing eliminator call.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MatchScrut<'tcx> {
    /// Matching an ambient parameter at `slot` in `_match_k::Input`.
    Param {
        /// Zero-based slot index in `_match_k::Input`.
        slot: usize,
        /// Parameter identifier in `_match_k::Input`.
        name: Symbol,
    },
    /// Matching an arbitrary expression bound as `__Scrut` at `slot`.
    Expr {
        /// Zero-based slot index of `__Scrut` in `_match_k::Input`.
        slot: usize,
        /// Scrutinee expression `Ty<'tcx>` recovered from
        /// `<Scrut as HasElim>::Elim<Matcher<...>>`, when available.
        scrut_ty: Option<Ty<'tcx>>,
    },
}

impl<'tcx> MatchScrut<'tcx> {
    /// Zero-based slot index of the scrutinee in `_match_k::Input`.
    pub fn slot(&self) -> usize {
        match self {
            MatchScrut::Param { slot, .. } | MatchScrut::Expr { slot, .. } => *slot,
        }
    }

    /// Associated-type name of the scrutinee in `_match_k::Input`.
    pub fn input_name(&self) -> Symbol {
        match self {
            MatchScrut::Param { name, .. } => *name,
            MatchScrut::Expr { .. } => Symbol::intern("__Scrut"),
        }
    }
}

/// Body shape of a standalone `zfn` module.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ZfnBody {
    /// Direct body (expression, expression-scrutinee match, `let` block, or
    /// struct literal) carrying `_ReturnCheck`.
    Direct {
        /// `impl Dtt::Eval for App<...>`.
        eval_impl: Option<LocalDefId>,
        /// `impl _ReturnCheck<...> for App<...>`.
        return_check_impl: Option<LocalDefId>,
    },
    /// Top-level parameter `match` delegating directly to `_match_0`.
    Match {
        /// `impl Dtt::Eval for App<...>`.
        eval_impl: Option<LocalDefId>,
        /// The top-level `_match_0` module.
        match_id: MatchId,
    },
}

/// Typed module identifier stored in [`super::Program::modules`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ModuleId {
    /// A `zenum` domain module.
    Zenum(ZenumId),
    /// A `zstruct` domain module.
    Zstruct(ZstructId),
    /// A `decl zfn` signature module.
    DeclZfn(DeclZfnId),
    /// A standalone `zfn` module.
    Zfn(ZfnId),
    /// A `_match_k` capture module.
    Match(MatchId),
    /// A `_block_k` compute-block module.
    Block(BlockId),
    /// A `_struct_k` struct-literal module.
    StructLit(StructLitId),
    /// A `adapters::pi_<hash>` attachment module.
    Attachment(AttachmentId),
    /// A `holes::<name>` named typed-hole module.
    Hole(HoleId),
}

impl ModuleId {
    /// Underlying rustc module `DefId`.
    pub fn def_id(self) -> DefId {
        match self {
            ModuleId::Zenum(id) => id.0,
            ModuleId::Zstruct(id) => id.0,
            ModuleId::DeclZfn(id) => id.0,
            ModuleId::Zfn(id) => id.0,
            ModuleId::Match(id) => id.0,
            ModuleId::Block(id) => id.0,
            ModuleId::StructLit(id) => id.0,
            ModuleId::Attachment(id) => id.0,
            ModuleId::Hole(id) => id.0,
        }
    }
}

/// Typed borrowed reference returned by [`super::Program::module`].
#[derive(Copy, Clone, Debug)]
pub enum ModuleRef<'a, 'tcx> {
    /// A `zenum` domain definition.
    Zenum(&'a ZenumDef),
    /// A `zstruct` domain definition.
    Zstruct(&'a ZstructDef),
    /// A `decl zfn` signature definition.
    DeclZfn(&'a DeclZfnDef),
    /// A standalone `zfn` definition.
    Zfn(&'a ZfnDef),
    /// A `_match_k` capture definition.
    Match(&'a MatchDef<'tcx>),
    /// A `_block_k` compute-block definition.
    Block(&'a BlockDef<'tcx>),
    /// A `_struct_k` struct-literal definition.
    StructLit(&'a StructLitDef<'tcx>),
    /// An ad-hoc attachment definition.
    Attachment(&'a AttachmentDef<'tcx>),
    /// A named typed-hole definition and deep-embedded `'tcx` analysis.
    Hole(&'a HoleInfo<'tcx>),
}

/// Borrowed reference to any domain definition (`zenum`, `zstruct`, or `decl zfn`).
#[derive(Copy, Clone, Debug)]
pub enum DomainRef<'a> {
    /// A `zenum` domain.
    Zenum(&'a ZenumDef),
    /// A `zstruct` domain.
    Zstruct(&'a ZstructDef),
    /// A `decl zfn` signature domain.
    DeclZfn(&'a DeclZfnDef),
}

impl<'a> DomainRef<'a> {
    /// Typed domain ID.
    pub fn id(&self) -> DomainId {
        match self {
            DomainRef::Zenum(z) => DomainId::Zenum(z.id),
            DomainRef::Zstruct(s) => DomainId::Zstruct(s.id),
            DomainRef::DeclZfn(d) => DomainId::DeclZfn(d.id),
        }
    }

    /// Underlying domain module `DefId`.
    pub fn mod_id(&self) -> DefId {
        self.id().def_id()
    }

    /// Domain `AsType` struct `DefId`.
    pub fn as_type(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.as_type,
            DomainRef::Zstruct(s) => s.as_type,
            DomainRef::DeclZfn(d) => d.as_type,
        }
    }

    /// Domain `elim::Matcher` trait `DefId`.
    pub fn matcher_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.matcher_trait,
            DomainRef::Zstruct(s) => s.matcher_trait,
            DomainRef::DeclZfn(d) => d.matcher_trait,
        }
    }

    /// Domain `elim::Motive` trait `DefId`.
    pub fn motive_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.motive_trait,
            DomainRef::Zstruct(s) => s.motive_trait,
            DomainRef::DeclZfn(d) => d.motive_trait,
        }
    }

    /// Domain `elim::HasElim` trait `DefId`.
    pub fn has_elim(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.has_elim,
            DomainRef::Zstruct(s) => s.has_elim,
            DomainRef::DeclZfn(d) => d.has_elim,
        }
    }

    /// Domain `elim::HasElim::Elim` associated type `DefId`.
    pub fn elim_assoc(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.elim_assoc,
            DomainRef::Zstruct(s) => s.elim_assoc,
            DomainRef::DeclZfn(d) => d.elim_assoc,
        }
    }

    /// Domain `AsTrait` trait `DefId`.
    pub fn as_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.as_trait,
            DomainRef::Zstruct(s) => s.as_trait,
            DomainRef::DeclZfn(d) => d.as_trait,
        }
    }

    /// Canonical introduction struct `DefId`s allowed to inhabit this domain.
    pub fn canonical_intros(&self) -> Vec<DefId> {
        match self {
            DomainRef::Zenum(z) => z.ctors.iter().map(|c| c.def_id).collect(),
            DomainRef::Zstruct(s) => vec![s.data],
            DomainRef::DeclZfn(d) => vec![d.lambda],
        }
    }
}
