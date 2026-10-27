//! The ABI: every fixed emitted name as a constant or small builder — the
//! single source of truth the emitters (T3+) and the future `dtt-driver`
//! read (the `dtt-abi` extraction site; full_project §`dtt-macros`).
//!
//! Emitters never inline a name. Every constant below exists VERBATIM in a
//! probe artifact (`tmp/`, the read-only archive); the source is noted per
//! constant. Typos here are protocol violations.
//!
//! The two zenum/Pi probes named in the task cover the inventory except two
//! names: `conv` and `PropMotive` — the four-layer Pi's conversion layer and
//! the Prop-tier motive — were validated in probe-15 (probe-16 restructured
//! the Pi and dropped the layers); the names stay pinned for the emitter.
#![allow(dead_code)] // consumed by emit/ from T3 onward; unit tests verify below.

use proc_macro2::{Ident, Span};

/// Mint the ident for a fixed name, carrying the node's surface span.
pub fn ident(name: &str, span: Span) -> Ident {
    Ident::new(name, span)
}

/// The fixed module names — the module shape every emitted node lowers into
/// (`pub mod {Name} { formation, intro, elim, conv }`).
pub mod modules {
    /// `pub mod formation` — tmp/probe-16/pos.rs:84 (`pub mod List::formation`).
    pub const FORMATION: &str = "formation";
    /// `pub mod intro` — tmp/probe-16/pos.rs:103.
    pub const INTRO: &str = "intro";
    /// `pub mod elim` — tmp/probe-16/pos.rs:157.
    pub const ELIM: &str = "elim";
    /// `pub mod conv` — tmp/probe-15/pos.rs:425 (the four-layer Pi).
    pub const CONV: &str = "conv";
}

/// Trait / carrier names minted by the emitters.
pub mod traits {
    /// `pub trait Gate: super::sealed::Seal` — p16:88.
    pub const GATE: &str = "Gate";
    /// The bound-position spelling of a type — p16:90.
    pub const AS_TRAIT: &str = "AsTrait";
    /// The term-position spelling (the type former) — p16:95.
    pub const AS_TYPE: &str = "AsType";
    /// The Prop-tier AsType — p16:193 (`Eq::formation::AsProp`).
    pub const AS_PROP: &str = "AsProp";
    /// The decl's term telescope (the record) — p16:284.
    pub const DOMAIN: &str = "Domain";
    /// The downstream impl target — p16:317.
    pub const INTERFACE: &str = "Interface";
    /// The Pi's (single) intro form — p16:324.
    pub const LAMBDA: &str = "Lambda";
    /// The Pi's elimination GAT — p16:306.
    pub const COMPUTE: &str = "Compute";
    /// The phantom motive key (open) — p16:257.
    pub const TYPE_MOTIVE: &str = "TypeMotive";
    /// The Prop-tier motive — p15:398.
    pub const PROP_MOTIVE: &str = "PropMotive";
    /// The elim hook / the decl family over Domain points — p16:160.
    pub const TYPE_FAMILY: &str = "TypeFamily";
    /// The Prop-tier elim hook — p16:241 (`Eq::elim::PropFamily`).
    pub const PROP_FAMILY: &str = "PropFamily";
    /// Spelling-2's witnessed domain (the TypeInd ATB) — p16:272.
    pub const TYPE_MOTIVE_DOMAIN: &str = "TypeMotiveDomain";
    /// The zenum ctor intro trait — p07:120 (`pub trait Intro`).
    pub const INTRO: &str = "Intro";
    /// The decl family's output ATB — p16:261 (`type Out: List::AsTrait<..>`
    /// — the ListBinOp family); the arms fill it (p16:387 `type Out = L2`)
    /// and the subscription double-projects it (p16:464 `::Out`).
    pub const OUT: &str = "Out";
    /// The eliminator term — p07:270 (`congr::Ind`, also `double::Ind`:410).
    pub const IND: &str = "Ind";
    /// The intro-local seal — `mod sealed { pub trait SealIntro {} }` inside
    /// `List::intro` — p07:117.
    pub const SEAL_INTRO: &str = "SealIntro";
    /// The Type-tier eliminator term — `pub struct TypeInd<M: TypeMotive, F:
    /// AsTrait>` p15:403; the T4 emission sites also spell it as the ATB /
    /// impl value — p16:275 (`type TypeInd: TypeFamily<..>`), p16:423/435
    /// (`type TypeInd = Arm__Nil<..>` / `Arm__Cons<..>`).
    pub const TYPE_IND: &str = "TypeInd";
    /// The Prop-tier eliminator term — `pub struct PropInd<M: PropMotive, F:
    /// AsTrait>` p15:404, re-exported p15:451.
    pub const PROP_IND: &str = "PropInd";
    /// The zstruct intro carrier — `pub struct Data<I: Interface>` — p10:641.
    pub const DATA: &str = "Data";
    /// The congr delegation's family — `pub trait CTrait<..>:
    /// Eq::PropFamily<H_Eq> { type Out: Eq::AsTrait<..> }` —
    /// tmp/probe-06/pos-fixed.rs:244 (FINDINGS §3): the conclusion stated
    /// as ATBs at the abstract point; `Out` a projection, never a value.
    pub const CTRAIT: &str = "CTrait";
    /// The delegation's sealed iota site — `pub trait AuxC<..>:
    /// aux_seal::AuxSeal { type Out: .. }` — pos-fixed.rs:272: pub+sealed
    /// (a rogue iota is E0277), the SOLE value-writing site (the diagonal
    /// `Refl` impl, pos-fixed.rs:293-297).
    pub const AUX_C: &str = "AuxC";
}

