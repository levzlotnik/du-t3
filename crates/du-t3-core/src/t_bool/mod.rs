//! `TBool`: the kernel two-element domain of type-level booleans (`True`,
//! `False`), logical connectives (`Not`, `And`, `Or`, `Xor`, `EqBool`),
//! conditionals (`If`, `IfType`), and `const` reification (`Reify`, `to_bool`).
//!
//! Hand-written with the exact expanded `zenum TBool { True, False }` MLTT +
//! NbE ABI (zero dependencies, never macro-emitted) so `TBool` is always
//! available in `du_t3::prelude::*` even under `--no-default-features`.

use super::*;

mod ops;

/// The formation position of `TBool`: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — canonical values are exactly the constructors.
    pub(super) mod seal {
        /// The seal trait: implemented only by this domain's constructors.
        #[diagnostic::on_unimplemented(
            message = "`{Self}` cannot implement the `Sealed` trait of the `TBool` domain: DTT domains are closed to external implementors",
            label = "`Sealed` is closed to types outside the `TBool` domain",
            note = "only this domain's constructors are `Sealed`, preserving the DTT closed-world invariant"
        )]
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// Every sealed constructor passes the gate.
    impl<__T: seal::Sealed> Gate for __T {}

    /// The boolean type former.
    pub struct AsType;

    /// The boolean type former is an expression.
    impl Dtt::Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zenum;
    }

    /// The boolean type former is already in normal form.
    impl HasEval for AsType {
        type __NF = AsType;
    }

    /// The boolean type former is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: `Intro`, `True`, `False`, and their call markers.
pub mod intro {
    use super::formation::seal;
    use super::*;

    /// The introduction judgement: syntactic carrier and `InferType`.
    pub trait Intro: Dtt::Intro + InferType<Type = AsType> {}

    /// The `True` constructor.
    pub struct True;

    impl True {
        /// Construct a `True` value.
        pub const fn new() -> Self {
            Self
        }
    }

    /// `True` is an expression.
    impl Dtt::Expr for True {
        type __DttExprKind = Dtt::ExprKind::ZenumCtor<AsType>;
    }

    /// `True` infers `TBool::AsType`.
    impl InferType for True {
        type Type = AsType;
    }

    /// `True` satisfies `TBool::Intro`.
    impl Intro for True {}

    /// `True` is already in canonical normal form.
    impl HasEval for True {
        type __NF = True;
    }

    /// `True` is sealed.
    impl seal::Sealed for True {}

    /// Uniform no-op call judgement for `True`.
    pub trait True__CanCall: Dtt::CanCompute {}
    impl True__CanCall for Dtt::Evaluator {}

    /// The `False` constructor.
    pub struct False;

    impl False {
        /// Construct a `False` value.
        pub const fn new() -> Self {
            Self
        }
    }

    /// `False` is an expression.
    impl Dtt::Expr for False {
        type __DttExprKind = Dtt::ExprKind::ZenumCtor<AsType>;
    }

    /// `False` infers `TBool::AsType`.
    impl InferType for False {
        type Type = AsType;
    }

    /// `False` satisfies `TBool::Intro`.
    impl Intro for False {}

    /// `False` is already in canonical normal form.
    impl HasEval for False {
        type __NF = False;
    }

    /// `False` is sealed.
    impl seal::Sealed for False {}

    /// Uniform no-op call judgement for `False`.
    pub trait False__CanCall: Dtt::CanCompute {}
    impl False__CanCall for Dtt::Evaluator {}
}

pub use intro::{False, False__CanCall, Intro, True, True__CanCall};

/// Lambda token for constructor `TBool::True`.
pub struct True__Lambda;

impl Dtt::Expr for True__Lambda {
    type __DttExprKind = Dtt::ExprKind::Zfn;
}

/// Lambda token for constructor `TBool::False`.
pub struct False__Lambda;

impl Dtt::Expr for False__Lambda {
    type __DttExprKind = Dtt::ExprKind::Zfn;
}

/// The elimination position: both `small` (term-level) and `large`
/// (universe-bumped `Type`-level) eliminators.
pub mod elim {
    use super::*;

    /// Term-level (small) elimination into `Type`.
    pub mod small {
        use super::*;

        /// The small motive family over boolean points.
        pub trait Motive: Dtt::SmallMotive {
            /// The motive's value at a point.
            type At<__P: self::Elim>: Type;
        }

        /// The exhaustive small match-arms record (`True` and `False`).
        pub trait Matcher: Dtt::SmallMatcher {
            /// The matcher's motive.
            type Motive: self::Motive;

            /// The `True` arm.
            type True: InferType<Type: IsDefEq<<Self::Motive as self::Motive>::At<True>>>;

            /// The `False` arm.
            type False: InferType<Type: IsDefEq<<Self::Motive as self::Motive>::At<False>>>;
        }

        /// The small eliminator: every boolean point eliminates (inherits
        /// `large::Elim` so small motives can invoke large elimination).
        pub trait Elim: super::large::Elim + Dtt::SmallEliminator + Sized {
            /// The eliminator's recursion, checked at the motive's value on `Self`.
            type Rec<__M: self::Matcher>: InferType<
                Type: IsDefEq<<__M::Motive as self::Motive>::At<Self>>,
            >;
        }
    }

    /// Type-level (large) elimination into `LargerType` (`SortBump` / `SortWrap`).
    pub mod large {
        use core::marker::PhantomData;

        use super::*;

        /// The large-universe seal for `SortBump`.
        pub(super) mod seal {
            /// The seal trait: implemented only by `SortBump`.
            pub trait Sealed {}
        }

        /// The pub+sealed gate on `LargerType`.
        pub trait Gate: seal::Sealed {}
        impl<__T: seal::Sealed> Gate for __T {}

