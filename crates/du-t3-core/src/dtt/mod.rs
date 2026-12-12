//! The self-hosted `Dtt` meta-domain (`ExprKind`, the core judgements, and
//! the global marker supertraits classifying every emitted ABI trait).

pub use crate::{Eval, Expr, InferType, IsDefEq, Type, TypeCheck};

/// Global marker supertrait for every DTT domain's `AsTrait`.
pub trait AsTrait {}
impl<T: ?Sized> AsTrait for T {}

/// Global marker supertrait for every DTT domain's `elim::Motive`.
pub trait Motive {}
impl<T: ?Sized> Motive for T {}

/// Global marker supertrait for every DTT domain's `elim::Matcher`.
pub trait Matcher {}
impl<T: ?Sized> Matcher for T {}

/// Global marker supertrait for every DTT domain's `elim::HasElim`.
pub trait HasElim {}
impl<T: ?Sized> HasElim for T {}

/// Global marker supertrait for every `zstruct` / `decl zfn` `intro::Interface`.
pub trait Interface {}
impl<T: ?Sized> Interface for T {}

/// Global marker supertrait for every `zfn` / `decl zfn` `CanCall`.
pub trait CanCall {}
impl<T: ?Sized> CanCall for T {}

/// Global marker supertrait for every `_block_k::ComputeBlock`.
pub trait ComputeBlock {}
impl<T: ?Sized> ComputeBlock for T {}

/// Global marker supertrait for every `_match_k::Input`.
pub trait MatchInput {}
impl<T: ?Sized> MatchInput for T {}

/// Global marker supertrait for every `_match_k::ArmCheck`.
pub trait ArmCheck {}
impl<T: ?Sized> ArmCheck for T {}

/// Global marker supertrait for every `zfn::_ReturnCheck` and `decl zfn::ReturnCheck`.
pub trait ReturnCheck {}
impl<T: ?Sized> ReturnCheck for T {}

/// The 17-constructor relational syntactic kind of every `Expr` (`Zenum`,
/// `ZenumCtor`, `Zstruct`, `ZstructData`, `Pi`, `PiLambda`, `Zfn`, `ZfnApp`,
/// `PiApp`, `PiAdapter`, `Motive`, `Matcher`, `MatchArm`, `StructCarrier`,
/// `Block`, `InternalType`, `Hole`), bootstrapped with the uniform
/// `{formation, intro, elim, conv}` `zenum` ABI so the driver can classify any
/// expression before querying `Eval`.
#[path = "expr_kind.rs"]
pub mod ExprKind;
