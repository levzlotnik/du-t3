//! Definitional-equality (`:=`), directional-evaluation (`Eval<L> = R`), and
//! regular Rust `fn`/`impl` rewriting smoke tests inside `du_t3::program!`.
//!
//! Neither `:=` nor `Eval<L> = R` nor `zfn`-call `::Value` bounds mention
//! `IsDefEq`, `HasEval`, `__NF`, `Expr`, `Dtt::Evaluator`, or `__CanCall` at
//! the surface; the macro lowers them to the ABI obligations checked by rustc.

du_t3::setup!();
use crate::common::*;
use du_t3::std::TVec;
use du_t3_corpus::Vec as CorpusVec;
use du_t3_corpus::*;

du_t3::program! {
    /// Index-argument `:=` on both the parameter and the return: the `N` index
    /// of the `Fin` value is tied to `Two` by definitional equality.
    zfn FinAtTwo<I: Fin::Value<N := Two>>: Fin::Value<N := Two> {
        I
    }

    /// A `zstruct` whose `Value`-bounded positional parameter is refined with
    /// `:=` on the LHS (auto-flipped to `IsDefEq` without `E0284`).
    zstruct SafeOnly<M: Mode::Value>
    where
        M := Mode::Safe,
    {
        type Tag: Nat::Value;
    }

    /// Runtime tag record for UFCS `<ZfnApp as Dom::Value>::TAG` lowering.
    zstruct TagBox {
        const TAG: usize;
    }

    /// Returns a `TagBox` carrying `42`.
    zfn FortyTwo<X: Nat::Value>: TagBox::Value {
        TagBox::Value {
            const TAG: usize = 42;
        }
    }
}

#[test]
/// `FinAtTwo` returns its argument, so each application is defeq to it.
fn defeq_syntax_lowers() {
    assert_defeq::<FinAtTwo<Fin::FZero<One>>, Fin::FZero<One>>();
    assert_defeq::<FinAtTwo<Fin::FSucc<Fin::FZero<Zero>>>, Fin::FSucc<Fin::FZero<Zero>>>();
}

du_t3::program! {
    use zfn du_t3::std::TVec::Append;
    use zfn FortyTwo as _;
    use zfn Nat::Add as _;

    /// A cross-crate `match` scrutinee whose index binding carries both an
    /// explicit `: Nat::Value` bound and the `:=` marker.
    zfn DefeqScrutHead<
        T: Type,
        K: Nat::Value,
        V: CorpusVec::Value<T, N: Nat::Value := Nat::Succ<K>>,
    >: OfType<T> {
        use CorpusVec::intro::*;
        match V as CorpusVec::Value<T, N: Nat::Value := Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: CorpusVec::Value<T, N = K>> => Head,
        }
    }

    /// A rank wrapper whose first domain parameter is `Value`-colored, so a
    /// `zfn` below can reference it bare as a positional argument.
    zenum Rank2<R: Nat::Value> {
        /// A wrapper of rank `R` holding one natural.
        RWrap<R, H: Nat::Value>,
    }

    /// A `zfn` whose first parameter carries the plain Rust bound `Clone`.
    zfn KeepClone<T: Clone, B: Bool::Value>: Bool::Value {
        B
    }

    /// Dependent positional parameter `R` returned directly.
    zfn RankDep<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        R
    }

    /// Direct body returning a constructor containing dependent parameter `R`.
    zfn RankSucc<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        Nat::Succ<R>
    }

    /// Small match arm returning a captured dependent parameter `R` bare.
    zfn RankMatch<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        use Rank2::intro::*;
        match V {
            RWrap<R, _H: Nat::Value> => R,
        }
    }

    /// Small match arm returning a constructor containing captured `R`.
    zfn RankMatchSucc<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        use Rank2::intro::*;
        match V {
            RWrap<R, _H: Nat::Value> => Nat::Succ<R>,
        }
    }

    /// Compute-block `let` binding and tail returning captured `R`.
    zfn RankBlockLet<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        let X: Nat::Value = R;
        X
    }

    /// Compute-block tail returning captured `R` bare.
    zfn RankBlockTail<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        let _Y: Nat::Value = Nat::Zero;
        R
    }

    /// Compute-block calling a `zfn` on captured `R`.
    zfn RankBlockCall<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        let S: Nat::Value = Nat::Add<R, Nat::Succ<Nat::Zero>>;
        S
    }

    /// Match arm calling a `zfn` on both captured `R` and constructor field `H`.
    zfn RankMatchCall<R: Nat::Value, V: Rank2::Value<R>>: Nat::Value {
        use Rank2::intro::*;
        match V {
            RWrap<R, H: Nat::Value> => Nat::Add<R, H>,
        }
    }

    /// Regular Rust `pub fn` inside `program!` exercising polymorphic `T: Type`,
    /// plain-Rust `C: Clone`, dependent positional `R`, `Value`-param `R := Expr`
    /// auto-flipping, `zfn`-call `::Value` → `::Expr` + `__CanCall` synthesis,
    /// and `<ZfnApp as Dom::Value>::ITEM` UFCS lowering.
    pub fn bridging_probes<
        T: Type,
        C: Clone,
        A,
        B,
        R: Nat::Value,
        V2,
        B2: Bool::Value,
        K: Nat::Value,
        CV,
    >() -> usize
    where
        A: TVec::Value<T>,
        B: TVec::Value<T>,
        R := Nat::Add<One, One>,
        TVec::Append<T, A, B>: TVec::Value<T>,
        KeepClone<C, B2>: Bool::Value,
        V2: Rank2::Value<R>,
        RankDep<R, V2>: Nat::Value,
        CV: CorpusVec::Value<T, N := Nat::Succ<K>>,
        DefeqScrutHead<T, K, CV>: OfType<T>,
        FortyTwo<R>: TagBox::Value,
    {
        <FortyTwo<R> as TagBox::Value>::TAG
    }
}

