//! First-class natural-number functions and generic list/vector combinators.

du_t3::setup!();
use du_t3::std::{TList, TNat, TVec};

du_t3::program! {
    use zfn TNat::{Add as _, Mul as _};

    /// Unary natural-number function signature.
    decl zfn NatFn {} <N: TNat::Value> -> TNat::Value;

    /// Increment.
    zfn Inc<N: TNat::Value>: TNat::Value {
        TNat::Succ<N>
    }

    impl zfn NatFn {} for Inc<N>;

    /// Double.
    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    impl zfn NatFn {} for Double<N>;

    /// Square.
    zfn Square<N: TNat::Value>: TNat::Value {
        TNat::Mul<N, N>
    }

    impl zfn NatFn {} for Square<N>;

    /// Map a first-class natural-number function over a list.
    zfn MapNat<
        F: NatFn::Value,
        L: TList::Value<TNat::AsType>,
    >: TList::Value<TNat::AsType> {
        use TList::intro::*;
        match L {
            Nil<TNat::AsType> => Nil<TNat::AsType>,
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                Cons<TNat::AsType, NatFn::App<F, Head>, MapNat<F, Tail>>,
        }
    }

    /// Map a first-class natural-number function over a vector, preserving length.
    zfn MapVec<
        F: NatFn::Value,
        V: TVec::Value<TNat::AsType>,
    >: TVec::Value<TNat::AsType, N = V::N> {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TVec::VNil<TNat::AsType>,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TVec::VCons<TNat::AsType, NatFn::App<F, Head>, MapVec<F, Tail>>,
        }
    }

    /// Reify a natural number at runtime.
    pub fn reify_nat<N: TNat::Value>() -> usize
    where
        Eval<N>: TNat::Reify,
    {
        TNat::to_usize::<N>()
    }
}