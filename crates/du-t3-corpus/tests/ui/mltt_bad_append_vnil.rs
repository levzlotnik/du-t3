//! Broken recursive `Append`: returning a 1-element vector on the `VNil` arm
//! when the declared length is `Add<Zero, V2::N> == Zero` fails at definition
//! time with `E0271` (non-vacuous recursive indexed `ArmCheck`).
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zenum Vec3: <N: TNat::Value> -> Type {
        VNil => Vec3::Value<N = TNat::Zero>,
        VCons<Head: OfType<TBool::AsType>, Tail: Vec3::Value<N = NPrev>>
            => Vec3::Value<N = TNat::Succ<NPrev>>,
    }

    impl zenum Vec3 {
        zfn Append<Self, V2: Vec3::Value<N = TNat::Zero>>:
            Vec3::Value<N = TNat::Add<Self::N, V2::N>>
        {
            match Self {
                Vec3::VNil => Vec3::VCons<TBool::True, Vec3::VNil>,
                Vec3::VCons<Head: OfType<TBool::AsType>, Tail: Vec3::Value> =>
                    Vec3::VCons<Head, Vec3::Append<Tail, V2>>,
            }
        }
    }
}
