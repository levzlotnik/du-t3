//! Cross-module and cross-crate `use zstruct` field projections passed directly
//! into `zfn` calls and compute-block `let` chains across all `UseTree` shapes:
//! plain `use zstruct Dom;`, qualified `use zstruct m::Dom;`, grouped + aliased
//! `use zstruct m::{X, Y as Z};`, and `use zstruct m::Dom as _;`.

du_t3::setup!();

use crate::common::assert_defeq;
use du_t3::std::{TBool, TFn, TNat, TPair};

/// Inner module declaring `zstruct` domains in a separate `du_t3::program!` block.
pub mod inner {
    du_t3::setup!();
    use du_t3::std::{TBool, TNat};

    du_t3::program! {
        use zfn TBool::{And, Not, Or};
        use zfn TNat::Add;

        /// 1-bit full adder output record (`2 * Carry + Sum`).
        zstruct BitSum {
            type Carry: TBool::Value;
            type Sum: TBool::Value;
        }

        /// Pair of `TNat` values with a `Carry` bit.
        zstruct NatCarry {
            type Carry: TBool::Value;
            type Val: TNat::Value;
        }

        /// Boolean exclusive-or helper.
        zfn Xor<A: TBool::Value, B: TBool::Value>: TBool::Value {
            match A {
                TBool::True => Not<B>,
                TBool::False => B,
            }
        }

        /// Add two bits with carry-in.
        zfn AddBit<A: TBool::Value, B: TBool::Value, Cin: TBool::Value>: BitSum::Value {
            let AxB: TBool::Value = Xor<A, B>;
            BitSum::Value {
                type Carry = Or<And<A, B>, And<Cin, AxB>>;
                type Sum = Xor<Cin, AxB>;
            }
        }

        /// Add two `TNat` values and return `(Carry = Flag, Val = A + B)`.
        zfn AddWithFlag<A: TNat::Value, B: TNat::Value, Flag: TBool::Value>: NatCarry::Value {
            NatCarry::Value {
                type Carry = Flag;
                type Val = Add<A, B>;
            }
        }
    }
}

use inner::BitSum;

du_t3::program! {
    use decl zfn TFn;
    use zstruct TPair;
    use zfn TPair::Swap;
    use zstruct BitSum;
    use zstruct inner::{BitSum as BS, NatCarry as NC};
    use zstruct inner::NatCarry as _;
    use zfn inner::{AddBit, AddWithFlag};
    use zfn TBool::{And, Or};
    use zfn TNat::Add;

    /// Apply a `TFn<A, C>` to the `Fst` field of a cross-crate `TPair<A, B>`.
    zfn MapPairFst<
        A: Type,
        B: Type,
        C: Type,
        F: TFn::Value<A, C>,
        P: TPair::Value<A, B>,
    >: OfType<C> {
        TFn::App<A, C, F, TPair::Fst<A, B, P>>
    }

    /// Cross-crate `use zfn TPair::Swap` alongside `use zstruct TPair` projections.
    zfn MapSwappedFst<
        A: Type,
        B: Type,
        C: Type,
        F: TFn::Value<B, C>,
        P: TPair::Value<A, B>,
    >: OfType<C> {
        let Sw: TPair::Value<B, A> = Swap<A, B, P>;
        TFn::App<B, C, F, TPair::Fst<B, A, Sw>>
    }

    /// Doubles a `TNat` for `TFn` attachment.
    zfn DoubleNat<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for DoubleNat<N>;

    /// Cross-module `BitSum::Carry` / `BS::Sum` chained across `let` layers.
    zfn TwoBitCarry<
        A0: TBool::Value,
        B0: TBool::Value,
        A1: TBool::Value,
        B1: TBool::Value,
    >: TBool::Value {
        let Lo: BitSum::Value = AddBit<A0, B0, TBool::False>;
        let Hi: BS::Value = AddBit<A1, B1, BitSum::Carry<Lo>>;
        Or<BS::Carry<Hi>, And<BitSum::Sum<Lo>, BS::Sum<Hi>>>
    }

    /// Qualified `inner::NatCarry::Val` (via `as _`) and aliased `NC::Carry`.
    zfn ChainNatCarry<A: TNat::Value, B: TNat::Value>: TNat::Value {
        let Step: NC::Value = AddWithFlag<A, B, TBool::True>;
        match NC::Carry<Step> as TBool::Value {
            TBool::True => Add<inner::NatCarry::Val<Step>, TNat::lit!(1)>,
            TBool::False => inner::NatCarry::Val<Step>,
        }
    }
}

#[test]
fn cross_module_and_cross_crate_zstruct_projections() {
    type P23 = TPair::Data<TNat::AsType, TNat::AsType, Pair23>;
    struct Pair23;
    impl TPair::Interface<TNat::AsType, TNat::AsType> for Pair23 {
        type Fst = TNat::lit!(2);
        type Snd = TNat::lit!(3);
    }

    type Dbl = TFn::Lambda<TNat::AsType, TNat::AsType, DoubleNat__Lambda>;
    assert_defeq::<MapPairFst<TNat::AsType, TNat::AsType, TNat::AsType, Dbl, P23>, TNat::lit!(4)>();
    assert_defeq::<
        MapSwappedFst<TNat::AsType, TNat::AsType, TNat::AsType, Dbl, P23>,
        TNat::lit!(6),
    >();
    assert_defeq::<
        TwoBitCarry<TBool::True, TBool::True, TBool::True, TBool::False>,
        TBool::True,
    >();
    assert_defeq::<
        TwoBitCarry<TBool::False, TBool::False, TBool::False, TBool::False>,
        TBool::False,
    >();
    assert_defeq::<ChainNatCarry<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(6)>();
}
