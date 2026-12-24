//! Positive compile-time dimensions (`Dim`), bounded indices (`SliceIdx`), and
//! runtime `usize` bridge (`USize`).

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Strictly positive Peano dimension (`>= 1`).
    zenum Dim {
        One,
        Succ<D: Dim::Value>,
    }

    /// Runtime `usize` carrier record.
    zstruct USize {
        const VALUE: usize;
    }

    impl zenum Dim {
        /// Literal helper: `Dim::lit!(3)` expands to `Succ<Succ<One>>`.
        pub macro_rules! lit {
            (1) => { $crate::dim::Dim::One };
            (2) => { $crate::dim::Dim::Succ<$crate::dim::Dim::One> };
            (3) => { $crate::dim::Dim::Succ<$crate::dim::Dim::lit!(2)> };
            (4) => { $crate::dim::Dim::Succ<$crate::dim::Dim::lit!(3)> };
            (5) => { $crate::dim::Dim::Succ<$crate::dim::Dim::lit!(4)> };
            (6) => { $crate::dim::Dim::Succ<$crate::dim::Dim::lit!(5)> };
            (8) => { $crate::dim::Dim::Succ<$crate::dim::Dim::Succ<$crate::dim::Dim::lit!(6)>> };
            (12) => { $crate::dim::Dim::Mul<$crate::dim::Dim::lit!(3), $crate::dim::Dim::lit!(4)> };
        }

        /// Addition on positive dimensions: `1 + other = Succ<other>`.
        zfn Add<Self, Other: Dim::Value>: Dim::Value {
            use Dim::intro::*;
            match Self {
                One => Succ<Other>,
                Succ<D: Dim::Value> => Succ<Add<D, Other>>,
            }
        }

        /// Multiplication on positive dimensions.
        zfn Mul<Self, Other: Dim::Value>: Dim::Value {
            use Dim::intro::*;
            match Self {
                One => Other,
                Succ<D: Dim::Value> => Dim::Add<Other, Mul<D, Other>>,
            }
        }

        /// `Self <= Other` as a compile-time `TBool`.
        zfn Le<Self, Other: Dim::Value>: TBool::Value {
            use Dim::intro::*;
            match Self {
                One => TBool::True,
                Succ<D: Dim::Value> => match Other {
                    One => TBool::False,
                    Succ<O: Dim::Value> => Le<D, O>,
                },
            }
        }

        /// Reify a positive dimension to a runtime `USize`.
        zfn ToUSize<Self>: USize::Value {
            use Dim::intro::*;
            match Self {
                One => USize::Value {
                    const VALUE: usize = 1;
                },
                Succ<D: Dim::Value> => {
                    let Prev: USize::Value = ToUSize<D>;
                    USize::Value {
                        const VALUE: usize = <Prev as USize::Value>::VALUE + 1;
                    }
                }
            }
        }
    }

    /// Add a `TNat` offset (`>= 0`) to a positive `Dim` (`>= 1`), yielding a `Dim`.
    zfn NatPlusDim<Start: TNat::Value, Len: Dim::Value>: Dim::Value {
        match Start {
            TNat::Zero => Len,
            TNat::Succ<K: TNat::Value> => Dim::Succ<NatPlusDim<K, Len>>,
        }
    }

    /// Reify a `TNat` offset to a runtime `USize`.
    zfn NatToUSize<N: TNat::Value>: USize::Value {
        match N {
            TNat::Zero => USize::Value {
                const VALUE: usize = 0;
            },
            TNat::Succ<K: TNat::Value> => {
                let Prev: USize::Value = NatToUSize<K>;
                USize::Value {
                    const VALUE: usize = <Prev as USize::Value>::VALUE + 1;
                }
            }
        }
    }

    /// Bounded index `0 <= i < Cap` for a positive capacity `Cap: Dim::Value`.
    zenum SliceIdx: <Cap: Dim::Value> -> Type {
        IZero<K: Dim::Value> => SliceIdx::Value<Cap = K>,
        ISucc<K: Dim::Value, Prev: SliceIdx::Value<Cap = K>>
            => SliceIdx::Value<Cap = Dim::Succ<K>>,
    }

    impl zenum SliceIdx {
        /// Reify a bounded index to a runtime `USize`.
        zfn ToUSize<Self>: USize::Value {
            use SliceIdx::intro::*;
            match Self as SliceIdx::Value<Cap: Dim::Value = Self::Cap> {
                IZero<K: Dim::Value> => USize::Value {
                    const VALUE: usize = 0;
                },
                ISucc<K: Dim::Value, Prev: SliceIdx::Value<Cap = K>> => {
                    let P: USize::Value = ToUSize<Prev>;
                    USize::Value {
                        const VALUE: usize = <P as USize::Value>::VALUE + 1;
                    }
                }
            }
        }
    }

    /// Return the runtime `usize` value of `N: Dim::Value`.
    #[inline]
    pub fn dim_len<N: Dim::Value>() -> usize
    where
        Dim::ToUSize<N>: USize::Value,
    {
        <Dim::ToUSize<N> as USize::Value>::VALUE
    }
}
