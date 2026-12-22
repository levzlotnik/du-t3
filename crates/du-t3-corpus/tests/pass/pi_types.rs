//! End-to-end macro validation of `#10` Pi types (`decl zfn` + `impl zfn`):
//! - Cross-crate `du_t3::std::TFn` with monomorphic, polymorphic, and local wrapper attachments,
//! - `TList::Map`, `TVec::Map`, `TOption::Map`, `TResult::Map`, `TResult::MapErr`,
//! - Higher-order `ApplyTwice`,
//! - Dependent large-eliminated codomain `DepPi`,
//! - Dependent indexed codomain `AppendSig` (both monomorphic and polymorphic).

du_t3::setup!();

use du_t3::std::{TBool, TFn, TList, TNat, TOption, TResult, TVec};
use crate::common::assert_defeq;

du_t3::program! {
    use decl zfn TFn;
    use zfn TNat::Add;
    use zfn TBool::Not;

    /// Polymorphic identity `zfn`.
    zfn PolyId<T: Type, X: OfType<T>>: OfType<T> {
        X
    }

    /// Doubles a `TNat`.
    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    /// Adds one to a `TNat` (`1 + N`).
    zfn AddOne<N: TNat::Value>: TNat::Value {
        TNat::Add<TNat::lit!(1), N>
    }

    /// Local wrapper around `TBool::Not` for `TFn` attachment.
    zfn FlipBool<B: TBool::Value>: TBool::Value {
        TBool::Not<B>
    }

    /// Applies an endofunction `F: TFn<A, A>` twice.
    zfn ApplyTwice<A: Type, F: TFn::Value<A, A>, X: OfType<A>>: OfType<A> {
        TFn::App<A, A, F, TFn::App<A, A, F, X>>
    }

    /// Large-eliminated type family `Fam<N>: Type`.
    zfn Fam<N: TNat::Value>: Type {
        match N {
            TNat::Zero => TNat::AsType,
            TNat::Succ<K: TNat::Value> => TBool::AsType,
        }
    }

    /// Dependent function returning `OfType<Fam<N>>`.
    zfn DepFn<N: TNat::Value>: OfType<Fam<N>> {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => TBool::True,
        }
    }

    /// Dependent Pi signature with large-eliminated codomain.
    decl zfn DepPi {} <N: TNat::Value> -> OfType<Fam<N>>;

    /// Dependent indexed Pi signature: `Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    decl zfn AppendSig { T: Type } <V1: TVec::Value<T>, V2: TVec::Value<T>>
        -> TVec::Value<T, N = TNat::Add<V1::N, V2::N>>;

    /// Local monomorphic vector append on `TNat`.
    zfn NatVecAppend<
        V1: TVec::Value<TNat::AsType>,
        V2: TVec::Value<TNat::AsType>,
    >: TVec::Value<TNat::AsType, N = TNat::Add<V1::N, V2::N>> {
        use TVec::intro::*;
        match V1 as TVec::Value<TNat::AsType, N: TNat::Value = V1::N> {
            VNil<TNat::AsType> => V2,
            VCons<TNat::AsType, H: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                VCons<TNat::AsType, H, NatVecAppend<Tail, V2>>,
        }
    }

    /// Monomorphic attachment (`X` inferred from `Double<X>`).
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;

    /// Polymorphic attachment (`PolyId` works at any `T: Type`).
    impl<T: Type> zfn TFn { A = T, B = T } <X> for PolyId<T, X>;

    /// Local partial-application `zfn` attachment (`AddOne<N> = 1 + N`).
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for AddOne<N>;

    /// Local wrapper `zfn` attachment (`FlipBool<B> = !B`).
    impl zfn TFn { A = TBool::AsType, B = TBool::AsType } for FlipBool<B>;

    /// Dependent codomain attachment.
    impl zfn DepPi {} for DepFn<N>;

    /// Monomorphic indexed attachment.
    impl zfn AppendSig { T = TNat::AsType } for NatVecAppend<V1, V2>;

    /// Polymorphic indexed attachment of cross-crate `TVec::Append` to local `AppendSig`.
    impl<T: Type> zfn AppendSig { T = T } <V1, V2> for TVec::Append<T, V1, V2>;
}