/// Fixed members of the module shape.
pub mod members {
    /// `mod sealed` — p16:80 (`mod List::sealed`).
    pub const SEALED: &str = "sealed";
    /// `pub trait Seal {}` — p16:81.
    pub const SEAL: &str = "Seal";
    /// `mod aux_seal` — the congr delegation's iota-seal module (private
    /// to the congr! site) — tmp/probe-06/pos-fixed.rs:269.
    pub const AUX_SEAL_MOD: &str = "aux_seal";
    /// `pub trait AuxSeal {}` — pos-fixed.rs:270 (the pub+sealed gate of
    /// `AuxC`, the delegation's sole value-writing site).
    pub const AUX_SEAL: &str = "AuxSeal";
}

/// Idents minted by fixed rules at subscription/elimination sites.
pub mod minted {
    use proc_macro2::{Ident, Span};

    /// The motive key: the AsTrait/Interface `M` ATB (p16:305/320, bound to
    /// the phantom `TypeMotive`) and the body's witness — p16:357 (`pub
    /// struct M`).
    pub const M: &str = "M";
    /// The input record — p16:361 (`pub struct InputRec<L1, L2>`).
    pub const INPUT_REC: &str = "InputRec";
    /// The ctor-keyed arm handler prefix — p16:370 (`Arm__Nil`, `Arm__Cons`).
    pub const ARM: &str = "Arm__";
    /// The capture motive wrapper — p16:443.
    pub const CAP_MOTIVE: &str = "CapMotive";
    /// The match capture — p16:442.
    pub const CAPTURE: &str = "Capture";
    /// `Lambda<Body<..>>` alias — p16:466 (`pub type Fn<U, T>`).
    pub const FN: &str = "Fn";
    /// THE call surface — p16:342 (`pub type Apply<F, Input>`).
    pub const APPLY: &str = "Apply";
    /// The subscription's interface carrier — p16:454 (`pub struct
    /// Body<U, T>`), p16:466 (`Fn<U, T> = Lambda<Body<U, T>>`).
    pub const BODY: &str = "Body";
    /// The capture motive wrapper's param — p16:443 (`pub struct
    /// CapMotive<C>`).
    pub const CAP_PARAM: &str = "C";
    /// The raw fold alias — p16:292 (`pub type InU<U, T> = Max<…>`).
    pub const IN_U: &str = "InU";
    /// `I` — the zstruct Interface param (`Data<I: Interface>`, p10:641).
    pub const IFACE_PARAM: &str = "I";
    /// `D` — the zstruct mod-root projection param (`pub type Entity<D>`,
    /// p10:676).
    pub const PROJ_PARAM: &str = "D";
    /// `P` — the zstruct elim hook's point param (`TypeFamily<P: AsTrait>`,
    /// p10:671) and the zenum elim hook's (`TypeFamily<P: super::AsTrait>`,
    /// p07:168).
    pub const POINT_PARAM: &str = "P";
    /// `I` — the promotion blanket's param (`impl<I: intro::Intro> AsTrait
    /// for I`, p07:155).
    pub const INTRO_PARAM: &str = "I";
    /// `L` — the InferType domain blanket's param (`impl<L: AsTrait>
    /// crate::univ::InferType for L`, p07:161).
    pub const BLANKET_PARAM: &str = "L";
    /// `M` — the eliminator terms' motive param (`Ind<M: Motive, P>`,
    /// p13:585; also p16:357's body motive key).
    pub const MOTIVE_PARAM: &str = "M";
    /// `IH_` — the inductive-hypothesis GAT-param prefix (p13:582 `IH_N`,
    /// p16:168 `IH_Tail`; the original doc's emission law 5).
    pub const IH: &str = "IH_";
    /// `Input` — the Pi's elimination GAT param (p16:306 `type
    /// Compute<Input: ..>`, p16:321 the Interface's; also `Apply<F, Input>`,
    /// p16:342).
    pub const INPUT: &str = "Input";
    /// `F` — the Apply alias's function param (p16:342 `pub type Apply<F,
    /// Input>`).
    pub const APPLY_F: &str = "F";

