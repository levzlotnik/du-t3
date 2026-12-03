//! `du_t3` — the single entry point for `du-t3`: the hand-written kernel (never
//! macro-emitted) plus the re-exported `program!` proc-macro.
//!
//! Rustc's trait solver is the entire type checker. This crate defines only
//! the four judgement traits (`Type`, `InferType`, `TypeCheck`, `AssertEq`),
//! the uniform `Unit` domain (carrying the exact expanded `zenum Unit { Tt }`
//! ABI so match-exhaustiveness witnesses need no special case), the self-hosted
//! `Dtt` meta-domain (`MetaKind`, `Meta`, `IsDtt`, `IsDttTerm`) for O(1)
//! cross-crate discovery in `du-t3-driver`, and the `prelude` re-export module
//! that emitted modules and downstream crates import.
//!
//! # Usage
//!
//! Add `du-t3` as the only dependency, open each file with
//! [`du_t3::setup!()`](macro@setup), and write programs with
//! [`du_t3::program!`](macro@program). Every emitted module carries its own
//! lint allowances, so no crate-level `#![allow(...)]` is needed:
//!
//! ```
//! du_t3::setup!();
//!
//! du_t3::program! {
//!     /// Peano natural numbers.
//!     zenum Nat {
//!         Zero,
//!         Succ<N: Nat::AsTrait>,
//!     }
//! }
//!
//! fn assert_defeq<L: AssertEq<R>, R>() {}
//!
//! fn main() {
//!     assert_defeq::<Nat::Succ<Nat::Zero>, Nat::Succ<Nat::Zero>>();
//! }
//! ```

#![allow(non_snake_case, type_alias_bounds)]

mod teeth;

/// The surface-syntax compiler, re-exported from `du-t3-macros` so users
/// depend on `du-t3` alone and invoke `du_t3::program! { ... }`.
pub use du_t3_macros::program;

/// Import the `du_t3` prelude with one line.
///
/// Expands to `use ::du_t3::prelude::*;` (spelled with `$crate`, so it also
/// works when the `du-t3` dependency is renamed in `Cargo.toml`, and inside
/// `du_t3` itself), bringing `Type`, `InferType`, `TypeCheck`, `AssertEq`,
/// `Unit`, `Void`, and `Dtt` into scope. `du_t3::...` paths (such as
/// `du_t3::program!`) already resolve through the extern prelude, so `setup!`
/// deliberately does not bind the name `du_t3` itself: it never conflicts
/// with an explicit `use du_t3;`, and it is safe to invoke more than once in
/// the same module.
///
/// # Examples
///
/// `du_t3::setup!();` alone makes the judgement traits available:
///
/// ```
/// du_t3::setup!();
///
/// fn check<T: Type, X: TypeCheck<T>>() {}
/// check::<Unit::AsType, Unit::Tt>();
/// ```
///
/// It composes with an explicit `use du_t3;` and with `du_t3::program!`:
///
/// ```
/// use du_t3;
/// du_t3::setup!();
///
/// du_t3::program! {
///     zenum Nat {
///         Zero,
///         Succ<N: Nat::AsTrait>,
///     }
/// }
///
/// fn assert_defeq<L: AssertEq<R>, R>() {}
///
/// fn main() {
///     assert_defeq::<Nat::Zero, Nat::Zero>();
/// }
/// ```
#[macro_export]
macro_rules! setup {
    () => {
        use $crate::prelude::*;
    };
}

/// The sort of types. Open: any crate may form types.
pub trait Type {}

/// The inference judgement: every term carries its type.
pub trait InferType {
    /// The type of `Self`.
    type Type: Type;
}

/// The checking judgement: `Self` checks against `T`.
pub trait TypeCheck<T: Type>: InferType<Type = T> {}

/// Every inferrable term checks against its inferred type.
impl<Term: InferType> TypeCheck<Term::Type> for Term {}

/// The definitional-equality assertion: `Self: AssertEq<Rhs>` holds iff
/// both sides normalize to the same type.
pub trait AssertEq<Rhs> {}

