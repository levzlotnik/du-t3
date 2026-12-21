//! Macro-emitted Recursor-First recursion tests:
//! - Branching 2-child `Tree<T>` with 1-step `TreeSum` (pure `IH_Left`/`IH_Right`)
//!   and 2-step `TreeGrandchildSum` (`Tree::below::BRecOn`).
//! - Cross-crate 2-step `PairUp` on `du_t3::std::TList` (`TList::below::BRecOn`).
//! - Cross-crate 2-step `HalfCeil` on `du_t3::std::TNat` (`TNat::below::BRecOn`).
//! - Cross-crate 2-step ATB-indexed `VecPairSum` on `NatVec` and `TVecPairList`
//!   on `du_t3::std::TVec` (`below::BRecOn`).
//! - Large-eliminated `Foo`, 1-step `NestedList`, and 2-step `FibType` (`LargeBelow`).

du_t3::setup!();

use du_t3::std::{TList, TNat, TPair, TVec};
use crate::common::assert_defeq;

du_t3::program! {
    use zfn TNat::Add;

    /// Branching 2-child binary tree with values at internal nodes.
    zenum Tree<T: Type> {
        Leaf<T>,
        Node<T, Left: Tree::Value<T>, Val: OfType<T>, Right: Tree::Value<T>>,
    }

    /// 1-step branching sum (`IH_Left` + `IH_Right`, zero self-calls).
    zfn TreeSum<Tr: Tree::Value<TNat::AsType>>: TNat::Value {
        use Tree::intro::*;
        match Tr {
            Leaf<TNat::AsType> => TNat::Zero,
            Node<
                TNat::AsType,
                Left: Tree::Value<TNat::AsType>,
                Val: TNat::Value,
                Right: Tree::Value<TNat::AsType>,
            > => TNat::Add<Val, TNat::Add<TreeSum<Left>, TreeSum<Right>>>,
        }
    }

    /// 2-step branching sum (`Tree::below::BRecOn`, zero self-calls): skips the
    /// immediate left child's node value and recurses directly on both
    /// left-grandchildren (`LL`, `LR`) plus `Right`.
    zfn TreeGrandchildSum<Tr: Tree::Value<TNat::AsType>>: TNat::Value {
        use Tree::intro::*;
        match Tr {
            Leaf<TNat::AsType> => TNat::Zero,
            Node<
                TNat::AsType,
                Left: Tree::Value<TNat::AsType>,
                Val: TNat::Value,
                Right: Tree::Value<TNat::AsType>,
            > => match Left {
                Leaf<TNat::AsType> => TNat::Add<Val, TreeGrandchildSum<Right>>,
                Node<
                    TNat::AsType,
                    LL: Tree::Value<TNat::AsType>,
                    LV: TNat::Value,
                    LR: Tree::Value<TNat::AsType>,
                > => TNat::Add<
                    TNat::Add<Val, TNat::Add<TreeGrandchildSum<LL>, TreeGrandchildSum<LR>>>,
                    TreeGrandchildSum<Right>,
                >,
            },
        }
    }

    /// 2-step linear `PairUp` over cross-crate `TList<TNat>` (`TList::below::BRecOn`,
    /// zero self-calls).
    zfn PairUp<L: TList::Value<TNat::AsType>>: TList::Value<TNat::AsType> {
        use TList::intro::*;
        match L {
            Nil<TNat::AsType> => Nil<TNat::AsType>,
            Cons<TNat::AsType, H1: TNat::Value, Tail: TList::Value<TNat::AsType>> => match Tail {
                Nil<TNat::AsType> => Cons<TNat::AsType, H1, Nil<TNat::AsType>>,
                Cons<TNat::AsType, H2: TNat::Value, T2: TList::Value<TNat::AsType>> =>
                    match TNat::Add<H1, H2> as TNat::Value {
                        TNat::Zero => Cons<TNat::AsType, TNat::Zero, PairUp<T2>>,
                        TNat::Succ<S: TNat::Value> =>
                            Cons<TNat::AsType, TNat::Succ<S>, PairUp<T2>>,
                    },
            },
        }
    }

    /// 2-step `HalfCeil<N>` (`ceil(N / 2)`) over cross-crate `TNat`
    /// (`TNat::below::BRecOn`, zero self-calls).
    zfn HalfCeil<N: TNat::Value>: TNat::Value {
        use TNat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: TNat::Value> => match K {
                Zero => Succ<Zero>,
                Succ<J: TNat::Value> => Succ<HalfCeil<J>>,
            },
        }
    }

    /// Local ATB-indexed GADT `NatVec: <N: TNat::Value> -> Type` exercising
    /// same-block `NatVec::below::BRecOn` with 2-step indexed return `N = HalfCeil<V::N>`.
    zenum NatVec: <N: TNat::Value> -> Type {
        NVNil => NatVec::Value<N = TNat::Zero>,
        NVCons<Head: TNat::Value, Tail: NatVec::Value<N = NPrev>>
            => NatVec::Value<N = TNat::Succ<NPrev>>,
    }

    /// 2-step ATB-indexed `VecPairSum` over `NatVec<N>` returning
    /// `NatVec<HalfCeil<N>>` (`NatVec::below::BRecOn`, zero self-calls).
    zfn VecPairSum<V: NatVec::Value>: NatVec::Value<N = HalfCeil<V::N>> {
        use NatVec::intro::*;
        match V as NatVec::Value<N: TNat::Value = V::N> {
            NVNil => NVNil,
            NVCons<H1: TNat::Value, Tail: NatVec::Value> =>
                match Tail as NatVec::Value<N: TNat::Value = Tail::N> {
                    NVNil => NVCons<H1, NVNil>,
                    NVCons<H2: TNat::Value, T2: NatVec::Value> =>
                        NVCons<TNat::Add<H1, H2>, VecPairSum<T2>>,
                },
        }
    }

    /// Cross-crate 2-step `TVecPairList` over `du_t3::std::TVec<TNat, N>` using
    /// cross-crate `TVec::below::BRecOn` (zero self-calls).
    zfn TVecPairList<V: TVec::Value<TNat::AsType>>: TList::Value<TNat::AsType> {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TList::Nil<TNat::AsType>,
            VCons<TNat::AsType, H1: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                match Tail as TVec::Value<TNat::AsType, N: TNat::Value = Tail::N> {
                    VNil<TNat::AsType> => TList::Cons<TNat::AsType, H1, TList::Nil<TNat::AsType>>,
                    VCons<TNat::AsType, H2: TNat::Value, T2: TVec::Value<TNat::AsType>> =>
                        match TNat::Add<H1, H2> as TNat::Value {
                            TNat::Zero => TList::Cons<TNat::AsType, TNat::Zero, TVecPairList<T2>>,
                            TNat::Succ<S: TNat::Value> =>
                                TList::Cons<TNat::AsType, TNat::Succ<S>, TVecPairList<T2>>,
                        },
                },
        }
    }

    /// Large-eliminated `Foo<N>: Type` (`MatchKind::Large` — zero `MatchAsType`,
    /// zero `TypeSort`, unconditional `impl<N: TNat::Value> Type for Foo<N>`).
    zfn Foo<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Void::AsType,
            TNat::Succ<K: TNat::Value> => Unit::AsType,
        }
    }

    /// 1-step recursive large-eliminated `NestedList<N, T>: Type`
    /// (`MatchKind::Large` + `PureIh` via `IH_K::__DttUnwrap`, unconditional `impl Type`).
    zfn NestedList<N: TNat::Value, T: Type>: Type {
        match N {
            TNat::Zero => T,
            TNat::Succ<K: TNat::Value> => TList::AsType<NestedList<K, T>>,
        }
    }

    /// 2-step large-eliminated `FibType<N>: Type` (`MatchKind::LargeBelow`!
    /// Reuses `TNat::below::BRecMatcher` with `Motive = large::SortBump`, zero self-calls).
    zfn FibType<N: TNat::Value>: Type {
        match N {
            TNat::Zero => Unit::AsType,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => Void::AsType,
                TNat::Succ<K2: TNat::Value> => TPair::AsType<FibType<K>, FibType<K2>>,
            },
        }
    }
}

