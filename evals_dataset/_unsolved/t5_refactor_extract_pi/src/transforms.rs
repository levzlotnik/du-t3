//! Duplicated hardcoded `TList`/`TVec` traversals.
//!
//! Task: replace these six near-identical traversals with a first-class
//! `decl zfn NatFn` Pi signature, local `impl zfn` attachments, and generic
//! `MapNat` / `MapVec` combinators.

du_t3::setup!();
use du_t3::std::{TList, TNat, TVec};

du_t3::program! {
    use zfn TNat::{Add as _, Mul as _};

    /// Increment every list element.
    zfn IncList<L: TList::Value<TNat::AsType>>: TList::Value<TNat::AsType> {
        use TList::intro::*;
        match L {
            Nil<TNat::AsType> => Nil<TNat::AsType>,
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                Cons<TNat::AsType, TNat::Succ<Head>, IncList<Tail>>,
        }
    }

    /// Double every list element.
    zfn DoubleList<L: TList::Value<TNat::AsType>>: TList::Value<TNat::AsType> {
        use TList::intro::*;
        match L {
            Nil<TNat::AsType> => Nil<TNat::AsType>,
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                Cons<TNat::AsType, TNat::Add<Head, Head>, DoubleList<Tail>>,
        }
    }

    /// Square every list element.
    zfn SquareList<L: TList::Value<TNat::AsType>>: TList::Value<TNat::AsType> {
        use TList::intro::*;
        match L {
            Nil<TNat::AsType> => Nil<TNat::AsType>,
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                Cons<TNat::AsType, TNat::Mul<Head, Head>, SquareList<Tail>>,
        }
    }

    /// Increment every vector element.
    zfn IncVec<V: TVec::Value<TNat::AsType>>: TVec::Value<TNat::AsType, N = V::N> {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TVec::VNil<TNat::AsType>,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TVec::VCons<TNat::AsType, TNat::Succ<Head>, IncVec<Tail>>,
        }
    }

    /// Double every vector element.
    zfn DoubleVec<V: TVec::Value<TNat::AsType>>: TVec::Value<TNat::AsType, N = V::N> {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TVec::VNil<TNat::AsType>,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TVec::VCons<TNat::AsType, TNat::Add<Head, Head>, DoubleVec<Tail>>,
        }
    }

    /// Square every vector element.
    zfn SquareVec<V: TVec::Value<TNat::AsType>>: TVec::Value<TNat::AsType, N = V::N> {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TVec::VNil<TNat::AsType>,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TVec::VCons<TNat::AsType, TNat::Mul<Head, Head>, SquareVec<Tail>>,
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