/// The reflexive witness — the only impl.
impl<T> AssertEq<T> for T {}

/// The unit domain: the motive of match-exhaustiveness witnesses, carried
/// through the full expanded `zenum Unit { Tt }` ABI so the kernel itself
/// exhibits the domain contract emitted by `program!`.
pub mod Unit {
    use super::*;

    /// The formation position: the seal, the gate, and the type former.
    pub mod formation {
        use super::*;

        /// The domain seal — `AsTrait` points are exactly the constructors.
        pub(super) mod seal {
            /// The seal trait: implemented only by this domain's constructors.
            pub trait Sealed {}
        }

        /// The pub+sealed gate: public to name, sealed to implement.
        pub trait Gate: seal::Sealed {}

        /// The unit type former.
        pub struct AsType;

        /// The unit type is a type.
        impl Type for AsType {}

        /// `Unit` registers as a `zenum` in the `Dtt` meta-domain.
        impl Dtt::Meta::Interface for AsType {
            type Kind = Dtt::MetaKind::Zenum;
        }

        /// `Unit` carries the uniform `IsDtt` marker for `Zenum`.
        impl Dtt::IsDtt<Dtt::MetaKind::Zenum> for AsType {}
    }

    pub use formation::AsType;

    /// The introduction position: the single constructor.
    pub mod intro {
        use super::formation::{seal, Gate};
        use super::*;

        /// The canonical inhabitant of the unit type.
        pub struct Tt;

        /// `Tt` is sealed.
        impl seal::Sealed for Tt {}

        /// `Tt` passes the gate.
        impl Gate for Tt {}

        /// `Tt` is a canonical `Zenum` term.
        impl Dtt::IsDttTerm<Dtt::MetaKind::Zenum> for Tt {}

        /// `Tt` infers the unit type.
        impl InferType for Tt {
            type Type = AsType;
        }
    }

    pub use intro::Tt;

    /// The elimination position: the motive, the matcher record with the
    /// inlined arm, and the eliminator.
    pub mod elim {
        use super::*;

        /// The motive family over unit points.
        pub trait Motive {
            /// The motive's value at a point.
            type At<P: HasElim>: Type;
        }

        /// The match arms record — exhaustive because the single arm rides
        /// directly on the matcher.
        pub trait Matcher {
            /// The matcher's motive.
            type Motive: Motive;

            /// The `Tt` arm.
            type Tt: TypeCheck<<Self::Motive as Motive>::At<Tt>>;
        }

        /// The eliminator: every unit point eliminates.
        pub trait HasElim: Sized {
            /// The eliminator's output, checked at the motive's value on
            /// `Self`.
            type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
        }
    }

    pub use elim::{HasElim, Matcher, Motive};

    /// The point judgement: gate, checking judgement, eliminator, and `Dtt`
    /// term marker together.
    pub trait AsTrait:
        formation::Gate + TypeCheck<AsType> + HasElim + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>
    {
    }

    /// The blanket witness of the point judgement.
    impl<
        Term: formation::Gate + TypeCheck<AsType> + HasElim + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>,
    > AsTrait for Term
    {
    }

    /// The conversion position: the eliminator on the constructor.
    pub mod conv {
        use super::*;

        /// `Tt` eliminates to its arm.
        impl HasElim for Tt {
            type Elim<M: Matcher> = M::Tt;
        }
    }
}

/// The empty domain: full expanded `zenum Void {}` ABI plus ex falso
/// quodlibet (`Void::Absurd<T, V>`). `intro` and `conv` are empty, `Matcher`
/// and `Exhaustive` carry zero constructor arms, and `AsTrait` is sealed with
/// zero inhabitants.
pub mod Void {
    use super::*;

    /// The formation position: the seal, the gate, and the type former.
    pub mod formation {
        use super::*;

        /// The domain seal — `AsTrait` points are exactly the constructors (none).
        pub(super) mod seal {
            /// The seal trait: implemented only by this domain's constructors (none).
            pub trait Sealed {}
        }

        /// The pub+sealed gate: public to name, sealed to implement.
        pub trait Gate: seal::Sealed {}

