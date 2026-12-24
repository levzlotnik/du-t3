//! Tier-1 Pi-type, higher-order combinator, and large-elimination DX benchmark:
//! `decl zfn` (non-indexed, predicate, dependent, and length-preserving),
//! `impl zfn` attachments (`Fn__Lambda`), `TFn`/`TFn2`/`TPred` higher-order
//! functions, and large elimination (`Fam<N>: Type`).

#![no_std]

du_t3::setup!();

use du_t3::std::{TBool, TFn, TList, TNat, TVec};

du_t3::program! {
    use zenum TBool;
    use zenum TNat;
    use zenum TList;
    use zenum TVec;
    use decl zfn TFn;
    use zfn TNat::{Add, EqNat};
    use zfn TVec::Reverse;

    /// Binary first-class type-level function signature `(A, B) -> C`.
    decl zfn TFn2 { A: Type, B: Type, C: Type } <X: OfType<A>, Y: OfType<B>> -> OfType<C>;

    /// First-class boolean predicate signature `T -> TBool::Value`.
    decl zfn TPred { T: Type } <X: OfType<T>> -> TBool::Value;

    /// Large elimination family: `Fam<Zero> = TBool::AsType`,
    /// `Fam<Succ<_>> = TNat::AsType`.
    zfn Fam<N: TNat::Value>: Type {
        ?fam_type
    }

    /// Dependent Pi signature returning an inhabitant of `Fam<N>`.
    decl zfn DepFam {} <N: TNat::Value> -> OfType<Fam<N>>;

    /// Length-preserving vector transform Pi signature.
    decl zfn VecTransform { T: Type } <V: TVec::Value<T>> -> TVec::Value<T, N = V::N>;

    /// Default inhabitant of `Fam<N>`: `TBool::True` for `Zero`, `TNat::Zero` for `Succ<_>`.
    zfn DefaultFam<N: TNat::Value>: OfType<Fam<N>> {
        ?default_fam
    }

    impl zfn DepFam {} <N> for DefaultFam<N>;

    /// Polymorphic identity function attached to `TFn`.
    zfn PolyId<T: Type, X: OfType<T>>: OfType<T> {
        ?poly_id
    }

    impl<T: Type> zfn TFn { A = T, B = T } <X> for PolyId<T, X>;

    /// Increment a natural by 1 (`1 + N`).
    zfn AddOne<N: TNat::Value>: TNat::Value {
        TNat::Add<TNat::lit!(1), N>
    }

    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for AddOne<N>;

    /// Predicate checking whether `N == 2`.
    zfn IsTwo<N: TNat::Value>: TBool::Value {
        TNat::EqNat<N, TNat::lit!(2)>
    }

    impl zfn TFn { A = TNat::AsType, B = TBool::AsType } for IsTwo<N>;
    impl zfn TPred { T = TNat::AsType } for IsTwo<N>;

    /// Local binary addition wrapper attached to `TFn2`.
    zfn NatAdd<X: TNat::Value, Y: TNat::Value>: TNat::Value {
        TNat::Add<X, Y>
    }

    impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for NatAdd<X, Y>;

    /// Local polymorphic vector reverse wrapper attached to `VecTransform`.
    zfn VecRev<T: Type, V: TVec::Value<T>>: TVec::Value<T, N = V::N> {
        TVec::Reverse<T, V>
    }

    impl<T: Type> zfn VecTransform { T = T } <V> for VecRev<T, V>;

    /// Function composition: `G(F(X))`.
    zfn Compose<
        A: Type,
        B: Type,
        C: Type,
        F: TFn::Value<A, B>,
        G: TFn::Value<B, C>,
        X: OfType<A>,
    >: OfType<C> {
        ?fn_compose
    }

    /// Apply endofunction `F: TFn<T, T>` twice to `X`: `F(F(X))`.
    zfn ApplyTwice<T: Type, F: TFn::Value<T, T>, X: OfType<T>>: OfType<T> {
        ?apply_twice
    }

    /// Left fold over a list: `ListFoldl([x1, x2], F, Init) = F(F(Init, x1), x2)`.
    zfn ListFoldl<
        T: Type,
        U: Type,
        L: TList::Value<T>,
        F: TFn2::Value<U, T, U>,
        Init: OfType<U>,
    >: OfType<U> {
        ?list_foldl
    }

    /// Right fold over a list: `ListFoldr([x1, x2], F, Init) = F(x1, F(x2, Init))`.
    zfn ListFoldr<
        T: Type,
        U: Type,
        L: TList::Value<T>,
        F: TFn2::Value<T, U, U>,
        Init: OfType<U>,
    >: OfType<U> {
        ?list_foldr
    }

    /// Filter a list keeping only elements `X` for which `TPred::App<T, P, X>` is `TBool::True`.
    zfn ListFilter<T: Type, L: TList::Value<T>, P: TPred::Value<T>>: TList::Value<T> {
        ?list_filter
    }

    /// Flip the argument order of a binary function `F: TFn2<B, A, C>`.
    zfn Flip<
        A: Type,
        B: Type,
        C: Type,
        F: TFn2::Value<B, A, C>,
        X: OfType<A>,
        Y: OfType<B>,
    >: OfType<C> {
        ?fn_flip
    }

    /// Apply a length-preserving `VecTransform` Pi value to vector `V`.
    zfn RunTransform<
        T: Type,
        F: VecTransform::Value<T>,
        V: TVec::Value<T>,
    >: TVec::Value<T, N = V::N> {
        ?run_transform
    }
}
