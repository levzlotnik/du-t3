//! The uniform DTT ABI: every fixed trait, type, and minted-helper name the
//! emitters route through, in one place — the single source of truth shared
//! conceptually by `du-t3-macros` and `du-t3-driver`.

/// Fixed trait, struct, and associated-type names of the uniform domain
/// contract and `Expr` / `Eval` clause-function ABI.
pub mod names {
    /// Kernel syntax trait.
    pub const EXPR: &str = "Expr";
    /// Kernel syntax kind associated type on `Expr`.
    pub const EXPR_KIND_ASSOC: &str = "__DttExprKind";
    /// Kernel evaluation trait.
    pub const EVAL: &str = "Eval";
    /// Kernel evaluation output associated type on `Eval`.
    pub const EVAL_OUT_ASSOC: &str = "__DttEvalOut";
    /// Kernel type sort bound.
    pub const TYPE: &str = "Type";
    /// Kernel checking judgement.
    pub const TYPE_CHECK: &str = "TypeCheck";
    /// Attachment adapters container module (`pub mod adapters`).
    pub const ADAPTERS_MOD: &str = "adapters";
    /// Attachment adapter struct name (`pub struct Adapter`).
    pub const ADAPTER_STRUCT: &str = "Adapter";

    /// Expression kind tag for `zstruct` type formers (`Dtt::ExprKind::Zstruct`).
    pub const EXPR_KIND_ZSTRUCT: &str = "Zstruct";
    /// Expression kind tag for `decl zfn` Pi type formers (`Dtt::ExprKind::Pi`).
    pub const EXPR_KIND_PI: &str = "Pi";
    /// Expression kind tag for `zenum` type formers (`Dtt::ExprKind::Zenum`).
    pub const EXPR_KIND_ZENUM: &str = "Zenum";

    /// Named typed holes container module (`pub mod holes`).
    pub const HOLES_MOD: &str = "holes";
    /// Named typed hole carrier struct (`pub struct Hole<...>`).
    pub const HOLE_STRUCT: &str = "Hole";

    /// Public-to-name, sealed-to-implement gate trait.
    pub const GATE: &str = "Gate";
    /// Type-former struct (`{Dom}::AsType<...>`).
    pub const AS_TYPE: &str = "AsType";
    /// Point judgement trait (`{Dom}::AsTrait<...>`).
    pub const AS_TRAIT: &str = "AsTrait";

    /// Record / function-body interface trait (`{Dom}::Interface<...>`).
    pub const INTERFACE: &str = "Interface";

    /// Unevaluated application expression struct (`{Fn}::App<...>`).
    pub const APP: &str = "App";
    /// Zero-generic term token struct (`{Fn}::AsTerm`).
    pub const AS_TERM: &str = "AsTerm";
    /// Direct-call type alias (`Callee::Call<Args...>`).
    pub const CALL: &str = "Call";
    /// Public call judgement (`pub trait CanCall<...>`).
    pub const CAN_CALL: &str = "CanCall";

    /// Input telescope trait (`pub trait Input` on `decl zfn` and `_match_k`).
    pub const INPUT: &str = "Input";
    /// Strictly 0-generic return-type check trait (`pub trait ReturnCheck` on `decl zfn`).
    pub const RETURN_CHECK: &str = "ReturnCheck";
    /// Application-matcher carrier type former on `decl zfn`.
    pub const APPLY_AS_TYPE: &str = "ApplyAsType";
    /// Application-matcher constant motive on `decl zfn`.
    pub const APPLY_MOTIVE: &str = "ApplyMotive";
    /// Eliminator-driven application matcher on `decl zfn`.
    pub const APPLY_MATCHER: &str = "ApplyMatcher";

    /// Match-capture constant motive type former (`pub struct MatchAsType;`).
    pub const MATCH_AS_TYPE: &str = "MatchAsType";
    /// Match-capture definition-time arm return-type check trait (`pub trait ArmCheck`).
    pub const ARM_CHECK: &str = "ArmCheck";
    /// Arm record prefix inside `_match_k` (`pub struct Arm{Ctor}<...>`).
    pub const ARM_PREFIX: &str = "Arm";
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
    /// as `<name>`.
    pub const MACRO_EXPORT_PREFIX: &str = "__du_t3_";
}
