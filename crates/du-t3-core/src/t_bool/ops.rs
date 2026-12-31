//! Hand-written MLTT + NbE operations attached to [`super`]:
//! `Not`, `And`, `Or`, `Xor`, `EqBool`, `If`, and `IfType`.

use core::marker::PhantomData;

use super::super::*;
use super::{AsType, Elim, Expr, False, Matcher, Motive, Term, True, Value};

/// Internal helper emitting a unary or binary `TBool -> TBool` operation with
/// the exact macro-emitted `__du_t3_compute_<Name>` + `_match_0` ABI.
macro_rules! bool_binop {
    (
        $(#[$doc:meta])*
        mod $mod_name:ident,
        fn $name:ident,
        lambda $lam:ident,
        cancall $cc:ident,
        localeval $le:ident,
        true_arm: ($($t_where:tt)*) => $t_nf:ty ; $t_res:ty,
        false_arm: ($($f_where:tt)*) => $f_nf:ty ; $f_res:ty $(,)?
    ) => {
        $(#[$doc])*
        pub type $name<__Self, Other> = $mod_name::$name<__Self, Other>;
        /// Lambda token for this clause-function.
        pub use $mod_name::AsTerm as $lam;
        /// Call judgement for this clause-function.
        pub use $mod_name::__CanCall as $cc;
        /// Local evaluation alias for this clause-function.
        #[doc(hidden)]
        pub use $mod_name::__LocalEval as $le;

        /// Hidden compute module for this clause-function.
        #[doc(hidden)]
        pub mod $mod_name {
            use super::*;

            /// Unevaluated application carrier.
            #[doc(hidden)]
            pub struct $name<__Self, Other>(PhantomData<fn() -> (__Self, Other)>);

            /// Zero-generic term token identifying this clause-function.
            #[doc(hidden)]
            pub struct AsTerm;
            impl Dtt::Expr for AsTerm {
                type __DttExprKind = Dtt::ExprKind::Zfn;
            }
            impl<__Self, Other> Dtt::Expr for $name<__Self, Other> {
                type __DttExprKind = Dtt::ExprKind::ZfnApp<AsTerm>;
            }
            impl<__Self: Term, Other: Term> InferType for $name<__Self, Other> {
                type Type = AsType;
            }

            /// Call judgement for this clause-function.
            pub trait __CanCall<__Self: Value, Other: Value>: Dtt::CanCompute {
                /// Evaluated canonical output.
                type __Dtt_Out: Value;
            }

            /// Local projection alias inside trait bounds.
            pub type __LocalEval<__E: __CanCall<__Self, Other>, __Self: Value, Other: Value> =
                <__E as __CanCall<__Self, Other>>::__Dtt_Out;

            impl<__Self: Value, Other: Value> __CanCall<__Self, Other> for Dtt::Evaluator
            where
                <__Self as Elim>::Rec<_match_0::Matcher<Other>>: HasEval<__NF: Value>,
            {
                type __Dtt_Out = Eval<<__Self as Elim>::Rec<_match_0::Matcher<Other>>>;
            }

            impl<__Self: Expr, Other: Expr> HasEval for $name<__Self, Other>
            where
                Dtt::Evaluator: __CanCall<Eval<__Self>, Eval<Other>>,
            {
                type __NF = <Dtt::Evaluator as __CanCall<Eval<__Self>, Eval<Other>>>::__Dtt_Out;
            }

            /// Match capture module for this operation.
            #[doc(hidden)]
            pub mod _match_0 {
                use super::*;

                /// Stripped capture telescope.
                pub trait Input: Dtt::MatchInput {
                    /// Receiver slot.
                    type __Self: Value;
                    /// Second operand slot.
                    type Other: Value;
                }

                /// Arm return-type check and result projection.
                pub trait ArmCheck: Dtt::ArmCheck + Input + HasEval {
                    /// Checked arm result.
                    type Result: Expr;
                }

                /// The `True` arm carrier.
                #[doc(hidden)]
                pub struct ArmTrue<Other>(PhantomData<fn() -> Other>);
                impl<Other> Dtt::Expr for ArmTrue<Other> {
                    type __DttExprKind = Dtt::ExprKind::MatchArm<AsType, Motive, Matcher<Other>>;
                }
                impl<Other> InferType for ArmTrue<Other> {
                    type Type = MatchAsType;
                }
                impl<Other: Value> Input for ArmTrue<Other> {
                    type __Self = True;
                    type Other = Other;
                }
                /// Computation trait for the `True` arm.
                pub trait ArmTrue__CanCall<Other: Value>: Dtt::CanCompute {
                    /// Evaluated output of the `True` arm.
                    type __Dtt_Arm_Out: Value;
                }
                impl<Other: Value> ArmTrue__CanCall<Other> for Dtt::Evaluator
                where
                    $($t_where)*
                {
                    type __Dtt_Arm_Out = $t_nf;
                }
                impl<Other: Value> HasEval for ArmTrue<Other>
                where
                    Dtt::Evaluator: ArmTrue__CanCall<Other>,
                {
                    type __NF = <Dtt::Evaluator as ArmTrue__CanCall<Other>>::__Dtt_Arm_Out;
                }
                impl<Other: Value> ArmCheck for ArmTrue<Other>
                where
                    Dtt::Evaluator: ArmTrue__CanCall<Other>,
                    $($t_where)*
                {
                    type Result = $t_res;
                }

                /// The `False` arm carrier.
                #[doc(hidden)]
                pub struct ArmFalse<Other>(PhantomData<fn() -> Other>);
                impl<Other> Dtt::Expr for ArmFalse<Other> {
                    type __DttExprKind = Dtt::ExprKind::MatchArm<AsType, Motive, Matcher<Other>>;
                }
                impl<Other> InferType for ArmFalse<Other> {
                    type Type = MatchAsType;
                }
                impl<Other: Value> Input for ArmFalse<Other> {
                    type __Self = False;
                    type Other = Other;
                }
                /// Computation trait for the `False` arm.
                pub trait ArmFalse__CanCall<Other: Value>: Dtt::CanCompute {
                    /// Evaluated output of the `False` arm.
                    type __Dtt_Arm_Out: Value;
                }
                impl<Other: Value> ArmFalse__CanCall<Other> for Dtt::Evaluator
                where
                    $($f_where)*
                {
                    type __Dtt_Arm_Out = $f_nf;
                }
                impl<Other: Value> HasEval for ArmFalse<Other>
                where
                    Dtt::Evaluator: ArmFalse__CanCall<Other>,
                {
                    type __NF = <Dtt::Evaluator as ArmFalse__CanCall<Other>>::__Dtt_Arm_Out;
                }
                impl<Other: Value> ArmCheck for ArmFalse<Other>
                where
                    Dtt::Evaluator: ArmFalse__CanCall<Other>,
                    $($f_where)*
                {
                    type Result = $f_res;
                }

                /// Constant motive type former evaluating to `TBool::AsType`.
                #[doc(hidden)]
                pub struct MatchAsType;
                impl Dtt::Expr for MatchAsType {
                    type __DttExprKind = Dtt::ExprKind::MatchAsType;
                }
                impl HasEval for MatchAsType {
                    type __NF = AsType;
                }
                impl Type for MatchAsType {}

                /// Match motive.
                #[doc(hidden)]
                pub struct Motive;
                impl Dtt::Expr for Motive {
                    type __DttExprKind = Dtt::ExprKind::Motive<AsType>;
                }
                impl super::Motive for Motive {
                    type At<__At: Elim> = MatchAsType;
                }

                /// Exhaustive match-arms record.
                #[doc(hidden)]
                pub struct Matcher<Other>(PhantomData<fn() -> Other>);
                impl<Other> Dtt::Expr for Matcher<Other> {
                    type __DttExprKind = Dtt::ExprKind::Matcher<AsType, Motive>;
                }
                impl<Other: Value> super::Matcher for Matcher<Other> {
                    type Motive = Motive;
                    type True = ArmTrue<Other>;
                    type False = ArmFalse<Other>;
                }
            }
        }
    };
}

/// Negation of the receiver.
pub type Not<__Self> = __du_t3_compute_Not::Not<__Self>;
/// Lambda token for `Not`.
pub use __du_t3_compute_Not::AsTerm as Not__Lambda;
/// Call judgement for `Not`.
pub use __du_t3_compute_Not::__CanCall as Not__CanCall;
/// Local evaluation alias for `Not`.
#[doc(hidden)]
pub use __du_t3_compute_Not::__LocalEval as Not__LocalEval;

/// Hidden compute module for `Not`.
#[doc(hidden)]
pub mod __du_t3_compute_Not {
    use super::*;

    /// Unevaluated application carrier.
    #[doc(hidden)]
    pub struct Not<__Self>(PhantomData<fn() -> __Self>);

    /// Zero-generic term token identifying `Not`.
    #[doc(hidden)]
    pub struct AsTerm;
    impl Dtt::Expr for AsTerm {
        type __DttExprKind = Dtt::ExprKind::Zfn;
    }
    impl<__Self> Dtt::Expr for Not<__Self> {
        type __DttExprKind = Dtt::ExprKind::ZfnApp<AsTerm>;
    }
    impl<__Self: Term> InferType for Not<__Self> {
        type Type = AsType;
    }

    /// Call judgement for `Not`.
    pub trait __CanCall<__Self: Value>: Dtt::CanCompute {
        /// Evaluated canonical output.
        type __Dtt_Out: Value;
    }

    /// Local projection alias inside trait bounds.
    pub type __LocalEval<__E: __CanCall<__Self>, __Self: Value> =
        <__E as __CanCall<__Self>>::__Dtt_Out;

    impl<__Self: Value> __CanCall<__Self> for Dtt::Evaluator
    where
        <__Self as Elim>::Rec<_match_0::Matcher>: HasEval<__NF: Value>,
    {
        type __Dtt_Out = Eval<<__Self as Elim>::Rec<_match_0::Matcher>>;
    }

    impl<__Self: Expr> HasEval for Not<__Self>
    where
        Dtt::Evaluator: __CanCall<Eval<__Self>>,
    {
        type __NF = <Dtt::Evaluator as __CanCall<Eval<__Self>>>::__Dtt_Out;
    }

    /// Match capture module for `Not`.
    #[doc(hidden)]
    pub mod _match_0 {
        use super::*;

        /// Stripped capture telescope.
        pub trait Input: Dtt::MatchInput {
            /// Receiver slot.
            type __Self: Value;
        }

        /// Arm return-type check and result projection.
        pub trait ArmCheck: Dtt::ArmCheck + Input + HasEval {
            /// Checked arm result.
            type Result: Expr;
        }

        /// The `True` arm carrier.
        #[doc(hidden)]
        pub struct ArmTrue;
        impl Dtt::Expr for ArmTrue {
            type __DttExprKind = Dtt::ExprKind::MatchArm<AsType, Motive, Matcher>;
        }
        impl InferType for ArmTrue {
            type Type = MatchAsType;
        }
        impl Input for ArmTrue {
            type __Self = True;
        }
        /// Computation trait for the `True` arm.
        pub trait ArmTrue__CanCall: Dtt::CanCompute {
            /// Evaluated output.
            type __Dtt_Arm_Out: Value;
        }
        impl ArmTrue__CanCall for Dtt::Evaluator {
            type __Dtt_Arm_Out = False;
        }
        impl HasEval for ArmTrue
        where
            Dtt::Evaluator: ArmTrue__CanCall,
        {
            type __NF = <Dtt::Evaluator as ArmTrue__CanCall>::__Dtt_Arm_Out;
        }
        impl ArmCheck for ArmTrue
        where
            Dtt::Evaluator: ArmTrue__CanCall,
        {
            type Result = False;
        }

        /// The `False` arm carrier.
        #[doc(hidden)]
        pub struct ArmFalse;
        impl Dtt::Expr for ArmFalse {
            type __DttExprKind = Dtt::ExprKind::MatchArm<AsType, Motive, Matcher>;
        }
        impl InferType for ArmFalse {
            type Type = MatchAsType;
        }
        impl Input for ArmFalse {
            type __Self = False;
        }
        /// Computation trait for the `False` arm.
        pub trait ArmFalse__CanCall: Dtt::CanCompute {
            /// Evaluated output.
            type __Dtt_Arm_Out: Value;
        }
        impl ArmFalse__CanCall for Dtt::Evaluator {
            type __Dtt_Arm_Out = True;
        }
        impl HasEval for ArmFalse
        where
            Dtt::Evaluator: ArmFalse__CanCall,
        {
            type __NF = <Dtt::Evaluator as ArmFalse__CanCall>::__Dtt_Arm_Out;
        }
        impl ArmCheck for ArmFalse
        where
            Dtt::Evaluator: ArmFalse__CanCall,
        {
            type Result = True;
        }

        /// Constant motive type former evaluating to `TBool::AsType`.
        #[doc(hidden)]
        pub struct MatchAsType;
        impl Dtt::Expr for MatchAsType {
            type __DttExprKind = Dtt::ExprKind::MatchAsType;
        }
        impl HasEval for MatchAsType {
            type __NF = AsType;
        }
        impl Type for MatchAsType {}

        /// Match motive.
        #[doc(hidden)]
        pub struct Motive;
        impl Dtt::Expr for Motive {
            type __DttExprKind = Dtt::ExprKind::Motive<AsType>;
        }
        impl super::Motive for Motive {
            type At<__At: Elim> = MatchAsType;
        }

        /// Exhaustive match-arms record.
        #[doc(hidden)]
        pub struct Matcher;
        impl Dtt::Expr for Matcher {
            type __DttExprKind = Dtt::ExprKind::Matcher<AsType, Motive>;
        }
        impl super::Matcher for Matcher {
            type Motive = Motive;
            type True = ArmTrue;
            type False = ArmFalse;
        }
    }
}

bool_binop! {
    /// Conjunction with the receiver as the left operand.
    mod __du_t3_compute_And,
    fn And,
    lambda And__Lambda,
    cancall And__CanCall,
    localeval And__LocalEval,
    true_arm: () => Other ; Other,
    false_arm: () => False ; False,
}

bool_binop! {
    /// Disjunction with the receiver as the left operand.
    mod __du_t3_compute_Or,
    fn Or,
    lambda Or__Lambda,
    cancall Or__CanCall,
    localeval Or__LocalEval,
    true_arm: () => True ; True,
    false_arm: () => Other ; Other,
}

bool_binop! {
    /// Exclusive-or with the receiver as the left operand.
    mod __du_t3_compute_Xor,
    fn Xor,
    lambda Xor__Lambda,
    cancall Xor__CanCall,
    localeval Xor__LocalEval,
    true_arm: (Dtt::Evaluator: Not__CanCall<Other>) => Not__LocalEval<Dtt::Evaluator, Other> ; Not<Other>,
    false_arm: () => Other ; Other,
}

bool_binop! {
    /// Boolean equality (`True` iff both operands match).
    mod __du_t3_compute_EqBool,
    fn EqBool,
    lambda EqBool__Lambda,
    cancall EqBool__CanCall,
    localeval EqBool__LocalEval,
    true_arm: () => Other ; Other,
    false_arm: (Dtt::Evaluator: Not__CanCall<Other>) => Not__LocalEval<Dtt::Evaluator, Other> ; Not<Other>,
}

/// The type-level conditional: `Then` when the receiver is `True`, `Else` when
/// it is `False`. Both branches check against the same type `T`.
pub type If<T, __Self, Then, Else> = __du_t3_compute_If::If<T, __Self, Then, Else>;
/// Lambda token for `If`.
pub use __du_t3_compute_If::AsTerm as If__Lambda;
/// Call judgement for `If`.
pub use __du_t3_compute_If::__CanCall as If__CanCall;
/// Local evaluation alias for `If`.
#[doc(hidden)]
pub use __du_t3_compute_If::__LocalEval as If__LocalEval;

/// Hidden compute module for `If`.
#[doc(hidden)]
pub mod __du_t3_compute_If {
    use super::*;

    /// Unevaluated application carrier.
    #[doc(hidden)]
    pub struct If<T, __Self, Then, Else>(PhantomData<fn() -> (T, __Self, Then, Else)>);

    /// Zero-generic term token identifying `If`.
    #[doc(hidden)]
    pub struct AsTerm;
    impl Dtt::Expr for AsTerm {
        type __DttExprKind = Dtt::ExprKind::Zfn;
    }
    impl<T, __Self, Then, Else> Dtt::Expr for If<T, __Self, Then, Else> {
        type __DttExprKind = Dtt::ExprKind::ZfnApp<AsTerm>;
    }
    impl<T: Type, __Self: Term, Then: InferType<Type: IsDefEq<T>>, Else: InferType<Type: IsDefEq<T>>>
        InferType for If<T, __Self, Then, Else>
    {
        type Type = T;
    }

    /// Call judgement for `If`.
    pub trait __CanCall<T: Type, __Self: Value, Then: OfType<T>, Else: OfType<T>>:
        Dtt::CanCompute
    {
        /// Evaluated canonical output.
        type __Dtt_Out: OfType<T> + HasEval<__NF = Self::__Dtt_Out>;
    }

    /// Local projection alias inside trait bounds.
    pub type __LocalEval<
        __E: __CanCall<T, __Self, Then, Else>,
        T: Type,
        __Self: Value,
        Then: OfType<T>,
        Else: OfType<T>,
    > = <__E as __CanCall<T, __Self, Then, Else>>::__Dtt_Out;

    impl<T: Type, __Self: Value, Then: OfType<T>, Else: OfType<T>>
        __CanCall<T, __Self, Then, Else> for Dtt::Evaluator
    where
        <__Self as Elim>::Rec<_match_0::Matcher<T, Then, Else>>: HasEval,
        Eval<<__Self as Elim>::Rec<_match_0::Matcher<T, Then, Else>>>:
            OfType<T> + HasEval<__NF = Eval<<__Self as Elim>::Rec<_match_0::Matcher<T, Then, Else>>>>,
    {
        type __Dtt_Out = Eval<<__Self as Elim>::Rec<_match_0::Matcher<T, Then, Else>>>;
    }

    impl<T: Type, __Self: Expr, Then: OfType<T>, Else: OfType<T>> HasEval
        for If<T, __Self, Then, Else>
    where
        Dtt::Evaluator: __CanCall<T, Eval<__Self>, Eval<Then>, Eval<Else>>,
    {
        type __NF =
            <Dtt::Evaluator as __CanCall<T, Eval<__Self>, Eval<Then>, Eval<Else>>>::__Dtt_Out;
    }

    /// Match capture module for `If`.
    #[doc(hidden)]
    pub mod _match_0 {
        use super::*;

        /// Stripped capture telescope.
        pub trait Input: Dtt::MatchInput {
            /// Result type slot.
            type T: Type;
            /// Receiver slot.
            type __Self: Value;
            /// True branch slot.
            type Then: OfType<Self::T>;
            /// False branch slot.
            type Else: OfType<Self::T>;
        }

        /// Arm return-type check and result projection.
        pub trait ArmCheck: Dtt::ArmCheck + Input + HasEval {
            /// Checked arm result.
            type Result: OfType<Self::T>;
        }

        /// The `True` arm carrier.
        #[doc(hidden)]
        pub struct ArmTrue<T, Then, Else>(PhantomData<fn() -> (T, Then, Else)>);
        impl<T, Then, Else> Dtt::Expr for ArmTrue<T, Then, Else> {
            type __DttExprKind =
                Dtt::ExprKind::MatchArm<AsType, Motive<T>, Matcher<T, Then, Else>>;
        }
        impl<T: Type, Then, Else> InferType for ArmTrue<T, Then, Else> {
            type Type = MatchAsType<T>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> Input for ArmTrue<T, Then, Else> {
            type T = T;
            type __Self = True;
            type Then = Then;
            type Else = Else;
        }
        /// Computation trait for the `True` arm.
        pub trait ArmTrue__CanCall<T: Type, Then: OfType<T>, Else: OfType<T>>:
            Dtt::CanCompute
        {
            /// Evaluated output.
            type __Dtt_Arm_Out: OfType<T> + HasEval<__NF = Self::__Dtt_Arm_Out>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> ArmTrue__CanCall<T, Then, Else>
            for Dtt::Evaluator
        {
            type __Dtt_Arm_Out = Eval<Then>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> HasEval for ArmTrue<T, Then, Else>
        where
            Dtt::Evaluator: ArmTrue__CanCall<T, Then, Else>,
        {
            type __NF = <Dtt::Evaluator as ArmTrue__CanCall<T, Then, Else>>::__Dtt_Arm_Out;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> ArmCheck for ArmTrue<T, Then, Else>
        where
            Dtt::Evaluator: ArmTrue__CanCall<T, Then, Else>,
        {
            type Result = Then;
        }

        /// The `False` arm carrier.
        #[doc(hidden)]
        pub struct ArmFalse<T, Then, Else>(PhantomData<fn() -> (T, Then, Else)>);
        impl<T, Then, Else> Dtt::Expr for ArmFalse<T, Then, Else> {
            type __DttExprKind =
                Dtt::ExprKind::MatchArm<AsType, Motive<T>, Matcher<T, Then, Else>>;
        }
        impl<T: Type, Then, Else> InferType for ArmFalse<T, Then, Else> {
            type Type = MatchAsType<T>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> Input for ArmFalse<T, Then, Else> {
            type T = T;
            type __Self = False;
            type Then = Then;
            type Else = Else;
        }
        /// Computation trait for the `False` arm.
        pub trait ArmFalse__CanCall<T: Type, Then: OfType<T>, Else: OfType<T>>:
            Dtt::CanCompute
        {
            /// Evaluated output.
            type __Dtt_Arm_Out: OfType<T> + HasEval<__NF = Self::__Dtt_Arm_Out>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> ArmFalse__CanCall<T, Then, Else>
            for Dtt::Evaluator
        {
            type __Dtt_Arm_Out = Eval<Else>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> HasEval for ArmFalse<T, Then, Else>
        where
            Dtt::Evaluator: ArmFalse__CanCall<T, Then, Else>,
        {
            type __NF = <Dtt::Evaluator as ArmFalse__CanCall<T, Then, Else>>::__Dtt_Arm_Out;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> ArmCheck for ArmFalse<T, Then, Else>
        where
            Dtt::Evaluator: ArmFalse__CanCall<T, Then, Else>,
        {
            type Result = Else;
        }

        /// Parameterized motive type former evaluating to `Eval<T>`.
        #[doc(hidden)]
        pub struct MatchAsType<T>(PhantomData<fn() -> T>);
        impl<T> Dtt::Expr for MatchAsType<T> {
            type __DttExprKind = Dtt::ExprKind::MatchAsType;
        }
        impl<T: HasEval> HasEval for MatchAsType<T> {
            type __NF = Eval<T>;
        }
        impl<T: Type> Type for MatchAsType<T> {}

        /// Match motive.
        #[doc(hidden)]
        pub struct Motive<T>(PhantomData<fn() -> T>);
        impl<T> Dtt::Expr for Motive<T> {
            type __DttExprKind = Dtt::ExprKind::Motive<AsType>;
        }
        impl<T: Type> super::Motive for Motive<T> {
            type At<__At: Elim> = MatchAsType<T>;
        }

        /// Exhaustive match-arms record.
        #[doc(hidden)]
        pub struct Matcher<T, Then, Else>(PhantomData<fn() -> (T, Then, Else)>);
        impl<T, Then, Else> Dtt::Expr for Matcher<T, Then, Else> {
            type __DttExprKind = Dtt::ExprKind::Matcher<AsType, Motive<T>>;
        }
        impl<T: Type, Then: OfType<T>, Else: OfType<T>> super::Matcher for Matcher<T, Then, Else> {
            type Motive = Motive<T>;
            type True = ArmTrue<T, Then, Else>;
            type False = ArmFalse<T, Then, Else>;
        }
    }
}

/// Large elimination on the receiver: the type `Then` or `Else` itself.
pub type IfType<__Self, Then, Else> = __du_t3_compute_IfType::IfType<__Self, Then, Else>;
/// Lambda token for `IfType`.
pub use __du_t3_compute_IfType::AsTerm as IfType__Lambda;
/// Call judgement for `IfType`.
pub use __du_t3_compute_IfType::__CanCall as IfType__CanCall;
/// Local evaluation alias for `IfType`.
#[doc(hidden)]
pub use __du_t3_compute_IfType::__LocalEval as IfType__LocalEval;

/// Hidden compute module for `IfType`.
#[doc(hidden)]
pub mod __du_t3_compute_IfType {
    use super::super::elim::large;
    use super::*;

    /// Unevaluated application carrier.
    #[doc(hidden)]
    pub struct IfType<__Self, Then, Else>(PhantomData<fn() -> (__Self, Then, Else)>);

    /// Zero-generic term token identifying `IfType`.
    #[doc(hidden)]
    pub struct AsTerm;
    impl Dtt::Expr for AsTerm {
        type __DttExprKind = Dtt::ExprKind::Zfn;
    }
    impl<__Self, Then, Else> Dtt::Expr for IfType<__Self, Then, Else> {
        type __DttExprKind = Dtt::ExprKind::ZfnApp<AsTerm>;
    }

    /// Call judgement for `IfType`.
    pub trait __CanCall<__Self: Value, Then: Type, Else: Type>: Dtt::CanCompute {
        /// Evaluated canonical output type.
        type __Dtt_Out;
    }

    /// Local projection alias inside trait bounds.
    pub type __LocalEval<
        __E: __CanCall<__Self, Then, Else>,
        __Self: Value,
        Then: Type,
        Else: Type,
    > = <__E as __CanCall<__Self, Then, Else>>::__Dtt_Out;

    impl<__Self: Value, Then: Type, Else: Type> __CanCall<__Self, Then, Else> for Dtt::Evaluator {
        type __Dtt_Out = Eval<
            <<__Self as large::Elim>::Rec<_match_0::Matcher<Then, Else>> as large::LargeInfer<
                large::SortBump,
            >>::__DttUnwrap,
        >;
    }

    impl<__Self: Expr, Then: Type, Else: Type> HasEval for IfType<__Self, Then, Else>
    where
        Dtt::Evaluator: __CanCall<Eval<__Self>, Then, Else>,
    {
        type __NF = <Dtt::Evaluator as __CanCall<Eval<__Self>, Then, Else>>::__Dtt_Out;
    }

    impl<__Self: Expr, Then: Type, Else: Type> Type for IfType<__Self, Then, Else> where
        Dtt::Evaluator: __CanCall<Eval<__Self>, Then, Else>
    {
    }

    /// Large-elimination match module for `IfType`.
    #[doc(hidden)]
    pub mod _match_0 {
        use super::*;

        /// Exhaustive large match-arms record.
        #[doc(hidden)]
        pub struct Matcher<Then, Else>(PhantomData<fn() -> (Then, Else)>);
        impl<Then, Else> Dtt::Expr for Matcher<Then, Else> {
            type __DttExprKind = Dtt::ExprKind::Matcher<AsType, large::DefaultMotive>;
        }
        impl<Then: Type, Else: Type> large::Matcher for Matcher<Then, Else> {
            type Motive = large::DefaultMotive;
            type True = large::SortWrap<Then>;
            type False = large::SortWrap<Else>;
        }
    }
}
