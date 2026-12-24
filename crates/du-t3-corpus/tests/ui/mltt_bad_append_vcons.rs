//! Broken recursive `Append`: returning bare `Tail` on the `VCons` arm when
//! the declared length is `Add<Succ<Tail::N>, V2::N>` fails at definition time
//! with `E0277` (non-vacuous recursive indexed `ArmCheck`).
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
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
                Vec2::VCons<T, Head: OfType<T>, Tail: Vec2::Value<T>> => Tail,
            }
        }
    }
}
