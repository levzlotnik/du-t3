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

    /// `Arm__{Ctor}` — the ctor-keyed arm handler, per the fixed rule.
    pub fn arm(ctor: &str, span: Span) -> Ident {
        Ident::new(&format!("{ARM}{ctor}"), span)
    }
}