#[test]
fn macro_tree_and_pair_up_below_brecon() {
    type Leaf = Tree::Leaf<TNat::AsType>;
    type T2 = Tree::Node<TNat::AsType, Leaf, TNat::lit!(2), Leaf>;
    type T3 = Tree::Node<TNat::AsType, Leaf, TNat::lit!(3), Leaf>;
    type LeftSub = Tree::Node<TNat::AsType, T3, TNat::lit!(4), T2>;
    type RightSub = Tree::Node<TNat::AsType, Leaf, TNat::lit!(5), Leaf>;
    type FullTree = Tree::Node<TNat::AsType, LeftSub, TNat::lit!(1), RightSub>;

    assert_defeq::<TreeSum<Leaf>, TNat::lit!(0)>();
    assert_defeq::<TreeSum<FullTree>, TNat::lit!(15)>();
    assert_defeq::<TreeGrandchildSum<Leaf>, TNat::lit!(0)>();
    assert_defeq::<TreeGrandchildSum<FullTree>, TNat::lit!(11)>();

    type L1234 = TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3), TNat::lit!(4)];
    type L37 = TList::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(7)];
    type L123 = TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    type L33 = TList::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(3)];

    assert_defeq::<PairUp<TList::Nil<TNat::AsType>>, TList::Nil<TNat::AsType>>();
    assert_defeq::<PairUp<L1234>, L37>();
    assert_defeq::<PairUp<L123>, L33>();

    assert_defeq::<HalfCeil<TNat::lit!(0)>, TNat::lit!(0)>();
    assert_defeq::<HalfCeil<TNat::lit!(3)>, TNat::lit!(2)>();
    assert_defeq::<HalfCeil<TNat::lit!(4)>, TNat::lit!(2)>();

    type NV1234 = NatVec::NVCons<
        TNat::lit!(1),
        NatVec::NVCons<
            TNat::lit!(2),
            NatVec::NVCons<TNat::lit!(3), NatVec::NVCons<TNat::lit!(4), NatVec::NVNil>>,
        >,
    >;
    type NV123 = NatVec::NVCons<
        TNat::lit!(1),
        NatVec::NVCons<TNat::lit!(2), NatVec::NVCons<TNat::lit!(3), NatVec::NVNil>>,
    >;
    type NV37 = NatVec::NVCons<TNat::lit!(3), NatVec::NVCons<TNat::lit!(7), NatVec::NVNil>>;
    type NV33 = NatVec::NVCons<TNat::lit!(3), NatVec::NVCons<TNat::lit!(3), NatVec::NVNil>>;

    assert_defeq::<VecPairSum<NatVec::NVNil>, NatVec::NVNil>();
    assert_defeq::<VecPairSum<NV1234>, NV37>();
    assert_defeq::<VecPairSum<NV123>, NV33>();

    type V1234 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3), TNat::lit!(4)];
    type V123 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    assert_defeq::<TVecPairList<TVec::VNil<TNat::AsType>>, TList::Nil<TNat::AsType>>();
    assert_defeq::<TVecPairList<V1234>, L37>();
    assert_defeq::<TVecPairList<V123>, L33>();
}

