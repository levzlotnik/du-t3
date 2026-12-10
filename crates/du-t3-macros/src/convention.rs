//! The uniform DTT ABI: every fixed trait, type, and minted-helper name the
//! emitters route through, in one place — the single source of truth shared
//! conceptually by `du-t3-macros` and `du-t3-driver`.

/// Fixed trait, struct, and associated-type names of the uniform domain
/// contract and clause-function ABI.
pub mod names {
    /// Kernel type sort bound.
    pub const TYPE: &str = "Type";
    /// Kernel checking judgement.
    pub const TYPE_CHECK: &str = "TypeCheck";
    /// Kernel definitional-equality judgement (its subject is the first type
    /// argument, so a bare `AssertEq<L, R>` predicate means `L: AssertEq<R>`).
    pub const ASSERT_EQ: &str = "AssertEq";

    /// Construct discovery marker kind for `zstruct` (`Dtt::IsDtt<...>`).
    pub const KIND_ZSTRUCT: &str = "Zstruct";
    /// Construct discovery marker kind for `decl zfn`.
    pub const KIND_DECL_ZFN: &str = "DeclZfn";
    /// Construct discovery marker kind for `zenum`.
    pub const KIND_ZENUM: &str = "Zenum";

    /// Hidden local metadata const emitted on lowered helper modules.
    pub const DTT_META: &str = "__DTT_META";

    /// Public-to-name, sealed-to-implement gate trait.
    pub const GATE: &str = "Gate";
    /// Type-former struct (`{Dom}::AsType<...>`).
    pub const AS_TYPE: &str = "AsType";
    /// Point judgement trait (`{Dom}::AsTrait<...>`).
    pub const AS_TRAIT: &str = "AsTrait";

    /// Record / function-body interface trait (`{Dom}::Interface<...>`).
    pub const INTERFACE: &str = "Interface";

    /// Direct-call type alias (`Callee::Call<Args...>`).
    pub const CALL: &str = "Call";
    /// Higher-order application alias (`Sig::Apply<TArgs..., F, TermArgs...>`).
    pub const APPLY: &str = "Apply";

    /// Input telescope trait (`pub trait Input`).
    pub const INPUT: &str = "Input";
    /// Input bundle struct (`pub struct InputArgs<...>`).
    pub const INPUT_ARGS: &str = "InputArgs";
    /// Positional input judgement (`pub trait InInput<...>: Input<...>`).
    pub const IN_INPUT: &str = "InInput";
    /// Internal computation trait (`pub trait ImplCompute: Input`).
    pub const IMPL_COMPUTE: &str = "ImplCompute";
    /// Public domain trait (`pub trait Domain: Input`).
    pub const DOMAIN: &str = "Domain";
    /// Positional domain judgement (`pub trait InDomain<...>: Domain<...>`).
    pub const IN_DOMAIN: &str = "InDomain";
    /// Call-side input carrier (`pub trait Carrier<...>`).
    pub const CARRIER: &str = "Carrier";
    /// Public call judgement (`pub trait CanCall<...>`).
    pub const CAN_CALL: &str = "CanCall";
    /// Interface witness struct inside `zfn as Sig` (`pub struct Witness;`).
    pub const WITNESS: &str = "Witness";
    /// Match-capture constant motive type former (`pub struct DomainAsType;`).
    pub const DOMAIN_AS_TYPE: &str = "DomainAsType";
    /// Arm record prefix inside `_match_k` (`pub struct Arm{Ctor}<...>`).
    pub const ARM_PREFIX: &str = "Arm";
    /// Return-precondition pin prefix (`type __Pre0`, `type __Pre1`, ...).
    pub const PRE_PREFIX: &str = "__Pre";
    /// Scope-forwarding alias (`use ... as __scope`).
    pub const SCOPE_ALIAS: &str = "__scope";
    /// Owning-function forwarding alias (`use ... as __fn`).
    pub const FN_ALIAS: &str = "__fn";

    /// Compute-block result associated type.
    pub const BLOCK_RETURN: &str = "__Return";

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