    /// `Arm__{Ctor}` — the ctor-keyed arm handler, per the fixed rule.
    pub fn arm(ctor: &str, span: Span) -> Ident {
        Ident::new(&format!("{ARM}{ctor}"), span)
    }

    /// `IH_{name}` — the inductive-hypothesis GAT param of a recursive ctor
    /// arg, per the fixed rule.
    pub fn ih(name: &str, span: Span) -> Ident {
        Ident::new(&format!("{IH}{name}"), span)
    }
}

/// Kernel names the emitted code references at the foundation crate's root
/// (`dtt::…` — the prelude re-exports, crates/dtt/src/lib.rs). The probes
/// were single files, so their spellings are `crate::univ::…`
/// (tmp/probe-10/pos.rs:609); the crate split (full_project §`dtt`) routes
/// them through the foundation crate.
pub mod kernel {
    /// The foundation crate — `dtt::Type`, `dtt::InferType`, …
    pub const CRATE: &str = "dtt";
    /// `pub trait Univ` — p10:64 (dtt: univ/mod.rs).
    pub const UNIV: &str = "Univ";
    /// `pub trait Type<W: Univ>` — p10:89.
    pub const TYPE: &str = "Type";
    /// `pub trait InferUniv` — p10:90.
    pub const INFER_UNIV: &str = "InferUniv";
    /// `pub trait InferType` — p10:91.
    pub const INFER_TYPE: &str = "InferType";
    /// `pub trait TypeCheck<Ty>` — p10:95.
    pub const TYPE_CHECK: &str = "TypeCheck";
    /// `pub trait TypeFamily` — p10:101.
    pub const TYPE_FAMILY: &str = "TypeFamily";
    /// `pub trait PropFamily` — dtt: univ/mod.rs:48 (p10:102).
    pub const PROP_FAMILY: &str = "PropFamily";
    /// `TypeFamily`'s scrutinee-level ATB — `InU` (p10:101).
    pub const IN_U: &str = "InU";
    /// `TypeFamily`'s output-level ATB — `OutU` (p10:101).
    pub const OUT_U: &str = "OutU";
    /// `pub trait Prop` — dtt: univ/mod.rs:43 (p10:100).
    pub const PROP: &str = "Prop";
    /// `InferUniv`/`InferType`'s ATB — `type Univ = ..;` (p10:92).
    pub const UNIV_ATB: &str = "Univ";
    /// `InferProp`'s ATB — `type Prop: Prop;` (dtt: univ/mod.rs:44) — the
    /// Prop-tier fiber ATB's name (`Eq::elim::PropFamily`'s guard, p11;
    /// spelled as the Pi hook's output ATB, p15:386).
    pub const PROP_ATB: &str = "Prop";
    /// `InferType`'s ATB — `type Type = ..;` (p10:93).
    pub const TYPE_ATB: &str = "Type";
    /// `pub struct L0` — p10:68.
    pub const L0: &str = "L0";
    /// `pub struct L1` — p10:69.
    pub const L1: &str = "L1";
    /// `pub struct L2` — p10:70.
    pub const L2: &str = "L2";
    /// `pub type Max<A: Univ, B: LMax<A>>` — p16:53 (dtt: univ/algebra.rs:41);
    /// the head of the RAW level fold (the InU alias body, p16:293).
    pub const MAX: &str = "Max";
    /// `pub type Succ<A: LSucc>` — p16:54 (dtt: univ/algebra.rs:42); the
    /// level fold's successor node (the legacy bound-binder rule — no
    /// Succ node in the coord fold, p16 §7e ruling 1).
    pub const SUCC: &str = "Succ";
    /// `pub type OfType<Ty: InferUniv>` — p16:70 (dtt: univ/algebra.rs:45);
    /// the level-of-a-type projection in the fold (p16:293).
    pub const OF_TYPE: &str = "OfType";
    /// `pub trait LSucc: Univ` — p16:41 (dtt: univ/algebra.rs:25); the
    /// Girard cap fn-trait (the Succ node's bound).
    pub const LSUCC: &str = "LSucc";
    /// `pub trait LMax<Other: Univ>` — p16:44 (dtt: univ/algebra.rs:29);
    /// the Max node's bound (the reflexive blanket discharges the golden's
    /// raw fold — FINDINGS §1).
    pub const LMAX: &str = "LMax";
    /// `pub type OfTerm<T: InferType> = <T as InferType>::Univ` — dtt:
    /// univ/algebra.rs:44 (the p15 level-of helpers, FINDINGS §1; also
    /// dtt_design_rework: `pub type OfTerm<Term: InferType>`). The `A = B`
    /// statement desugar's U coordinate: `U = OfTerm<A>` (the level of
    /// the equated terms' type — dtt_design_rework §Universe Levels).
    pub const OF_TERM: &str = "OfTerm";
    /// `pub mod Eq` — p16:177 (dtt: eq.rs); the Eq-sugar desugar target
    /// (`A = B` ↝ `dtt::Eq::AsTrait<X = A, Y = B>`).
    pub const EQ: &str = "Eq";
}

