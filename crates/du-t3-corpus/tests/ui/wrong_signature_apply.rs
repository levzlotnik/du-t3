//! Signature mismatch on higher-order application: passing `Inc::AsTerm`
//! (`NatOp`) where `ListBinOp::AsTrait<Nat::AsType>` is required fails with
//! `E0277`.
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3_corpus::*;

type NilNat = List::Nil<Nat::AsType>;

fn assert_defeq<L: AssertEq<R>, R>() {}

pub fn bad_apply() {
    assert_defeq::<ApplyOp::Call<Nat::AsType, Inc::AsTerm, NilNat, NilNat>, NilNat>();
}
