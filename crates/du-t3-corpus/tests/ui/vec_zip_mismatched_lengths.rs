//! Calling `VecZip` on two vectors of mismatched length fails with `E0271`.
//! EXPECT_ERROR: E0271 | E0277

du_t3::setup!();
use du_t3_corpus::*;

type VNilNat = du_t3_corpus::Vec::VNil<Nat::AsType>;
type Vec1 = du_t3_corpus::Vec::VCons<Nat::AsType, Nat::Zero, VNilNat>;
type Vec2 = du_t3_corpus::Vec::VCons<Nat::AsType, Nat::Zero, Vec1>;

pub fn trigger() {
    fn force<T: HasEval>() {}
    force::<VecZip<Nat::AsType, Nat::AsType, Vec2, Vec1>>();
}
