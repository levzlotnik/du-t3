//! Positive compile-time dimensions (`Size >= 1`), bounded positive-size
//! arithmetic (`Le`, `SubLe`), and `USize` runtime length carriers bridging DTT
//! terms into raw-pointer buffer sizes and offsets.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TOrdering};

du_t3::program! {
    extern TOrdering::IsEqual is zfn;

    /// Strictly positive Peano natural numbers (`>= 1`).
    ///
    /// Using `Size` instead of `TNat` for tensor extents makes zero-sized
    /// dimensions unrepresentable by construction, which is what removes the
    /// runtime "length must be positive" guard from [`crate::buffer`].
    zenum Size {
        /// Dimension of extent `1`.
        One,
        /// Successor of a positive dimension (`S + 1`).
        Succ<S: Size::Value>,
    }

    /// Compile-time `usize` carrier used to project DTT lengths and flattened
    /// coordinates directly into runtime `Buffer` sizes and unchecked offsets.
    zstruct USize {
        /// The compile-time `usize` value.
        const SIZE: usize;
    }

    /// Bridges any Peano natural `N: TNat` (`>= 0`) into a [`USize`] carrier.
    zfn NatToUSize<N: TNat::Value>: USize::Value {
        use TNat::intro::*;
        match N {
            Zero => USize::Value {
                const SIZE: usize = 0;
            },
            Succ<K: TNat::Value> => {
                let Prev: USize::Value = NatToUSize<K>;
                USize::Value {
                    const SIZE: usize = 1 + <Prev as USize::Value>::SIZE;
                }
            },
        }
    }

    /// Converts `N + 1` (given `N: TNat`) into a positive [`Size`] (`>= 1`).
    ///
    /// This is the bridge that turns bounded index algebra expressed in `TNat`
    /// (offsets, slack, cosizes) back into the strictly positive `Size` world
    /// where zero extents are unrepresentable.
    zfn NatSuccToSize<N: TNat::Value>: Size::Value {
        use TNat::intro::*;
        match N {
            Zero => Size::One,
            Succ<K: TNat::Value> => Size::Succ<NatSuccToSize<K>>,
        }
    }

    impl zenum Size {
        /// Positive dimension literal supporting `1..=24` and rejecting `0`
        /// at compile time.
        ///
        /// Every expanded path is `$crate`-relative so downstream crates and
        /// doctests can invoke `Size::lit!` without importing `Size::One` or
        /// `Size::Succ`.
        pub macro_rules! lit {
            (0) => {
                compile_error!(
                    "tensor dimension Size must be >= 1; zero-sized dimensions are unrepresentable"
                )
            };
            (1) => { $crate::size::Size::One };
            (2) => { $crate::size::Size::Succ<$crate::size::Size::lit!(1)> };
            (3) => { $crate::size::Size::Succ<$crate::size::Size::lit!(2)> };
            (4) => { $crate::size::Size::Succ<$crate::size::Size::lit!(3)> };
            (5) => { $crate::size::Size::Succ<$crate::size::Size::lit!(4)> };
            (6) => { $crate::size::Size::Succ<$crate::size::Size::lit!(5)> };
            (7) => { $crate::size::Size::Succ<$crate::size::Size::lit!(6)> };
            (8) => { $crate::size::Size::Succ<$crate::size::Size::lit!(7)> };
            (9) => { $crate::size::Size::Succ<$crate::size::Size::lit!(8)> };
            (10) => { $crate::size::Size::Succ<$crate::size::Size::lit!(9)> };
            (11) => { $crate::size::Size::Succ<$crate::size::Size::lit!(10)> };
            (12) => { $crate::size::Size::Succ<$crate::size::Size::lit!(11)> };
            (13) => { $crate::size::Size::Succ<$crate::size::Size::lit!(12)> };
            (14) => { $crate::size::Size::Succ<$crate::size::Size::lit!(13)> };
            (15) => { $crate::size::Size::Succ<$crate::size::Size::lit!(14)> };
            (16) => { $crate::size::Size::Succ<$crate::size::Size::lit!(15)> };
            (17) => { $crate::size::Size::Succ<$crate::size::Size::lit!(16)> };
            (18) => { $crate::size::Size::Succ<$crate::size::Size::lit!(17)> };
            (19) => { $crate::size::Size::Succ<$crate::size::Size::lit!(18)> };
            (20) => { $crate::size::Size::Succ<$crate::size::Size::lit!(19)> };
            (21) => { $crate::size::Size::Succ<$crate::size::Size::lit!(20)> };
            (22) => { $crate::size::Size::Succ<$crate::size::Size::lit!(21)> };
            (23) => { $crate::size::Size::Succ<$crate::size::Size::lit!(22)> };
            (24) => { $crate::size::Size::Succ<$crate::size::Size::lit!(23)> };
            ($other:tt) => {
                compile_error!("Size::lit! supports positive integer literals in 1..=24")
            };
        }

        /// Converts a positive [`Size`] into the corresponding [`TNat`] (`>= 1`).
        zfn ToNat<Self>: TNat::Value {
            use Size::intro::*;
            match Self {
                One => TNat::lit!(1),
                Succ<S: Size::Value> => TNat::Succ<ToNat<S>>,
            }
        }

        /// Returns `Self - 1` as a [`TNat`] (`>= 0`).
        zfn Pred<Self>: TNat::Value {
            use Size::intro::*;
            match Self {
                One => TNat::Zero,
                Succ<S: Size::Value> => Size::ToNat<S>,
            }
        }

        /// Projects a positive [`Size`] directly into a [`USize`] carrier.
        zfn ToUSize<Self>: USize::Value {
            use Size::intro::*;
            match Self {
                One => USize::Value {
                    const SIZE: usize = 1;
                },
                Succ<S: Size::Value> => {
                    let Prev: USize::Value = ToUSize<S>;
                    USize::Value {
                        const SIZE: usize = 1 + <Prev as USize::Value>::SIZE;
                    }
                },
            }
        }

        /// Addition of two positive dimensions: `Self + Other >= 2`.
        zfn Add<Self, Other: Size::Value>: Size::Value {
            use Size::intro::*;
            match Self {
                One => Succ<Other>,
                Succ<S: Size::Value> => Succ<Add<S, Other>>,
            }
        }

        /// Multiplication of two positive dimensions: `Self * Other >= 1`.
        zfn Mul<Self, Other: Size::Value>: Size::Value {
            use Size::intro::*;
            match Self {
                One => Other,
                Succ<S: Size::Value> => Size::Add<Other, Mul<S, Other>>,
            }
        }

        /// Three-way comparison of `Self` against `Other`.
        zfn Compare<Self, Other: Size::Value>: TOrdering::Value {
            use Size::intro::*;
            match Self {
                One => match Other {
                    One => TOrdering::Equal,
                    Succ<K: Size::Value> => TOrdering::Less,
                },
                Succ<S: Size::Value> => match Other {
                    One => TOrdering::Greater,
                    Succ<K: Size::Value> => Compare<S, K>,
                },
            }
        }

        /// Boolean equality of two positive dimensions.
        zfn EqSize<Self, Other: Size::Value>: TBool::Value {
            TOrdering::IsEqual<Size::Compare<Self, Other>>
        }

        /// Boolean `Self <= Other`.
        ///
        /// `Cosize(L)` only describes a *reachable* span; a tensor whose
        /// `BufLen` is smaller than that span cannot be addressed safely. Every
        /// kernel therefore carries
        /// `Size::Le<Cosize, BufLen>: IsDefEq<TBool::True>` in its
        /// `where` clause, so the `Cosize <= BufLen` side condition is decided
        /// by `rustc`'s trait solver instead of at runtime.
        zfn Le<Self, Other: Size::Value>: TBool::Value {
            use TOrdering::intro::*;
            match Size::Compare<Self, Other> as TOrdering::Value {
                Less => TBool::True,
                Equal => TBool::True,
                Greater => TBool::False,
            }
        }

        /// Saturating positive-dimension subtraction `Self - Small` as a
        /// [`TNat`] (`0` when `Small >= Self`).
        ///
        /// This is the slack computation behind
        /// [`crate::layout::CoordToFlatIdx`]: with `Off` a `TNat` offset,
        /// `SubLe(BufLen, Off + 1)` is exactly the room left above the offset,
        /// and it saturates to `0` the moment `Off` reaches or passes
        /// `BufLen`, which makes an out-of-bounds flat coordinate fail to
        /// normalize into `DimIdx<BufLen>`.
        zfn SubLe<Self, Small: Size::Value>: TNat::Value {
            use Size::intro::*;
            match Self {
                One => match Small {
                    One => TNat::Zero,
                    Succ<K: Size::Value> => TNat::Zero,
                },
                Succ<S: Size::Value> => match Small {
                    One => Size::ToNat<S>,
                    Succ<K: Size::Value> => SubLe<S, K>,
                },
            }
        }
    }
}

/// Runtime element count of the positive dimension `N`.
///
/// `Size` is `One | Succ<S>`, so the returned value is `>= 1` by construction
/// and callers never need to re-check positivity before allocating.
#[inline]
pub fn len_of<N>() -> usize
where
    N: Size::Value,
    Size::ToUSize<N>: USize::Expr,
{
    <Size::ToUSize<N> as USize::Expr>::SIZE
}
