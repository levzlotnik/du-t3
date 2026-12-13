//! Writing a false ambient ATB refinement (`Tail: Vec::AsTrait<T, N = Nat::Zero>`)
//! on a cross-crate GADT arm does not let callers forge an ill-indexed tail:
//! evaluating `BadArmAtb::Call<Nat::AsType, One, Vec12>` (whose tail has length
//! `One != Zero`) is rejected by rustc with `E0271`, not `E0276`.
//! EXPECT_ERROR: E0271
//! EXPECT_ABSENT: E0276

du_t3::setup!();
use du_t3_corpus::{Nat, Vec as CorpusVec};

du_t3::program! {
    zfn BadArmAtb<
        T: Type,
        K: Nat::AsTrait,
        V: CorpusVec::AsTrait<T, N = Nat::Succ<K>>,
    >: CorpusVec::AsTrait<T, N = Nat::Zero> {
        use CorpusVec::intro::*;
        match V as CorpusVec::AsTrait<T, N: Nat::AsTrait = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: TypeCheck<T>, Tail: CorpusVec::AsTrait<T, N = Nat::Zero>> => Tail,
        }
    }
}

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Vec2 = CorpusVec::VCons<Nat::AsType, One, CorpusVec::VNil<Nat::AsType>>;
type Vec12 = CorpusVec::VCons<Nat::AsType, Zero, Vec2>;

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

pub fn check() {
    assert_defeq::<BadArmAtb::Call<Nat::AsType, One, Vec12>, CorpusVec::VNil<Nat::AsType>>();
}
