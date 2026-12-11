//! The self-hosted `Dtt` meta-domain (`ExprKind`, `MetaKind`, `Meta`, `IsDtt`,
//! `IsDttTerm`).

pub use crate::{Eval, Expr, InferType, IsDefEq, Type, TypeCheck};

/// The 17-constructor relational syntactic kind of every `Expr` (`Zenum`,
/// `ZenumCtor`, `Zstruct`, `ZstructData`, `Pi`, `PiLambda`, `Zfn`, `ZfnApp`,
/// `PiApp`, `PiAdapter`, `Motive`, `Matcher`, `MatchArm`, `StructCarrier`,
/// `Block`, `InternalType`, `Hole`), bootstrapped with the uniform
/// `{formation, intro, elim, conv}` `zenum` ABI so the driver can classify any
/// expression before querying `Eval`.
#[path = "expr_kind.rs"]
pub mod ExprKind;

/// The kind of a DTT construct (`Zenum`, `Zstruct`, `DeclZfn`, `Zfn`),
/// hand-written with the uniform `{formation, intro, elim, conv}` ABI.
#[path = "meta_kind.rs"]
pub mod MetaKind;

/// The `Dtt::Meta` record domain (`zstruct Meta { type Kind: MetaKind::AsTrait; }`),
/// hand-written with the uniform `{formation, intro, elim, conv}` ABI.
#[path = "meta.rs"]
pub mod Meta;

/// Uniform discovery marker trait implemented by every DTT construct.
pub trait IsDtt<Kind: MetaKind::AsTrait>: Meta::Interface<Kind = Kind> {}

/// Uniform term marker supertrait carried by every `{Dom}::AsTrait<...>`
/// and implemented on every canonical introduction (`Ctor` / `Data` /
/// `Lambda`), distinguishing DTT domain terms from ordinary Rust types.
pub trait IsDttTerm<Kind: MetaKind::AsTrait> {}
