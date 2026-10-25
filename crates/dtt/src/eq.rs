// ── Eq emission (renamed baseline, verbatim) ──
// The foundational zenum, hand-written per `dtt_design.md` ("foundational
// zenum"): Prop-tier formation (`AsProp`), `Refl` with the UIP implant
// (`type Y = X`) — a ctor implant, consumed by projection, never assumed —
// the promotion path, and the `PropFamily` elim hook. Ported verbatim
// (spellings unchanged) from `tmp/probe-16/base.rs` / `tmp/probe-15/pos.rs`.

mod sealed { pub trait Seal {} }

pub mod formation {
    use core::marker::PhantomData;
    use crate::univ::{InferUniv, Prop, Type, TypeCheck, Univ};

    pub trait Gate: super::sealed::Seal {}

    pub trait AsTrait: Gate {
        type U: Univ;
        type T: Type<Self::U>;
        type X: TypeCheck<Self::T>;
        type Y: TypeCheck<Self::T>;
    }

    pub struct AsProp<U: Univ, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>(
        PhantomData<fn() -> (U, T, X, Y)>,
    );
    impl<U: Univ, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>> Prop for AsProp<U, T, X, Y> {}
    impl<U: Univ, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>> InferUniv for AsProp<U, T, X, Y> {
        type Univ = crate::univ::L0;
    }
}
pub use formation::{AsProp, AsTrait};

pub mod intro {
    mod sealed { pub trait SealIntro {} }
    use core::marker::PhantomData;
    use crate::univ::{Type, TypeCheck, Univ};

    pub trait Intro: super::formation::Gate + sealed::SealIntro {
        type U: Univ;
        type T: Type<Self::U>;
        type X: TypeCheck<Self::T>;
        type Y: TypeCheck<Self::T>;
    }

    pub struct Refl<U: Univ, T: Type<U>, X: TypeCheck<T>>(PhantomData<fn() -> (U, T, X)>);

    impl<U: Univ, T: Type<U>, X: TypeCheck<T>> super::sealed::Seal for Refl<U, T, X> {}
    impl<U: Univ, T: Type<U>, X: TypeCheck<T>> super::formation::Gate for Refl<U, T, X> {}
    impl<U: Univ, T: Type<U>, X: TypeCheck<T>> sealed::SealIntro for Refl<U, T, X> {}
    impl<U: Univ, T: Type<U>, X: TypeCheck<T>> Intro for Refl<U, T, X> {
        type U = U;
        type T = T;
        type X = X;
        type Y = X;                       // ← the UIP implant
    }

    impl<U: Univ, T: Type<U>, X: TypeCheck<T>> crate::univ::InferProp for Refl<U, T, X> {
        type Prop = super::AsProp<U, T, X, X>;
    }
}
pub use intro::Refl;

// promotion blanket — p02 form
impl<I: intro::Intro> AsTrait for I {
    type U = <I as intro::Intro>::U;
    type T = <I as intro::Intro>::T;
    type X = <I as intro::Intro>::X;
    type Y = <I as intro::Intro>::Y;
}

pub mod elim {
    pub trait PropFamily<P: super::AsTrait>: crate::univ::PropFamily<InU = <P as super::AsTrait>::U> {}
}
pub use elim::PropFamily;
