//! First-class tag predicates/transforms and Pi attachments.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

use crate::codec::FieldTag;

du_t3::program! {
    use zenum crate::codec::FieldTag as _;
    use zfn TNat::Add as _;

    /// First-class predicate over a `FieldTag`.
    decl zfn TagPred {} <K: FieldTag::Value> -> TBool::Value;

    /// First-class transformation over a `FieldTag`.
    decl zfn TagTransform {} <K: FieldTag::Value> -> FieldTag::Value;

    /// Whether a field tag is wide (`U32`).
    zfn IsWideTag<K: FieldTag::Value>: TBool::Value {
        use FieldTag::intro::*;
        match K {
            U8 => TBool::False,
            U16 => TBool::False,
            U32 => TBool::True,
            Flag => TBool::False,
        }
    }

    impl zfn TagPred {} for IsWideTag<K>;

    /// Widen `U8 -> U16 -> U32`, leaving `U32` and `Flag` unchanged.
    zfn WidenTag<K: FieldTag::Value>: FieldTag::Value {
        use FieldTag::intro::*;
        match K {
            U8 => U16,
            U16 => U32,
            U32 => U32,
            Flag => Flag,
        }
    }

    impl zfn TagTransform {} for WidenTag<K>;

    /// Boolean conditional on naturals.
    zfn IfNat<C: TBool::Value, T: TNat::Value, E: TNat::Value>: TNat::Value {
        use TBool::intro::*;
        match C {
            True => T,
            False => E,
        }
    }

    /// Count fields satisfying predicate `P`.
    zfn CountMatching<P: TagPred::Value, S: TVec::Value<FieldTag::AsType>>: TNat::Value {
        use TVec::intro::*;
        match S as TVec::Value<FieldTag::AsType, N: TNat::Value = S::N> {
            VNil<FieldTag::AsType> => TNat::Zero,
            VCons<FieldTag::AsType, Head: FieldTag::Value, Tail: TVec::Value<FieldTag::AsType>> =>
                IfNat<
                    TagPred::App<P, Head>,
                    TNat::Succ<CountMatching<P, Tail>>,
                    CountMatching<P, Tail>
                >,
        }
    }

    /// Map a `TagTransform` across every field in schema `S`.
    zfn TransformSchema<
        F: TagTransform::Value,
        S: TVec::Value<FieldTag::AsType>,
    >: TVec::Value<FieldTag::AsType, N = S::N> {
        use TVec::intro::*;
        match S as TVec::Value<FieldTag::AsType, N: TNat::Value = S::N> {
            VNil<FieldTag::AsType> => TVec::VNil<FieldTag::AsType>,
            VCons<FieldTag::AsType, Head: FieldTag::Value, Tail: TVec::Value<FieldTag::AsType>> =>
                TVec::VCons<
                    FieldTag::AsType,
                    TagTransform::App<F, Head>,
                    TransformSchema<F, Tail>
                >,
        }
    }
}