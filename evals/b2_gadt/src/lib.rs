//! Tier-1 GADT & recursion DX benchmark: ATB-indexed GADTs (`TVec`, `TFin`),
//! impossible arms (`=> !`), `PiMotive` changing-arg recursion, depth-2
//! `below`/`BRecOn` course-of-values recursion, and `where IsDefEq` bounds.

#![no_std]

du_t3::setup!();

use du_t3::std::{TFin, TNat, TPair, TVec};

du_t3::program! {
    use zenum TNat;
    use zenum TFin;
    use zenum TVec;
    use zstruct TPair;
    use zfn TNat::Add;

    /// Extract the head of a non-empty vector (`N = Succ<K>`), discharging
    /// `VNil` via an impossible arm (`=> !`).
    zfn SafeHead<T: Type, K: TNat::Value, V: TVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        ?vec_head
    }

    /// Return the last element of `V`, or `Default` when `V` is empty (`PiMotive` / structural).
    zfn LastOr<T: Type, V: TVec::Value<T>, Default: OfType<T>>: OfType<T> {
        ?vec_last_or
    }

    /// Replicate element `X` `N` times into a vector of length `N`.
    zfn Replicate<T: Type, N: TNat::Value, X: OfType<T>>: TVec::Value<T, N = N> {
        ?vec_replicate
    }

    /// Append two vectors, adding their type-level lengths (`N = V1::N + V2::N`).
    zfn VecAppend<T: Type, V1: TVec::Value<T>, V2: TVec::Value<T>>:
        TVec::Value<T, N = TNat::Add<V1::N, V2::N>>
    {
        ?vec_append
    }

    /// Zip two equal-length vectors elementwise into a vector of pairs (`PiMotive`).
    zfn VecZip<T: Type, U: Type, V1: TVec::Value<T>, V2: TVec::Value<U, N = V1::N>>:
        TVec::Value<TPair::AsType<T, U>, N = V1::N>
    {
        ?vec_zip
    }

    /// Index into vector `V` at bounded index `I: TFin<N = V::N>` (`PiMotive`).
    zfn VecIndex<T: Type, V: TVec::Value<T>, I: TFin::Value<N = V::N>>: OfType<T> {
        ?vec_index
    }

    /// Ceiling half of a Peano natural via depth-2 `below`/`BRecOn` recursion:
    /// `HalfCeil(0) = 0`, `HalfCeil(1) = 1`, `HalfCeil(n + 2) = 1 + HalfCeil(n)`.
    zfn HalfCeil<N: TNat::Value>: TNat::Value {
        ?nat_half_ceil
    }

    /// Sum a vector of naturals two elements at a time via depth-2 `below`/`BRecOn`
    /// recursion (`[] => 0`, `[x] => x`, `[x, y, ..rest] => (x + y) + PairSum(rest)`).
    zfn PairSum<V: TVec::Value<TNat::AsType>>: TNat::Value {
        ?vec_pair_sum
    }

    /// Project a bounded index `TFin` to its Peano natural value (`FZero => 0`,
    /// `FSucc<K> => Succ<FinToNat<K>>`).
    zfn FinToNat<I: TFin::Value>: TNat::Value {
        ?fin_to_nat
    }

    /// Identity gated by a definitional equality `where A: IsDefEq<B>` precondition.
    zfn GuardEqNat<A: TNat::Value, B: TNat::Value>: TNat::Value
    where
        A: IsDefEq<B>,
    {
        ?guard_eq_nat
    }
}
