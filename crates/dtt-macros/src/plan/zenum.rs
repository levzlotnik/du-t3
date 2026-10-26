//! The zenum plan — the emission IR (T4). Every decision is made here as
//! data: `analyze/zenum.rs` resolves the surface into these types and
//! `emit/zenum.rs` only prints (full_project §`dtt-macros`). The shape is
//! the probe-07 emission (List/Nat: formation/intro/the promotion blankets
//! + the elim hook) extended with the motive machinery the rework's §zenum
//! template mandates, at the validated spellings — p16's List::elim
//! (the fiber ATB + the coords-as-trait-params motive) and p13's conv
//! routing (the double projection + the recursion clause), per FINDINGS §4.

use proc_macro2::{Ident, Span};

use super::zstruct::SiteBound;

/// The InferType policy (FINDINGS §2, emission law 5). The probes' ruling:
/// a coordinated domain (an abstract endpoint `X: AsTrait` can sit in
/// `TypeCheck` position) needs the **domain-wide promotion blanket** over
/// `AsTrait` members — the only form that discharges it; a fixed-level,
/// telescope-less domain uses **per-ctor implants**. Two domain-wide
/// blankets in one crate are E0119 (coherence cannot refute
/// `L: A::AsTrait ∧ L: B::AsTrait` across two privately-sealed AsTraits) —
/// the block-level analysis pass flags the second (`analyze::plan_block`).
///
/// **[T4 rustc finding — E0210]** the crate split orphan-blocks the
/// domain blanket in the USER crate: `impl<L: AsTrait> dtt::InferType for
/// L` has a foreign trait and a generic Self (no local type in covered
/// position) — it was legal in the single-file probes only because
/// `InferType` lived in the same crate. Every user-crate zenum therefore
/// falls back to the p07 Nat form (per-ctor implants), and an abstract
/// member that must satisfy `TypeCheck<AsType<..>>` carries the judgement
/// bound explicitly (`L: AsTrait<..> + dtt::InferType<Type = AsType<..>>`
/// — rustc's own suggested spelling, captured in probe-06's
/// err-noblanket). `DomainBlanket` stays in the ledger for the driver era
/// (a domain emitted into a crate where `InferType` is local — e.g. the
/// kernel's own); `analyze::plan_block`'s law-5 guard stays with it.
#[derive(Debug)]
pub enum InferTypePolicy {
    /// `impl<L: AsTrait> dtt::InferType for L` — the p06-validated
    /// single-crate form (probe-07's List). **Not emittable in the user
    /// crate** (E0210, the T4 finding above); retained for the ledger and
    /// the block-level law-5 guard.
    #[allow(dead_code)]
    DomainBlanket,
    /// per-ctor `impl dtt::InferType for Ctor<..>` — the p07 Nat fallback;
    /// concrete-headed (the ctor is local), so it is always orphan-legal.
    /// The post-split policy for EVERY user-crate zenum.
    PerCtor,
}

/// The declared universe level — a constant (`dtt::Lx`) or a `Universe`
/// coordinate, spelled per site by the template (plain at the `AsType`
/// impl and the per-ctor implants, `<P as super::AsTrait>::{coord}` at the
/// elim hook's `InU`, `<L as AsTrait>::{coord}` at the domain blanket).
#[derive(Debug)]
pub enum ZLevel {
    /// `Type<L1>` — the kernel constant, `dtt::Lx` at every site.
    Const {
        /// The kernel ident (`convention::kernel::L0`/`L1`/`L2`).
        name: &'static str,
        span: Span,
    },
    /// `Type<U>` — the level parameter, a `Universe` coordinate.
    Coord { name: Ident, span: Span },
}

/// One telescope coordinate — an `AsType` struct param, a leading
/// `AsTrait`/`Intro` ATB, and a promotion-blanket forward. `param_bound`
/// and `atb_bound` are the same surface bound resolved for their two sites
/// (AsType params and implant generics spell coordinates plainly; the
/// ATB decls Self-mention them — `type T: Type<Self::U>;`).
#[derive(Debug)]
pub struct ZCoord {
    pub name: Ident,
    pub span: Span,
    /// The AsType-struct-param / implant-generic site (plain mentions).
    pub param_bound: SiteBound,
    /// The AsTrait/Intro ATB-decl site (`Self::` mentions).
    pub atb_bound: SiteBound,
}

/// A ctor-argument bound, resolved for its two emission sites: the
/// intro-implant site (self-domain membership spelled `crate::{Name}::
/// AsTrait<..>` — the p02/p07 golden) and the motive-GAT/conv site
/// (`super::AsTrait<..>` — the p16 elim spelling).
#[derive(Debug)]
pub struct ZBound {
    pub implant: SiteBound,
    pub gat: SiteBound,
    /// The arg is a recursive occurrence of the domain itself (`Tail:
    /// List::AsTrait<..>` inside `zenum List`) — it gets an `IH_{arg}` GAT
    /// param in the motives and a recursion clause on the routing impls.
    pub recursive: bool,
}

/// One ctor argument: a telescope coordinate re-instantiated (`Nil<U, T>`)
/// or a fresh pattern binding (`Head: TypeCheck<T>`).
#[derive(Debug)]
pub enum ZArg {
    Coord { name: Ident },
    Binding { name: Ident, span: Span, bound: ZBound },
}

/// One constructor — a bound-free carrier struct, four implants
/// (Seal/Gate/SealIntro/Intro), and (per the InferType policy) a per-ctor
/// `InferType` implant.
#[derive(Debug)]
pub struct ZCtor {
    pub name: Ident,
    pub span: Span,
    pub args: Vec<ZArg>,
}

/// The entire zenum emission as data — the probe-07 module tree
/// (formation/intro/the promotion blanket + the InferType policy + the
/// elim/conv machinery), filled by `analyze/zenum.rs`, stamped by
/// `emit/zenum.rs`.
#[derive(Debug)]
pub struct ZenumPlan {
    pub name: Ident,
    pub span: Span,
    pub coords: Vec<ZCoord>,
    pub level: ZLevel,
    pub ctors: Vec<ZCtor>,
    pub infer_type: InferTypePolicy,
}
