//! Kernel regression teeth — ported from `tmp/probe-16/base.rs`.
//!
//! Compile-time assertions (`const _` items): the where-clauses of the
//! fully-concrete teeth are checked at definition (trivial bounds,
//! rust#48214), and the abstract-point teeth discharge at their call sites
//! inside the same block. The negative half of the kernel (the cap's E0277,
//! the coherence E0119s) is not unit-testable here.
//!
//! Not ported (out of scope for T1, backfilled by later tasks): the `q7_*`
//! List teeth (`List` is a zenum, macro-emitted in T3+) and `TNil`/`TCons`
//! (List-dependent fixtures).
#![allow(dead_code, unused_variables, unused_imports, unused_qualifications)]

use crate::univ;
use crate::univ::{Assert, InferType, L0, L1, L2, Max, Succ, Type, TypeCheck, Univ};
use crate::Eq;

pub struct TInt;
impl Type<L0> for TInt {}
pub struct I3;
impl InferType for I3 {
    type Univ = L0;
    type Type = TInt;
}

const _: () = {
    fn t_uip<U: Univ, T: Type<U>, X: TypeCheck<T>>()
    where <Eq::Refl<U, T, X> as Eq::AsTrait>::Y: Assert<X> {}
    fn t_uip_concrete() where <Eq::Refl<L0, TInt, I3> as Eq::AsTrait>::Y: Assert<I3> {}

    fn max_idem_l0() where Max<L0, L0>: Assert<L0> {}
    fn max_idem_l1() where Max<L1, L1>: Assert<L1> {}
    fn max_idem_l2() where Max<L2, L2>: Assert<L2> {}
    fn max_cross_a() where Max<L0, L1>: Assert<L1> {}
    fn max_cross_b() where Max<L1, L0>: Assert<L1> {}
    fn max_cross_c() where Max<L0, L2>: Assert<L2> {}
    fn max_cross_d() where Max<L2, L0>: Assert<L2> {}
    fn max_cross_e() where Max<L1, L2>: Assert<L2> {}
    fn max_cross_f() where Max<L2, L1>: Assert<L2> {}
    fn succ_l0() where Succ<L0>: Assert<L1> {}
    fn idem<U: Univ>() where U: univ::LMax<U> {}
    fn idem_call_concrete() { idem::<L1>(); }
    fn idem_call_abstract<U: Univ>() { idem::<U>(); }
    fn fold_chain<X: Type<univ::Max<L0, L0>>>() {}
    fn fold_chain_call() { fold_chain::<TInt>(); }
    fn fold_abs<U: Univ, X: Type<univ::Max<U, U>>>() where X: Type<U> {}
    fn fold_abs_call<U: Univ, X: Type<U>>() { fold_abs::<U, X>(); }
};

#[cfg(test)]
mod tests {
    use super::{I3, TInt};
    use crate::univ::{L0, L1, L2};

    #[test]
    fn level_markers_are_zero_sized_and_instantiable() {
        assert_eq!(core::mem::size_of::<L0>(), 0);
        assert_eq!(core::mem::size_of::<L1>(), 0);
        assert_eq!(core::mem::size_of::<L2>(), 0);
        let (_l0, _l1, _l2) = (L0, L1, L2);
    }

    #[test]
    fn eq_terms_are_zero_sized() {
        type R = crate::Eq::Refl<L0, TInt, I3>;
        type P = crate::Eq::AsProp<L0, TInt, I3, I3>;
        assert_eq!(core::mem::size_of::<R>(), 0);
        assert_eq!(core::mem::size_of::<P>(), 0);
    }
}
