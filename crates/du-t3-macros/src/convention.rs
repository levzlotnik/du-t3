//! The uniform DTT ABI: every fixed module, trait, type, and minted-helper
//! name in one place — the single source of truth shared conceptually by
//! `du-t3-macros` and `du-t3-driver`.

#![allow(dead_code)]

use proc_macro2::{Ident, Span};

/// Mint an identifier for a fixed ABI name carrying the given span.
pub fn ident(name: &str, span: Span) -> Ident {
    Ident::new(name, span)
}

/// Fixed submodule names emitted inside every domain (`zenum`, `zstruct`,
/// `decl zfn`) and inside `du_t3::Unit`.
pub mod modules {
    /// Formation position: seal, gate, and `AsType`.
    pub const FORMATION: &str = "formation";
    /// Private seal submodule inside `formation`.
    pub const SEAL: &str = "seal";
    /// Introduction position: constructors, or `Interface` + `Data`/`Lambda`.
    pub const INTRO: &str = "intro";
    /// Elimination position: `Motive`, `Matcher`, `HasElim`.
    pub const ELIM: &str = "elim";
    /// Conversion position: `HasElim` impls on canonical introductions.
    pub const CONV: &str = "conv";
}

/// Fixed trait, struct, and associated-type names of the uniform domain
/// contract and clause-function ABI.
pub mod names {
    /// Kernel type sort bound.
    pub const TYPE: &str = "Type";
    /// Kernel checking judgement.
    pub const TYPE_CHECK: &str = "TypeCheck";
    /// Kernel inference judgement.
    pub const INFER_TYPE: &str = "InferType";
    /// Kernel definitional-equality judgement (its subject is the first type
    /// argument, so a bare `AssertEq<L, R>` predicate means `L: AssertEq<R>`).
    pub const ASSERT_EQ: &str = "AssertEq";
    /// Kernel unit domain module.
    pub const UNIT: &str = "Unit";
    /// Kernel unit constructor.
    pub const TT: &str = "Tt";
    /// Kernel empty domain module.
    pub const VOID: &str = "Void";

    /// Self-hosted DTT meta-domain module (`du_t3::Dtt`).
    pub const DTT: &str = "Dtt";
    /// Meta-domain kind enum module (`Dtt::MetaKind`).
    pub const META_KIND: &str = "MetaKind";
    /// Meta-domain record module (`Dtt::Meta`).
    pub const META: &str = "Meta";
    /// Uniform construct discovery marker (`Dtt::IsDtt<Kind>`).
    pub const IS_DTT: &str = "IsDtt";
    /// Uniform domain term marker (`Dtt::IsDttTerm<Kind>`).
    pub const IS_DTT_TERM: &str = "IsDttTerm";
    /// Construct kind constructor for `zenum`.
    pub const KIND_ZENUM: &str = "Zenum";
    /// Construct kind constructor for `zstruct`.
    pub const KIND_ZSTRUCT: &str = "Zstruct";
    /// Construct kind constructor for `decl zfn`.
    pub const KIND_DECL_ZFN: &str = "DeclZfn";
    /// Construct kind constructor for `zfn`.
    pub const KIND_ZFN: &str = "Zfn";
    /// Hidden local metadata const emitted on lowered function/helper modules.
    pub const DTT_META: &str = "__DTT_META";

    /// Sealed supertrait inside `formation::seal`.
    pub const SEALED: &str = "Sealed";
    /// Public-to-name, sealed-to-implement gate trait.
    pub const GATE: &str = "Gate";
    /// Type-former struct (`{Dom}::AsType<...>`).
    pub const AS_TYPE: &str = "AsType";
    /// Point judgement trait (`{Dom}::AsTrait<...>`).
    pub const AS_TRAIT: &str = "AsTrait";
    /// Motive family trait (`{Dom}::Motive<...>`).
    pub const MOTIVE: &str = "Motive";
    /// Motive GAT (`type At<P: HasElim>: Type`).
    pub const AT: &str = "At";
    /// Exhaustive match-arms trait (`{Dom}::Matcher<...>`).
    pub const MATCHER: &str = "Matcher";
    /// Eliminator trait (`{Dom}::HasElim<...>: Sized`).
    pub const HAS_ELIM: &str = "HasElim";
    /// The eliminator GAT (`type Elim<M: Matcher>`).
    pub const ELIM_GAT: &str = "Elim";

    /// Record / function-body interface trait (`{Dom}::Interface<...>`).
    pub const INTERFACE: &str = "Interface";
    /// `zstruct` data carrier (`{Dom}::Data<..., I>`).
    pub const DATA: &str = "Data";
    /// `decl zfn` lambda carrier (`{Sig}::Lambda<..., I>`).
    pub const LAMBDA: &str = "Lambda";

    /// Clause-function input telescope trait (`Domain<TArgs...>`).
    pub const DOMAIN: &str = "Domain";
    /// Clause-function canonical input record (`Ind<AllArgs...>`).
    pub const IND: &str = "Ind";
    /// Clause-function evaluation judgement (`Eval<TArgs...>` or
    /// `Sig::Eval<TArgs..., Input>`).
    pub const EVAL: &str = "Eval";
    /// Clause-function output associated type.
    pub const OUT: &str = "Out";
    /// Direct-call type alias (`Callee::Call<Args...>`).
    pub const CALL: &str = "Call";
    /// Higher-order application alias (`Sig::Apply<TArgs..., F, TermArgs...>`).
    pub const APPLY: &str = "Apply";
    /// Local body marker struct for `zfn as Sig`.
    pub const BODY: &str = "Body";
    /// First-class term alias for `zfn as Sig` (`Sig::Lambda<TArgs..., Body>`).
    pub const AS_TERM: &str = "AsTerm";

    /// Compute-block capture trait (`Capture<TArgs...>`).
    pub const CAPTURE: &str = "Capture";
    /// Compute-block telescope trait (`ComputeBlock<TArgs...>`).
    pub const COMPUTE_BLOCK: &str = "ComputeBlock";
    /// Compute-block capture record (`LocalCapture<Caps...>`).
    pub const LOCAL_CAPTURE: &str = "LocalCapture";
    /// Compute-block result associated type.
    pub const BLOCK_RETURN: &str = "__Return";

    /// Anonymous struct-literal carrier struct.
    pub const CARRIER: &str = "Carrier";

    /// Prefix for inductive-hypothesis GAT parameters (`IH_{field}`).
    pub const IH_PREFIX: &str = "IH_";

    /// Receiver parameter name that `Self` desugars to inside an associated
    /// `zfn` of `impl Dom { ... }` (`__Self: Dom::AsTrait<...>`).
    pub const SELF_PARAM: &str = "__Self";
    /// Prefix of the hidden name under which a `macro_rules!` attached inside
    /// `impl Dom { ... }` is defined: `__du_t3_<Dom>_<name>_<hash>`, re-imported
    /// as `<name>`. A `pub` macro is `#[macro_export]`ed under this name (and
    /// hoisted to the crate root with it), so macros of the same name attached
    /// in different modules never collide there.
    pub const MACRO_EXPORT_PREFIX: &str = "__du_t3_";
}
