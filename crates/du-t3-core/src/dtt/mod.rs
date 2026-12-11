//! The self-hosted `Dtt` meta-domain (`ExprKind` and the core judgements).

pub use crate::{Eval, Expr, InferType, IsDefEq, Type, TypeCheck};

/// The 17-constructor relational syntactic kind of every `Expr` (`Zenum`,
/// `ZenumCtor`, `Zstruct`, `ZstructData`, `Pi`, `PiLambda`, `Zfn`, `ZfnApp`,
/// `PiApp`, `PiAdapter`, `Motive`, `Matcher`, `MatchArm`, `StructCarrier`,
/// `Block`, `InternalType`, `Hole`), bootstrapped with the uniform
/// `{formation, intro, elim, conv}` `zenum` ABI so the driver can classify any
/// expression before querying `Eval`.
#[path = "expr_kind.rs"]
pub mod ExprKind;
