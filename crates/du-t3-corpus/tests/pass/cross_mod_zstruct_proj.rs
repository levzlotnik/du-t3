//! Cross-module and cross-crate `use ... is <kind>` and `extern ... is <kind>`
//! imports passed directly into `zfn` calls and compute-block `let` chains
//! across all tree shapes: bare `extern Dom is zstruct;`, qualified
//! `extern m::Dom is zstruct;`, nested `extern { ... } is zfn;`, grouped +
//! aliased `use m::{X as A, Y as B} is zstruct;`, and mixed-kind
//! `use m::Flag::{self is zenum, On is ctor, Off is ctor, Flip is zfn as FlipFlag};`.

du_t3::setup!();

use du_t3::std::{TBool, TFn, TNat, TPair};

/// Inner module declaring `zstruct` domains in a separate `du_t3::program!` block.
pub mod inner {
    du_t3::setup!();
    use du_t3::std::{TBool, TNat};

    du_t3::program! {
        use TBool::{And, Not, Or} is zfn;
        use TNat::Add is zfn;

        /// Two-state flag for mixed-kind `use ...::{self is zenum, ...}` tests.
        zenum Flag {
            On,
            Off,
        }

        impl zenum Flag {
            /// Invert a flag.
            zfn Flip<Self>: Flag::Value {
                use Flag::intro::*;
                match Self {
                    On => Off,
                    Off => On,
                }
            }
        }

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
    extern TFn is decl zfn;
    extern { TPair, BitSum, inner::NatCarry } is zstruct;
    extern { TBool::Not, TNat::Mul } is zfn;
    use TPair::Swap is zfn;
    use inner::{BitSum as BS, NatCarry as NC} is zstruct;
    use inner::{AddBit, AddWithFlag} is zfn;
    use inner::Flag::{self is zenum, On is ctor, Off is ctor, Flip is zfn as FlipFlag};
    use TBool::{And, Or} is zfn;
    use TNat::Add is zfn;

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

    /// Cross-crate `use TPair::Swap is zfn` alongside `extern TPair is zstruct` projections.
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

    /// Qualified `inner::NatCarry::Val` (via `extern`) and aliased `NC::Carry`.
    zfn ChainNatCarry<A: TNat::Value, B: TNat::Value>: TNat::Value {
        let Step: NC::Value = AddWithFlag<A, B, TBool::True>;
        match NC::Carry<Step> as TBool::Value {
            TBool::True => Add<inner::NatCarry::Val<Step>, TNat::lit!(1)>,
            TBool::False => inner::NatCarry::Val<Step>,
        }
    }

    /// Mixed-kind `use inner::Flag::{self is zenum, On is ctor, Off is ctor, Flip is zfn as FlipFlag}`
    /// combined with nested `extern { TBool::Not, TNat::Mul } is zfn;`.
    zfn FlagScaled<F: Flag::Value, B: TBool::Value, N: TNat::Value>: TNat::Value {
        match FlipFlag<F> as Flag::Value {
            On => TNat::Mul<N, TNat::lit!(2)>,
            Off => match TBool::Not<B> as TBool::Value {
                TBool::True => N,
                TBool::False => TNat::Zero,
            },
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
    assert_defeq::<FlagScaled<Off, TBool::False, TNat::lit!(3)>, TNat::lit!(6)>();
    assert_defeq::<FlagScaled<On, TBool::False, TNat::lit!(3)>, TNat::lit!(3)>();
    assert_defeq::<FlagScaled<On, TBool::True, TNat::lit!(3)>, TNat::Zero>();
}
