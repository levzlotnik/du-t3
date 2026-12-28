//! Broken recursive `Append` (off by 1): returning bare `Append<T, Tail, V2>`
//! instead of `VCons<T, Head, Append<T, Tail, V2>>` on the `VCons` arm fails
//! at definition time with `E0271` (`Add<Tail::N, V2::N>` != `Succ<Add<Tail::N, V2::N>>`).
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use TNat::Add is zfn;
    zenum Vec2<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => Vec2::Value<T, N = TNat::Zero>,
        VCons<T, Head: OfType<T>, Tail: Vec2::Value<T, N = NPrev>>
            => Vec2::Value<T, N = TNat::Succ<NPrev>>,
    }

    impl<T: Type> zenum Vec2<T> {
        zfn Append<Self, V2: Vec2::Value<T>>:
            Vec2::Value<T, N = TNat::Add<Self::N, V2::N>>
        {
            match Self {
                Vec2::VNil<T> => V2,
                Vec2::VCons<T, Head: OfType<T>, Tail: Vec2::Value<T>> =>
                    Vec2::Append<T, Tail, V2>,
            }
        }
    }
}