/// The kernel Eq domain's fixed names (crates/dtt/src/eq.rs — the
/// foundational zenum, hand-written; the desugar target of the `A = B`
/// statement sugar: `A = B` ↝ `dtt::Eq::AsTrait<U = .., T = .., X = A,
/// Y = B>`, dtt_design §zfn ret_type + dtt_design_rework §Universe
/// Levels). The T9 emitter fills the four ATB positions from
/// `plan::statement::EqCoords`.
pub mod eq {
    /// `type U: Univ` — eq.rs:17 (the level of the equated terms' type —
    /// the desugar's U coordinate).
    pub const U: &str = "U";
    /// `type T: Type<Self::U>` — eq.rs:18 (the equated terms' type — the
    /// desugar's T coordinate).
    pub const T: &str = "T";
    /// `type X: TypeCheck<Self::T>` — eq.rs:19 (the LHS coordinate).
    pub const X: &str = "X";
    /// `type Y: TypeCheck<Self::T>` — eq.rs:20 (the RHS coordinate; the
    /// Refl implant writes the UIP `type Y = X` — eq.rs:54, emission law
    /// 7: a ctor implant, consumed by projection, never assumed).
    pub const Y: &str = "Y";
    /// `pub struct Refl<U, T, X>` — eq.rs:45 (the sole ctor; the direct
    /// witness spelling of a proof body, `Eq::Refl<..>`).
    pub const REFL: &str = "Refl";
}

/// Names minted at the emission's user-crate boundary.
pub mod user {
    /// `crate::` — the prefix for surface-named traits inside the emitted
    /// module (`type E: crate::Entity;` — p10:615; the convention places the
    /// `dtt!` invocation — and the user traits — at the user crate's root).
    pub const CRATE: &str = "crate";
    /// `super::` — the intra-domain prefix (the elim/conv children naming
    /// the domain root's re-exports: `super::AsTrait`, `super::Nil<U, T>` —
    /// p16:167-170).
    pub const SUPER: &str = "super";
}

/// The phantom-data carrier spelling (p10:603/608:
/// `use core::marker::PhantomData;` … `PhantomData<fn() -> (E, V)>`).
pub mod carrier {
    /// The `PhantomData` ident.
    pub const PHANTOM_DATA: &str = "PhantomData";
    /// The import path — `core::marker`.
    pub const CORE: &str = "core";
    /// The import path's second segment.
    pub const MARKER: &str = "marker";
}