        /// The void type former.
        pub struct AsType;

        /// The void type is a type.
        impl Type for AsType {}

        /// `Void` registers as a `zenum` in the `Dtt` meta-domain.
        impl Dtt::Meta::Interface for AsType {
            type Kind = Dtt::MetaKind::Zenum;
        }

        /// `Void` carries the uniform `IsDtt` marker for `Zenum`.
        impl Dtt::IsDtt<Dtt::MetaKind::Zenum> for AsType {}
    }

    pub use formation::AsType;

    /// The introduction position: empty — `zenum Void {}` has no constructors.
    pub mod intro {}

    /// The elimination position: the motive, the zero-arm matcher, the
    /// eliminator, and the zero-arm exhaustiveness witness.
    pub mod elim {
        use super::*;

        /// The motive family over void points.
        pub trait Motive {
            /// The motive's value at a point.
            type At<P: HasElim>: Type;
        }

        /// The match arms record — zero constructor arms.
        pub trait Matcher {
            /// The matcher's motive.
            type Motive: Motive;
        }

        /// The eliminator: every void point eliminates.
        pub trait HasElim: Sized {
            /// The eliminator's output, checked at the motive's value on
            /// `Self`.
            type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
        }
    }

    pub use elim::{HasElim, Matcher, Motive};

    /// The point judgement: gate, checking judgement, eliminator, and `Dtt`
    /// term marker together.
    pub trait AsTrait:
        formation::Gate + TypeCheck<AsType> + HasElim + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>
    {
    }

    /// The blanket witness of the point judgement (uninhabited).
    impl<
        Term: formation::Gate + TypeCheck<AsType> + HasElim + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>,
    > AsTrait for Term
    {
    }

    /// The conversion position: empty — no constructors.
    pub mod conv {}

    /// The ex falso motive: any target type `T` at every void point.
    pub struct AbsurdMotive<T: Type>(::core::marker::PhantomData<fn() -> T>);

    /// `AbsurdMotive<T>` maps every void point to `T`.
    impl<T: Type> elim::Motive for AbsurdMotive<T> {
        type At<P: elim::HasElim> = T;
    }

    /// The ex falso matcher: pairs `AbsurdMotive<T>` into `Void::Matcher`.
    pub struct AbsurdMatcher<T: Type>(::core::marker::PhantomData<fn() -> T>);

    /// `AbsurdMatcher<T>` satisfies `Void::Matcher` vacuously (zero arms).
    impl<T: Type> elim::Matcher for AbsurdMatcher<T> {
        type Motive = AbsurdMotive<T>;
    }

    /// Ex falso quodlibet: eliminates any `V: Void::AsTrait` into a term
    /// satisfying `TypeCheck<T>` for any `T: Type`.
    pub type Absurd<T: Type, V: AsTrait> = <V as elim::HasElim>::Elim<AbsurdMatcher<T>>;
}

/// The self-hosted DTT meta-domain: hand-written `MetaKind` (`zenum`), `Meta`
/// (`zstruct`), and the `IsDtt` / `IsDttTerm` discovery marker traits.
///
/// `MetaKind` and `Meta` themselves deliberately do not implement `IsDtt` to
/// avoid circularity.
pub mod Dtt {
    use super::*;

    /// The kind of a DTT construct (`Zenum`, `Zstruct`, `DeclZfn`, `Zfn`),
    /// hand-written with the uniform `{formation, intro, elim, conv}` ABI.
    pub mod MetaKind {
        use super::*;

        /// The formation position: the seal, the gate, and the type former.
        pub mod formation {
            use super::*;

            /// The domain seal — `AsTrait` points are exactly the constructors.
            pub(super) mod seal {
                /// The seal trait: implemented only by `MetaKind`'s constructors.
                pub trait Sealed {}
            }

            /// The pub+sealed gate: public to name, sealed to implement.
            pub trait Gate: seal::Sealed {}

            /// The `MetaKind` type former.
            pub struct AsType;

            /// `MetaKind::AsType` is a type.
            impl Type for AsType {}
        }

        pub use formation::AsType;