#[test]
fn tfn_attachments_and_std_maps() {
    type Dbl = TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>;
    type Inc = TFn::Lambda<TNat::AsType, TNat::AsType, AddOne__Lambda>;
    type Flip = TFn::Lambda<TBool::AsType, TBool::AsType, FlipBool__Lambda>;
    type IdNat = TFn::Lambda<TNat::AsType, TNat::AsType, PolyId__Lambda>;
    type IdBool = TFn::Lambda<TBool::AsType, TBool::AsType, PolyId__Lambda>;

    assert_defeq::<TFn::App<TNat::AsType, TNat::AsType, Dbl, TNat::lit!(3)>, TNat::lit!(6)>();
    assert_defeq::<TFn::App<TNat::AsType, TNat::AsType, Inc, TNat::lit!(4)>, TNat::lit!(5)>();
    assert_defeq::<TFn::App<TNat::AsType, TNat::AsType, IdNat, TNat::lit!(7)>, TNat::lit!(7)>();
    assert_defeq::<TFn::App<TBool::AsType, TBool::AsType, IdBool, TBool::False>, TBool::False>();
    assert_defeq::<ApplyTwice<TNat::AsType, Dbl, TNat::lit!(2)>, TNat::lit!(8)>();
    assert_defeq::<ApplyTwice<TNat::AsType, Inc, TNat::lit!(2)>, TNat::lit!(4)>();

    assert_defeq::<
        TList::Map<
            TNat::AsType,
            TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
            TNat::AsType,
            Dbl,
        >,
        TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4), TNat::lit!(6)],
    >();
    assert_defeq::<
        TVec::Map<
            TNat::AsType,
            TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
            TNat::AsType,
            Inc,
        >,
        TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)],
    >();
    assert_defeq::<
        TOption::Map<
            TNat::AsType,
            TOption::Some<TNat::AsType, TNat::lit!(3)>,
            TNat::AsType,
            Dbl,
        >,
        TOption::Some<TNat::AsType, TNat::lit!(6)>,
    >();
    assert_defeq::<
        TOption::Map<
            TNat::AsType,
            TOption::None<TNat::AsType>,
            TNat::AsType,
            Dbl,
        >,
        TOption::None<TNat::AsType>,
    >();
    assert_defeq::<
        TResult::Map<
            TNat::AsType,
            TBool::AsType,
            TResult::Ok<TNat::AsType, TBool::AsType, TNat::lit!(4)>,
            TNat::AsType,
            Dbl,
        >,
        TResult::Ok<TNat::AsType, TBool::AsType, TNat::lit!(8)>,
    >();
    assert_defeq::<
        TResult::MapErr<
            TNat::AsType,
            TBool::AsType,
            TResult::Err<TNat::AsType, TBool::AsType, TBool::True>,
            TBool::AsType,
            Flip,
        >,
        TResult::Err<TNat::AsType, TBool::AsType, TBool::False>,
    >();
}

#[test]
fn dependent_and_indexed_pi() {
    type DepF = DepPi::Lambda<DepFn__Lambda>;
    assert_defeq::<DepPi::App<DepF, TNat::Zero>, TNat::Zero>();
    assert_defeq::<DepPi::App<DepF, TNat::lit!(1)>, TBool::True>();

    type AppMono = AppendSig::Lambda<TNat::AsType, NatVecAppend__Lambda>;
    type AppPoly = AppendSig::Lambda<TNat::AsType, TVec::Append__Lambda>;
    type V1 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
    type V2 = TVec::lit![TNat::AsType; TNat::lit!(3)];
    type V123 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    assert_defeq::<AppendSig::App<TNat::AsType, AppMono, V1, V2>, V123>();
    assert_defeq::<AppendSig::App<TNat::AsType, AppPoly, V1, V2>, V123>();
}