#[test]
fn macro_large_and_large_below_type_functions() {
    fn require_type<T: Type>() {}
    fn check_abstract_large<N: TNat::Value, T: Type>() {
        require_type::<Foo<N>>();
        require_type::<NestedList<N, T>>();
    }
    check_abstract_large::<TNat::lit!(0), TNat::AsType>();
    check_abstract_large::<TNat::lit!(3), Unit::AsType>();

    assert_defeq::<Foo<TNat::lit!(0)>, Void::AsType>();
    assert_defeq::<Foo<TNat::lit!(1)>, Unit::AsType>();
    assert_defeq::<Foo<TNat::lit!(4)>, Unit::AsType>();

    assert_defeq::<NestedList<TNat::lit!(0), TNat::AsType>, TNat::AsType>();
    assert_defeq::<NestedList<TNat::lit!(1), TNat::AsType>, TList::AsType<TNat::AsType>>();
    assert_defeq::<
        NestedList<TNat::lit!(2), TNat::AsType>,
        TList::AsType<TList::AsType<TNat::AsType>>,
    >();

    assert_defeq::<FibType<TNat::lit!(0)>, Unit::AsType>();
    assert_defeq::<FibType<TNat::lit!(1)>, Void::AsType>();
    assert_defeq::<
        FibType<TNat::lit!(2)>,
        TPair::AsType<Void::AsType, Unit::AsType>,
    >();
    assert_defeq::<
        FibType<TNat::lit!(3)>,
        TPair::AsType<
            TPair::AsType<Void::AsType, Unit::AsType>,
            Void::AsType,
        >,
    >();
}