        /// The introduction position: the four construct kinds.
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            /// Kind tag for `zenum` inductive domains.
            pub struct Zenum;
            impl seal::Sealed for Zenum {}
            impl Gate for Zenum {}
            impl InferType for Zenum {
                type Type = AsType;
            }

            /// Kind tag for `zstruct` record domains.
            pub struct Zstruct;
            impl seal::Sealed for Zstruct {}
            impl Gate for Zstruct {}
            impl InferType for Zstruct {
                type Type = AsType;
            }

            /// Kind tag for `decl zfn` function-signature domains.
            pub struct DeclZfn;
            impl seal::Sealed for DeclZfn {}
            impl Gate for DeclZfn {}
            impl InferType for DeclZfn {
                type Type = AsType;
            }

            /// Kind tag for `zfn` / `zfn as Sig` function definitions.
            pub struct Zfn;
            impl seal::Sealed for Zfn {}
            impl Gate for Zfn {}
            impl InferType for Zfn {
                type Type = AsType;
            }
        }

        pub use intro::{DeclZfn, Zenum, Zfn, Zstruct};

        /// The elimination position: the motive, the exhaustive matcher, and
        /// the eliminator.
        pub mod elim {
            use super::*;

            /// The motive family over `MetaKind` points.
            pub trait Motive {
                /// The motive's value at a point.
                type At<P: HasElim>: Type;
            }

            /// The exhaustive match-arms record for `MetaKind`.
            pub trait Matcher {
                /// The matcher's motive.
                type Motive: Motive;

                /// The `Zenum` arm.
                type Zenum: TypeCheck<<Self::Motive as Motive>::At<Zenum>>;
                /// The `Zstruct` arm.
                type Zstruct: TypeCheck<<Self::Motive as Motive>::At<Zstruct>>;
                /// The `DeclZfn` arm.
                type DeclZfn: TypeCheck<<Self::Motive as Motive>::At<DeclZfn>>;
                /// The `Zfn` arm.
                type Zfn: TypeCheck<<Self::Motive as Motive>::At<Zfn>>;
            }

            /// The eliminator: every `MetaKind` point eliminates.
            pub trait HasElim: Sized {
                /// The eliminator's output, checked at the motive's value on
                /// `Self`.
                type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
            }
        }

        pub use elim::{HasElim, Matcher, Motive};

        /// The point judgement: gate, checking judgement, and eliminator
        /// together.
        pub trait AsTrait: formation::Gate + TypeCheck<AsType> + HasElim {}

        /// The blanket witness of the point judgement.
        impl<Term: formation::Gate + TypeCheck<AsType> + HasElim> AsTrait for Term {}

        /// The conversion position: the eliminator on each constructor.
        pub mod conv {
            use super::*;

            /// `Zenum` eliminates to its arm.
            impl HasElim for Zenum {
                type Elim<M: Matcher> = M::Zenum;
            }

            /// `Zstruct` eliminates to its arm.
            impl HasElim for Zstruct {
                type Elim<M: Matcher> = M::Zstruct;
            }

            /// `DeclZfn` eliminates to its arm.
            impl HasElim for DeclZfn {
                type Elim<M: Matcher> = M::DeclZfn;
            }

