//! The level algebra — ported verbatim (spellings unchanged) from the `univ`
//! module of `tmp/probe-16/base.rs`. Kernel rulings encoded here (FINDINGS §1):
//!   - `LSucc`: L0→L1, L1→L2 and NOTHING ELSE — no impl for `L2` is the Girard
//!     cap, enforced by unprovability at bound positions.
//!   - `LMax`: the 6 concrete CROSS rows (the 3 reflexive concrete rows are
//!     DELETED — E0119 against the blanket) PLUS the reflexive blanket
//!     `impl<U: Univ> LMax<U> for U { type Out = U; }` — sound because `Univ`
//!     is itself sealed, and load-bearing: the p16 Pi emits its level fold RAW,
//!     which at abstract points normalizes to the reflexive obligation
//!     `U: LMax<U>`; the concrete table cannot discharge that, the blanket can.
//!   - NO `LSucc` analog of the reflexive blanket (it would give `L2: LSucc`
//!     and break the cap).
//!   - `SealedLMax` is minted here as `LMax`'s supertrait, blanket-implemented
//!     for `U: Univ` inside the module.
//!
//! The alias bounds below (`Max<A: Univ, B: LMax<A>>`, …) are decorative by
//! design (FINDINGS §1: "alias bounds are decorative — obligations live on
//! impls"); they document the obligation shape verbatim from base.rs and are
//! not enforced at alias use sites — the kernel relies on that.
#![allow(type_alias_bounds)]

use super::seal;
use super::{InferType, InferUniv, L0, L1, L2, Univ};

pub trait LSucc: Univ { type Out: Univ; }
impl LSucc for L0 { type Out = L1; }
impl LSucc for L1 { type Out = L2; }
pub trait LMax<Other: Univ>: Univ + seal::SealedLMax { type Out: Univ; }
impl LMax<L1> for L0 { type Out = L1; }
impl LMax<L2> for L0 { type Out = L2; }
impl LMax<L0> for L1 { type Out = L1; }
impl LMax<L2> for L1 { type Out = L2; }
impl LMax<L0> for L2 { type Out = L2; }
impl LMax<L1> for L2 { type Out = L2; }
impl<U: Univ> seal::SealedLMax for U {}
impl<U: Univ> LMax<U> for U { type Out = U; }
pub type Max<A: Univ, B: LMax<A>> = <B as LMax<A>>::Out;
pub type Succ<A: LSucc> = <A as LSucc>::Out;
pub type OfTerm<T: InferType> = <T as InferType>::Univ;
pub type OfType<Ty: InferUniv> = <Ty as InferUniv>::Univ;
