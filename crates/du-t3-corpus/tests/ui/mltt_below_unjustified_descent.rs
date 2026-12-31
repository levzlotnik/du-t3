//! Attempting to project a recursive call from `TNat::below::BRecStep::Zero`'s
//! `B: InferType<Type: IsDefEq<Unit::AsType>>` bound (no smaller term exists below
//! `Zero`) is rejected at definition time by `rustc` with `E0277` — before any call site.
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3::std::TNat;

struct ConstNat;
impl TNat::Motive for ConstNat {
    type At<__P: TNat::Elim> = TNat::AsType;
}

struct ConstNatFam;
impl TNat::below::MotiveFamily for ConstNatFam {
    type Motive = ConstNat;
}

struct BadZeroArm<B>(core::marker::PhantomData<fn() -> B>);
impl<B> Expr for BadZeroArm<B> {
    type __DttExprKind = Dtt::ExprKind::ZenumCtor<TNat::AsType>;
}
impl<B: Dtt::BelowPairProj> InferType for BadZeroArm<B> {
    type Type = TNat::AsType;
}

struct BadStep;
impl TNat::below::BRecStep for BadStep {
    type Motive = ConstNatFam;
    type Zero<B: InferType<Type: IsDefEq<Unit::AsType>>> = BadZeroArm<B>;
    type Succ<
        K: TNat::Value,
        B: InferType<Type: IsDefEq<TNat::below::Below<ConstNatFam, TNat::Succ<K>>>>,
    > = TNat::Zero;
}
