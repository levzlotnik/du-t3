//! The uniform DTT ABI: every fixed trait, type, and minted-helper name the
//! emitters route through, in one place.

/// Fixed trait, struct, and associated-type names of the MLTT + NbE domain
/// contract and clause-function ABI.
pub mod names {
    /// Kernel syntax trait.
    pub const EXPR: &str = "Expr";
    /// Kernel syntax kind associated type on `Expr`.
    pub const EXPR_KIND_ASSOC: &str = "__DttExprKind";
    /// Kernel Tier-0 evaluation trait.
    pub const HAS_EVAL: &str = "HasEval";
    /// Kernel Tier-1 idempotent normal-form trait.
    pub const NORMAL_FORM: &str = "NormalForm";
    /// Kernel evaluation output associated type on `HasEval`.
    pub const NF_ASSOC: &str = "__NF";
    /// Sibling negative-polarity evaluation item suffix (`<Item>__LocalEval`).
    pub const LOCAL_EVAL_SUFFIX: &str = "__LocalEval";
    /// Sibling call-judgement trait suffix (`<Item>__CanCall`).
    pub const CAN_CALL_SUFFIX: &str = "__CanCall";
    /// Internal call-judgement trait name inside `__du_t3_compute_<Fn>`.
    pub const CAN_CALL_TRAIT: &str = "__CanCall";
    /// Output associated type on `Fn__CanCall`.
    pub const OUT_ASSOC: &str = "__Dtt_Out";
    /// Output associated type on `Arm*__CanCall`.
    pub const ARM_OUT_ASSOC: &str = "__Dtt_Arm_Out";
    /// Output associated type on `_block_k::Block__CanCall`.
    pub const BLOCK_OUT_ASSOC: &str = "__Dtt_Block_Out";
    /// Output associated type on `_match_k::Match__CanCall`.
    pub const MATCH_OUT_ASSOC: &str = "__Dtt_Match_Out";
    /// Sibling lambda token suffix (`<Item>__Lambda`).
    pub const LAMBDA_SUFFIX: &str = "__Lambda";
    /// Kernel type sort bound.
    pub const TYPE: &str = "Type";
    /// Kernel polymorphic value judgement (`OfType<T>`).
    pub const OF_TYPE: &str = "OfType";

    /// Expression kind tag for `zstruct` type formers (`Dtt::ExprKind::Zstruct`).
    pub const EXPR_KIND_ZSTRUCT: &str = "Zstruct";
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
    /// Introduction judgement trait (`{Dom}::Intro<...>`).
    pub const INTRO: &str = "Intro";
    /// Elimination judgement trait (`{Dom}::Elim<...>`).
    pub const ELIM: &str = "Elim";
    /// Canonical normal-form judgement trait (`{Dom}::Canonical<...>`).
    pub const CANONICAL: &str = "Canonical";
    /// Syntactic term judgement trait (`{Dom}::Term<...>`).
    pub const TERM: &str = "Term";
    /// Computable value judgement trait (`{Dom}::Value<...>`).
    pub const VALUE: &str = "Value";

    /// Record interface trait (`{Dom}::Interface<...>`).
    pub const INTERFACE: &str = "Interface";
    /// Pi witness interface associated type on `{Pi}::Canonical`.
    pub const PI_INTERFACE_ASSOC: &str = "__PiInterface";
    /// Pi application GAT name on `{Pi}::Interface`.
    pub const PI_APPLY: &str = "Apply";
    /// Pi canonical lambda carrier struct (`{Pi}::Lambda<...>`).
    pub const PI_LAMBDA: &str = "Lambda";
    /// Pi application expression struct (`{Pi}::App<...>`).
    pub const PI_APP: &str = "App";
    /// Pi uniform argument bound carrier prefix (`__Arg_0`, `__Arg_1`, ...).
    pub const PI_ARG_PREFIX: &str = "__Arg_";
    /// Pi uniform `Apply` precondition carrier trait (`__ApplyWhere`).
    pub const PI_APPLY_WHERE: &str = "__ApplyWhere";

    /// Zero-generic term token struct (`AsTerm`).
    pub const AS_TERM: &str = "AsTerm";
    /// Hidden compute module prefix (`__du_t3_compute_<Fn>`).
    pub const COMPUTE_MOD_PREFIX: &str = "__du_t3_compute_";

    /// Input telescope trait (`pub trait Input` on `_match_k`).
    pub const INPUT: &str = "Input";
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

    /// Receiver parameter name that `Self` desugars to inside an associated
    /// `zfn` of `impl Dom { ... }` (`__Self: Dom::Value<...>`).
    pub const SELF_PARAM: &str = "__Self";
    /// Prefix of the hidden name under which a `macro_rules!` attached inside
    /// `impl Dom { ... }` is defined: `__du_t3_<Dom>_<name>_<hash>`, re-imported
    /// as `<name>`.
    pub const MACRO_EXPORT_PREFIX: &str = "__du_t3_";
}