            /// `Zfn` eliminates to its arm.
            impl HasElim for Zfn {
                type Elim<M: Matcher> = M::Zfn;
            }
        }
    }

    /// The `Dtt::Meta` record domain (`zstruct Meta { type Kind: MetaKind::AsTrait; }`),
    /// hand-written with the uniform `{formation, intro, elim, conv}` ABI.
    pub mod Meta {
        use super::*;

        /// The formation position: the seal, the gate, and the type former.
        pub mod formation {
            use super::*;

            /// The domain seal — `AsTrait` points are exactly the data carriers.
            pub(super) mod seal {
                /// The seal trait: implemented only by `Data<I>`.
                pub trait Sealed {}
            }

            /// The pub+sealed gate: public to name, sealed to implement.
            pub trait Gate: seal::Sealed {}

            /// The `Meta` type former.
            pub struct AsType;

            /// `Meta::AsType` is a type.
            impl Type for AsType {}
        }

        pub use formation::AsType;

        /// The introduction position: the record interface and the data carrier.
        pub mod intro {
            use super::formation::{seal, Gate};
            use super::*;

            /// The record interface: every DTT item exposes its `MetaKind`.
            pub trait Interface {
                /// The construct kind of this DTT item.
                type Kind: MetaKind::AsTrait;
            }

            /// The data carrier of a `Meta::Interface` witness.
            pub struct Data<I: Interface>(::core::marker::PhantomData<fn() -> (I,)>);

            /// The carrier is sealed.
            impl<I: Interface> seal::Sealed for Data<I> {}

            /// The carrier passes the gate.
            impl<I: Interface> Gate for Data<I> {}

            /// The carrier infers `Meta::AsType`.
            impl<I: Interface> InferType for Data<I> {
                type Type = AsType;
            }
        }

        pub use intro::{Data, Interface};

        /// The elimination position: the motive, the matcher record, and the
        /// eliminator.
        pub mod elim {
            use super::*;

            /// The motive family over `Meta` points.
            pub trait Motive {
                /// The motive's value at a point.
                type At<P: HasElim>: Type;
            }

            /// The match arms record: the single data arm at the interface
            /// witness.
            pub trait Matcher {
                /// The matcher's motive.
                type Motive: Motive;

                /// The data arm.
                type Data<I: Interface>: TypeCheck<<Self::Motive as Motive>::At<Data<I>>>;
            }

            /// The eliminator: every `Meta` point eliminates.
            pub trait HasElim: Sized {
                /// The eliminator's output, checked at the motive's value on
                /// `Self`.
                type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
            }
        }

        pub use elim::{HasElim, Matcher, Motive};

        /// The point judgement: gate, checking judgement, eliminator, and the
        /// `Kind` item together.
        pub trait AsTrait: formation::Gate + TypeCheck<AsType> + HasElim {
            /// The construct kind of this metadata record.
            type Kind: MetaKind::AsTrait;
        }

        /// The carrier is the point, and `Kind` projects through `I`.
        impl<I: Interface> AsTrait for Data<I> {
            type Kind = I::Kind;
        }

        /// The conversion position: the eliminator on the carrier.
        pub mod conv {
            use super::*;

            /// The carrier eliminates to its arm at the interface witness.
            impl<I: Interface> HasElim for Data<I> {
                type Elim<M: Matcher> = M::Data<I>;
            }
        }

        /// The `Kind` projection.
        pub type Kind<D: AsTrait> = <D as AsTrait>::Kind;
    }

    /// Uniform discovery marker trait implemented by every DTT construct:
    /// - `zenum Dom`      → `impl<...> IsDtt<MetaKind::Zenum>   for Dom::AsType<...>`
    /// - `zstruct Dom`    → `impl<...> IsDtt<MetaKind::Zstruct> for Dom::AsType<...>`
    /// - `decl zfn Sig`   → `impl<...> IsDtt<MetaKind::DeclZfn> for Sig::AsType<...>`
    /// - `zfn F`          → `impl      IsDtt<MetaKind::Zfn>     for F::Body`
    /// - `zfn as Sig F`   → `impl      IsDtt<MetaKind::Zfn>     for F::Body`
    pub trait IsDtt<Kind: MetaKind::AsTrait>: Meta::Interface<Kind = Kind> {}

    /// Uniform term marker supertrait carried by every `{Dom}::AsTrait<...>`
    /// and implemented on every canonical introduction (`Ctor` / `Data` /
    /// `Lambda`), distinguishing DTT domain terms from ordinary Rust types.
    pub trait IsDttTerm<Kind: MetaKind::AsTrait> {}
}

/// The kernel prelude: the single import every emitted module and user crate
/// relies on, so emitted bounds spell the judgement names bare and match
/// witnesses reach `Unit`, `Void`, and `Dtt`.
pub mod prelude {
    pub use crate::{AssertEq, Dtt, InferType, Type, TypeCheck, Unit, Void};
}
