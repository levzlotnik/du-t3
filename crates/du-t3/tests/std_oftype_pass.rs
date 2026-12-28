//! Passing integration tests for `OfType<T>` propagation across concrete
//! stdlib `TVec::Index`/`Foldl`/`Foldr`, `TList::Foldl`/`Foldr`, and
//! user-defined `DirectCall`, `Match`, `NestedMatch`, `Block`, and `PiMotive`
//! `zfn`s (compiled as a downstream crate depending solely on `du-t3`).

#![cfg(feature = "std")]

du_t3::setup!();

use du_t3::std::{TBool, TFin, TFn2, TList, TNat, TVec};

du_t3::program! {
    use decl zfn TFn2;
    use zfn TNat::Add as NatAdd;
    use zfn TNat::Sub as NatSub;

    /// Binary addition wrapper attached to `TFn2`.
    zfn AddFn<X: TNat::Value, Y: TNat::Value>: TNat::Value {
        NatAdd<X, Y>
    }

    /// Binary subtraction wrapper attached to `TFn2`.
    zfn SubFn<X: TNat::Value, Y: TNat::Value>: TNat::Value {
        NatSub<X, Y>
    }

    impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for AddFn<X, Y>;
    impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for SubFn<X, Y>;

    /// Polymorphic identity returning `OfType<T>`.
    zfn PolyId<T: Type, X: OfType<T>>: OfType<T> {
        X
    }

    /// Direct call to an `OfType<T>` `zfn` from an `OfType<T>` `zfn`.
    zfn DirectCallOfType<T: Type, X: OfType<T>>: OfType<T> {
        PolyId<T, PolyId<T, X>>
    }

    /// `match` returning `OfType<T>` by calling another `OfType<T>` `zfn`.
    zfn MatchOfType<T: Type, B: TBool::Value, X: OfType<T>, Y: OfType<T>>: OfType<T> {
        use TBool::intro::*;
        match B {
            True => DirectCallOfType<T, X>,
            False => PolyId<T, Y>,
        }
    }

    /// Nested `match` returning `OfType<T>` and calling other `OfType<T>` `zfn`s.
    zfn NestedMatchOfType<
        T: Type,
        B1: TBool::Value,
        B2: TBool::Value,
        A: OfType<T>,
        B: OfType<T>,
        C: OfType<T>,
    >: OfType<T> {
        use TBool::intro::*;
        match B1 {
            True => match B2 {
                True => DirectCallOfType<T, A>,
                False => MatchOfType<T, False, A, B>,
            },
            False => PolyId<T, C>,
        }
    }

    /// Compute block `{ let ...; ... }` returning `OfType<T>` and calling `OfType<T>` `zfn`s.
    zfn BlockOfType<T: Type, B: TBool::Value, X: OfType<T>, Y: OfType<T>>: OfType<T> {
        let First: OfType<T> = DirectCallOfType<T, X>;
        let Second: OfType<T> = MatchOfType<T, B, First, Y>;
        PolyId<T, Second>
    }

    /// `PiMotive` recursion returning `OfType<T>` with a changing `OfType<T>` accumulator
    /// updated through an `OfType<T>` `zfn` call (and `TFn2::App`).
    zfn PiMotiveIterOfType<
        N: TNat::Value,
        T: Type,
        F: TFn2::Value<T, T, T>,
        Step: OfType<T>,
        Acc: OfType<T>,
    >: OfType<T> {
        use TNat::intro::*;
        match N {
            Zero => DirectCallOfType<T, Acc>,
            Succ<K: TNat::Value> => PiMotiveIterOfType<
                K,
                T,
                F,
                Step,
                TFn2::App<T, T, T, F, PolyId<T, Acc>, Step>,
            >,
        }
    }
}

/// `TFn2` lambda for addition.
type AddLam = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, AddFn__Lambda>;
/// `TFn2` lambda for subtraction.
type SubLam = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, SubFn__Lambda>;

#[test]
fn concrete_std_index_and_folds() {
    type V = TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4), TNat::lit!(6)];
    assert_defeq::<TVec::Index<TNat::AsType, V, TFin::lit!(0 below 3)>, TNat::lit!(2)>();
    assert_defeq::<TVec::Index<TNat::AsType, V, TFin::lit!(1 below 3)>, TNat::lit!(4)>();
    assert_defeq::<TVec::Index<TNat::AsType, V, TFin::lit!(2 below 3)>, TNat::lit!(6)>();

    type L = TList::lit![TNat::AsType; TNat::lit!(10), TNat::lit!(6)];
    assert_defeq::<
        TList::Foldl<TNat::AsType, L, TNat::AsType, AddLam, TNat::lit!(1)>,
        TNat::lit!(17),
    >();
    assert_defeq::<
        TList::Foldl<TNat::AsType, L, TNat::AsType, SubLam, TNat::lit!(20)>,
        TNat::lit!(4),
    >();
    assert_defeq::<
        TList::Foldr<TNat::AsType, L, TNat::AsType, SubLam, TNat::lit!(2)>,
        TNat::lit!(6),
    >();

    type VSub = TVec::lit![TNat::AsType; TNat::lit!(10), TNat::lit!(6)];
    assert_defeq::<
        TVec::Foldl<TNat::AsType, VSub, TNat::AsType, SubLam, TNat::lit!(20)>,
        TNat::lit!(4),
    >();
    assert_defeq::<
        TVec::Foldr<TNat::AsType, VSub, TNat::AsType, SubLam, TNat::lit!(2)>,
        TNat::lit!(6),
    >();
}

#[test]
fn user_defined_of_type_patterns() {
    assert_defeq::<DirectCallOfType<TNat::AsType, TNat::lit!(5)>, TNat::lit!(5)>();

    assert_defeq::<
        MatchOfType<TNat::AsType, TBool::True, TNat::lit!(3), TNat::lit!(7)>,
        TNat::lit!(3),
    >();
    assert_defeq::<
        MatchOfType<TNat::AsType, TBool::False, TNat::lit!(3), TNat::lit!(7)>,
        TNat::lit!(7),
    >();

    assert_defeq::<
        NestedMatchOfType<
            TNat::AsType,
            TBool::True,
            TBool::True,
            TNat::lit!(1),
            TNat::lit!(2),
            TNat::lit!(3),
        >,
        TNat::lit!(1),
    >();
    assert_defeq::<
        NestedMatchOfType<
            TNat::AsType,
            TBool::True,
            TBool::False,
            TNat::lit!(1),
            TNat::lit!(2),
            TNat::lit!(3),
        >,
        TNat::lit!(2),
    >();
    assert_defeq::<
        NestedMatchOfType<
            TNat::AsType,
            TBool::False,
            TBool::True,
            TNat::lit!(1),
            TNat::lit!(2),
            TNat::lit!(3),
        >,
        TNat::lit!(3),
    >();

    assert_defeq::<
        BlockOfType<TNat::AsType, TBool::True, TNat::lit!(4), TNat::lit!(9)>,
        TNat::lit!(4),
    >();
    assert_defeq::<
        BlockOfType<TNat::AsType, TBool::False, TNat::lit!(4), TNat::lit!(9)>,
        TNat::lit!(9),
    >();

    assert_defeq::<
        PiMotiveIterOfType<
            TNat::lit!(4),
            TNat::AsType,
            AddLam,
            TNat::lit!(3),
            TNat::lit!(2),
        >,
        TNat::lit!(14),
    >();
}
