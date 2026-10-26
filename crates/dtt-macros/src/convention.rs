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
    /// The eliminator term — p07:270 (`congr::Ind`, also `double::Ind`:410).
    pub const IND: &str = "Ind";
    /// The zstruct intro carrier — `pub struct Data<I: Interface>` — p10:641.
    pub const DATA: &str = "Data";
}

/// Fixed members of the module shape.
pub mod members {
    /// `mod sealed` — p16:80 (`mod List::sealed`).
    pub const SEALED: &str = "sealed";
    /// `pub trait Seal {}` — p16:81.
    pub const SEAL: &str = "Seal";
}

/// Idents minted by fixed rules at subscription/elimination sites.
pub mod minted {
    use proc_macro2::{Ident, Span};

    /// The body's motive-key witness — p16:357 (`pub struct M`).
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
    /// The raw fold alias — p16:292 (`pub type InU<U, T> = Max<…>`).
    pub const IN_U: &str = "InU";
    /// `I` — the zstruct Interface param (`Data<I: Interface>`, p10:641).
    pub const IFACE_PARAM: &str = "I";
    /// `D` — the zstruct mod-root projection param (`pub type Entity<D>`,
    /// p10:676).
    pub const PROJ_PARAM: &str = "D";
    /// `P` — the zstruct elim hook's point param (`TypeFamily<P: AsTrait>`,
    /// p10:671).
    pub const POINT_PARAM: &str = "P";

    /// `Arm__{Ctor}` — the ctor-keyed arm handler, per the fixed rule.
    pub fn arm(ctor: &str, span: Span) -> Ident {
        Ident::new(&format!("{ARM}{ctor}"), span)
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
    /// `TypeFamily`'s scrutinee-level ATB — `InU` (p10:101).
    pub const IN_U: &str = "InU";
    /// `InferUniv`/`InferType`'s ATB — `type Univ = ..;` (p10:92).
    pub const UNIV_ATB: &str = "Univ";
    /// `InferType`'s ATB — `type Type = ..;` (p10:93).
    pub const TYPE_ATB: &str = "Type";
    /// `pub struct L0` — p10:68.
    pub const L0: &str = "L0";
    /// `pub struct L1` — p10:69.
    pub const L1: &str = "L1";
    /// `pub struct L2` — p10:70.
    pub const L2: &str = "L2";
}

/// Names minted at the emission's user-crate boundary.
pub mod user {
    /// `crate::` — the prefix for surface-named traits inside the emitted
    /// module (`type E: crate::Entity;` — p10:615; the convention places the
    /// `dtt!` invocation — and the user traits — at the user crate's root).
    pub const CRATE: &str = "crate";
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