/// A plain Rust fixed-length array wrapper for the const-generic `impl`
/// regression test.
pub struct FixedArr<const N: usize>(pub [u8; N]);

/// A local unsafe trait for the `unsafe impl` regression test.
pub unsafe trait ArrLens {
    /// The wrapped array's length.
    fn len(&self) -> usize;
}

du_t3::program! {
    use zfn KeepClone as _;

    /// Regular Rust `impl` with a `const` generic and a `:=` `where` predicate.
    impl<const N: usize> FixedArr<N>
    where
        Nat::Add<Nat::Zero, Nat::Zero> := Nat::Zero,
    {
        /// The array's length.
        pub fn len(&self) -> usize {
            N
        }

        /// First sibling method binds `X` as a DTT `Bool::Value`.
        pub fn sibling_dtt<X: Bool::Value>(&self) {}

        /// Second sibling method reuses the same type parameter name `X` with
        /// a plain Rust `Clone` bound; `sibling_dtt`'s bound must not leak.
        pub fn sibling_plain<X: Clone, B: Bool::Value>(&self)
        where
            KeepClone<X, B>: Bool::Value,
        {
        }
    }

    /// An `unsafe impl` passes through with its `unsafe` keyword preserved.
    unsafe impl ArrLens for FixedArr<4> {
        /// Length four.
        fn len(&self) -> usize {
            4
        }
    }
}

#[test]
/// The `:=`-scrutinee `zfn` evaluates to the vector's head.
fn defeq_scrutinee_head() {
    assert_defeq::<DefeqScrutHead<Nat::AsType, One, Vec12>, One>();
}

#[test]
/// The const-generic `impl` and `unsafe impl` both lower, type-check, and run.
fn const_generic_and_unsafe_impls() {
    let a = FixedArr::<3>([1, 2, 3]);
    assert_eq!(a.len(), 3);
    a.sibling_dtt::<Bool::Tt>();
    a.sibling_plain::<bool, Bool::Tt>();
    let b = FixedArr::<4>([7; 4]);
    assert_eq!(ArrLens::len(&b), 4);
}

#[test]
/// Concrete instantiation forcing every synthesized obligation, `:=` auto-flip,
/// UFCS `::Value` → `::Expr` lowering, and dependent positional parameter call.
fn bridging_probes_forced() {
    type AVec = TVec::lit![Nat::AsType; One];
    type BVec = TVec::lit![Nat::AsType; Two];
    let tag = bridging_probes::<
        Nat::AsType,
        bool,
        AVec,
        BVec,
        Two,
        Rank2::RWrap<Two, One>,
        Bool::Tt,
        One,
        Vec12,
    >();
    assert_eq!(tag, 42);
    assert_defeq::<
        TVec::Append<Nat::AsType, AVec, BVec>,
        TVec::lit![Nat::AsType; One, Two],
    >();
    assert_defeq::<KeepClone<bool, Bool::Tt>, Bool::Tt>();
    type UnevalTwo = Nat::Add<One, One>;
    assert_defeq::<RankDep<UnevalTwo, Rank2::RWrap<Two, Zero>>, Two>();
    assert_defeq::<RankSucc<UnevalTwo, Rank2::RWrap<Two, Zero>>, Three>();
    assert_defeq::<RankMatch<UnevalTwo, Rank2::RWrap<Two, Zero>>, Two>();
    assert_defeq::<RankMatchSucc<UnevalTwo, Rank2::RWrap<Two, Zero>>, Three>();
    assert_defeq::<RankBlockLet<UnevalTwo, Rank2::RWrap<Two, Zero>>, Two>();
    assert_defeq::<RankBlockTail<UnevalTwo, Rank2::RWrap<Two, Zero>>, Two>();
    assert_defeq::<RankBlockCall<UnevalTwo, Rank2::RWrap<Two, Zero>>, Three>();
    assert_defeq::<RankMatchCall<UnevalTwo, Rank2::RWrap<Two, One>>, Three>();
}
