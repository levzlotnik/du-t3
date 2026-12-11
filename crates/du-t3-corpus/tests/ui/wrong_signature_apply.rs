//! Signature mismatch on higher-order application: passing
//! `NatOp::Lambda<Inc::AsTerm>` where `ListBinOp::AsTrait<Nat::AsType>` is
//! required fails with `E0277`.
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3_corpus::*;

type NilNat = List::Nil<Nat::AsType>;

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

pub fn bad_apply() {
    assert_defeq::<
        ApplyOp::Call<Nat::AsType, NatOp::Lambda<Inc::AsTerm>, NilNat, NilNat>,
        NilNat,
    >();
}