        /// The lifted universe sort for large elimination of `TBool`.
        pub trait LargerType: Type + Gate + Dtt::LargerType {}

        /// The unique canonical sort inhabitant of `LargerType`.
        pub struct SortBump;

        impl Dtt::Expr for SortBump {
            type __DttExprKind = Dtt::ExprKind::SortBump<AsType>;
        }
        impl HasEval for SortBump {
            type __NF = Self;
        }
        impl Type for SortBump {}
        impl seal::Sealed for SortBump {}
        impl LargerType for SortBump {}

        /// A Tarski-style code in `LType: LargerType` decoding via `__DttUnwrap: Type`.
        pub trait LargeInfer<__LType: LargerType>:
            InferType<Type: IsDefEq<__LType>> + Dtt::LargeInfer
        {
            /// The decoded `Type` produced by large elimination.
            type __DttUnwrap: Type;
        }

        /// Canonical wrapper encoding any `OutTy: Type` into `SortBump`.
        pub struct SortWrap<__OutTy>(PhantomData<fn() -> __OutTy>);

        impl<__OutTy> Dtt::Expr for SortWrap<__OutTy> {
            type __DttExprKind = Dtt::ExprKind::SortWrap<AsType>;
        }
        impl<__OutTy: Type> InferType for SortWrap<__OutTy> {
            type Type = SortBump;
        }
        impl<__OutTy: Type> LargeInfer<SortBump> for SortWrap<__OutTy> {
            type __DttUnwrap = __OutTy;
        }

        /// The large motive family over boolean points.
        pub trait Motive: Dtt::LargeMotive {
            /// The motive's lifted sort at a point.
            type At<__P: self::Elim>: LargerType;
        }

        /// The exhaustive large match-arms record (`True` and `False`).
        pub trait Matcher: Dtt::LargeMatcher {
            /// The matcher's large motive.
            type Motive: self::Motive;

            /// The `True` arm.
            type True: LargeInfer<<Self::Motive as self::Motive>::At<True>>;

            /// The `False` arm.
            type False: LargeInfer<<Self::Motive as self::Motive>::At<False>>;
        }

        /// The large eliminator: every boolean point eliminates into `LargeInfer`.
        pub trait Elim: Intro + Dtt::LargeEliminator + Sized {
            /// The eliminator's large recursion.
            type Rec<__M: self::Matcher>: LargeInfer<<__M::Motive as self::Motive>::At<Self>>;
        }

        /// Default large motive mapping every point to `SortBump`.
        pub struct DefaultMotive;

        impl Dtt::Expr for DefaultMotive {
            type __DttExprKind = Dtt::ExprKind::DefaultMotive<AsType>;
        }
        impl Motive for DefaultMotive {
            type At<__P: self::Elim> = SortBump;
        }
    }

    pub use small::{Elim, Matcher, Motive};
}

pub use elim::{Elim, Matcher, Motive};

/// Evaluated canonical normal-form values (sealed; inherits `InferType` from `Elim`).
pub trait Value: Dtt::Value + Elim + HasEval<__NF = Self> + formation::Gate {}

/// The blanket witness of the value judgement.
impl<__Term: Elim + HasEval<__NF = Self> + formation::Gate> Value for __Term {}

/// Pure syntactic well-typed terms (no evaluation bound on `Self`).
pub trait Term: Dtt::Term + InferType<Type: IsDefEq<AsType>> {}

/// The blanket witness of the syntactic term judgement.
impl<__Term: InferType<Type: IsDefEq<AsType>>> Term for __Term {}

/// Normalizable expressions (normalization by evaluation into `Value`).
pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}

/// The blanket witness of the normalizable expression judgement.
impl<__Term: Term + HasEval<__NF: Value>> Expr for __Term {}

/// The conversion position: small and large eliminators on `True` and `False`.
pub mod conv {
    use super::*;

    /// `True` large-eliminates to its arm.
    impl elim::large::Elim for True {
        type Rec<__M: elim::large::Matcher> = __M::True;
    }

    /// `True` small-eliminates to its arm.
    impl elim::small::Elim for True {
        type Rec<__M: elim::small::Matcher> = __M::True;
    }

    /// `False` large-eliminates to its arm.
    impl elim::large::Elim for False {
        type Rec<__M: elim::large::Matcher> = __M::False;
    }

    /// `False` small-eliminates to its arm.
    impl elim::small::Elim for False {
        type Rec<__M: elim::small::Matcher> = __M::False;
    }
}

pub use ops::{
    And, And__CanCall, And__Lambda, And__LocalEval, EqBool, EqBool__CanCall, EqBool__Lambda,
    EqBool__LocalEval, If, IfType, IfType__CanCall, IfType__Lambda, IfType__LocalEval, If__CanCall,
    If__Lambda, If__LocalEval, Not, Not__CanCall, Not__Lambda, Not__LocalEval, Or, Or__CanCall,
    Or__Lambda, Or__LocalEval, Xor, Xor__CanCall, Xor__Lambda, Xor__LocalEval,
    __du_t3_compute_And, __du_t3_compute_EqBool, __du_t3_compute_If, __du_t3_compute_IfType,
    __du_t3_compute_Not, __du_t3_compute_Or, __du_t3_compute_Xor,
};

/// Runtime reification of a type-level boolean.
pub trait Reify {
    /// The boolean's value.
    const VALUE: bool;
}

impl Reify for True {
    const VALUE: bool = true;
}

impl Reify for False {
    const VALUE: bool = false;
}

/// Reifies `B` as a `bool` at compile time.
pub const fn to_bool<B: Expr>() -> bool
where
    Eval<B>: Reify,
{
    <Eval<B> as Reify>::VALUE
}
