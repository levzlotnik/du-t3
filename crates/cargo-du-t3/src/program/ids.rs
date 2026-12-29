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

/// Impl `DefId` of a Pi attachment (`impl Sig::Interface<...> for Target__Lambda`).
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

/// Lowering kind of a `_match_k` module (`Small`, `SmallBelow`, `Large`, or
/// `LargeBelow`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MatchKind {
    /// Standard small (term-level) elimination via `Dom::elim::small::Elim`.
    Small,
    /// Course-of-values small elimination via `Dom::below::BRecStep` / `BRecMatcher`.
    SmallBelow,
    /// Universe-bumped large (`Type`-level) elimination via `Dom::elim::large::Elim`.
    Large,
    /// Course-of-values large (`Type`-level) elimination via `Dom::below::BRecStep`
    /// with `SortBump` / `LargeInfer`.
    LargeBelow,
}

impl MatchKind {
    /// Whether this match targets the large (`Type`-level) eliminator sort.
    pub fn is_large(self) -> bool {
        matches!(self, MatchKind::Large | MatchKind::LargeBelow)
    }

    /// Whether this match uses Lean-style course-of-values `below::BRecStep`.
    pub fn is_below(self) -> bool {
        matches!(self, MatchKind::SmallBelow | MatchKind::LargeBelow)
    }
}

/// Target of a `Dtt::ExprKind::Zfn` term token: either a standalone `zfn`'s
/// `AsTerm` or a constructor lambda token struct.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ZfnTarget {
    /// A standalone `zfn` module (`Fn::AsTerm`).
    Standalone(ZfnId),
    /// A constructor lambda token struct (`{Dom}::intro::{Ctor}__Lambda`).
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
        /// `<Eval<Scrut> as Elim>::Rec<Matcher<...>>`, when available.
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
        /// `impl HasEval for Fn<...>`.
        eval_impl: Option<LocalDefId>,
        /// `impl _ReturnCheck<...> for Fn<...>`.
        return_check_impl: Option<LocalDefId>,
    },
    /// Top-level parameter `match` delegating directly to `_match_0`.
    Match {
        /// `impl HasEval for Fn<...>`.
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
    /// A Pi attachment carrier module.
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
    /// A Pi attachment definition.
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

    /// Domain `intro::Intro` trait `DefId`.
    pub fn intro_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.intro_trait,
            DomainRef::Zstruct(s) => s.intro_trait,
            DomainRef::DeclZfn(d) => d.intro_trait,
        }
    }

    /// Domain `Canonical` judgement trait `DefId`.
    pub fn canonical_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.canonical_trait,
            DomainRef::Zstruct(s) => s.canonical_trait,
            DomainRef::DeclZfn(d) => d.canonical_trait,
        }
    }

    /// Domain `Term` judgement trait `DefId`.
    pub fn term_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.term_trait,
            DomainRef::Zstruct(s) => s.term_trait,
            DomainRef::DeclZfn(d) => d.term_trait,
        }
    }

    /// Domain `Value` judgement trait `DefId`.
    pub fn value_trait(&self) -> DefId {
        match self {
            DomainRef::Zenum(z) => z.value_trait,
            DomainRef::Zstruct(s) => s.value_trait,
            DomainRef::DeclZfn(d) => d.value_trait,
        }
    }

    /// Domain `formation::Gate` trait `DefId`, if emitted.
    pub fn gate(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.gate,
            DomainRef::Zstruct(s) => s.gate,
            DomainRef::DeclZfn(d) => d.gate,
        }
    }

    /// Domain `formation::seal::Sealed` trait `DefId`, if emitted.
    pub fn sealed(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.sealed,
            DomainRef::Zstruct(s) => s.sealed,
            DomainRef::DeclZfn(d) => d.sealed,
        }
    }

    /// Domain `elim::small::Matcher` trait `DefId`, if present.
    pub fn small_matcher_trait(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => Some(z.small_matcher_trait),
            DomainRef::Zstruct(s) => Some(s.small_matcher_trait),
            DomainRef::DeclZfn(d) => d.small_matcher_trait,
        }
    }

    /// Domain `elim::small::Motive` trait `DefId`, if present.
    pub fn small_motive_trait(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => Some(z.small_motive_trait),
            DomainRef::Zstruct(s) => Some(s.small_motive_trait),
            DomainRef::DeclZfn(d) => d.small_motive_trait,
        }
    }

    /// Domain `elim::small::Elim` trait `DefId`, if present.
    pub fn small_elim_trait(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => Some(z.small_elim_trait),
            DomainRef::Zstruct(s) => Some(s.small_elim_trait),
            DomainRef::DeclZfn(d) => d.small_elim_trait,
        }
    }

    /// Domain `elim::small::Elim::Rec` associated type `DefId`, if present.
    pub fn small_elim_assoc(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => Some(z.small_elim_assoc),
            DomainRef::Zstruct(s) => Some(s.small_elim_assoc),
            DomainRef::DeclZfn(d) => d.small_elim_assoc,
        }
    }

    /// Domain `elim::large::Matcher` trait `DefId`, if present.
    pub fn large_matcher_trait(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.large_matcher_trait,
            DomainRef::Zstruct(s) => s.large_matcher_trait,
            DomainRef::DeclZfn(d) => d.large_matcher_trait,
        }
    }

    /// Domain `elim::large::Motive` trait `DefId`, if present.
    pub fn large_motive_trait(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.large_motive_trait,
            DomainRef::Zstruct(s) => s.large_motive_trait,
            DomainRef::DeclZfn(d) => d.large_motive_trait,
        }
    }

    /// Domain `elim::large::Elim::Rec` associated type `DefId`, if present.
    pub fn large_elim_assoc(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.large_elim_assoc,
            DomainRef::Zstruct(s) => s.large_elim_assoc,
            DomainRef::DeclZfn(d) => d.large_elim_assoc,
        }
    }

    /// Domain `elim::large::LargeInfer` trait `DefId`, if present.
    pub fn large_infer_trait(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.large_infer_trait,
            DomainRef::Zstruct(s) => s.large_infer_trait,
            DomainRef::DeclZfn(d) => d.large_infer_trait,
        }
    }

    /// Domain `elim::large::LargeInfer::__DttUnwrap` associated type `DefId`, if present.
    pub fn large_unwrap_assoc(&self) -> Option<DefId> {
        match self {
            DomainRef::Zenum(z) => z.large_unwrap_assoc,
            DomainRef::Zstruct(s) => s.large_unwrap_assoc,
            DomainRef::DeclZfn(d) => d.large_unwrap_assoc,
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
