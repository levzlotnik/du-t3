//! Surface-sugar corpus: inferred matches, composable compute blocks, inline
//! struct literals, unbounded / Rust-trait-bounded parameters, and explicit
//! `where` clauses (non-Pi).

du_t3::setup!();
use crate::*;

du_t3::program! {
    use crate::{Add, Double, Inc, InvertConfigMode, IsDoubleZero, VecAppend} is zfn;

    /// Triple a natural number, matching `N` without restating its type.
    zfn Triple<N: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: Nat::Value> => Succ<Succ<Succ<Triple<K>>>>,
        }
    }

    /// Nested inferred matches on a polymorphic list of naturals.
    zfn PairUp<L: List::Value<Nat::AsType>>: List::Value<Nat::AsType> {
        use List::intro::*;
        match L {
            Nil<Nat::AsType> => Cons<Nat::AsType, Nat::Zero, Nil<Nat::AsType>>,
            Cons<Nat::AsType, Head: Nat::Value, Tail: List::Value<Nat::AsType>> => match Tail {
                Nil<Nat::AsType> => Cons<Nat::AsType, Nat::Succ<Head>, Nil<Nat::AsType>>,
                Cons<Nat::AsType, H2: Nat::Value, T2: List::Value<Nat::AsType>> =>
                    match Add<Head, H2> as Nat::Value {
                        Nat::Zero => Cons<Nat::AsType, Nat::Zero, PairUp<T2>>,
                        Nat::Succ<S: Nat::Value> => Cons<Nat::AsType, Nat::Succ<S>, PairUp<T2>>,
                    },
            },
        }
    }

    /// `{ let ...; match ... }`: the tail `match` infers its scrutinee type
    /// from the `let`-bound variable `M`.
    zfn BlockMatch<N: Nat::Value>: Mode::Value {
        {
            let M: Mode::Value = IsDoubleZero<N>;
            match M {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }

    /// `{ let ...; Dom::Value { ... } }`: a struct literal as the block tail
    /// reads the `let`-bound `Tag`.
    zfn BlockLit<M: Mode::Value>: Config::Value {
        {
            let Tag: Mode::Value = M;
            Config::Value {
                type Tag = Tag;
                const MAX_RETRIES: usize = 7;
                fn label() -> &'static str { "block" }
            }
        }
    }

    /// Nested compute blocks: `{ let Sum = ..; { let Twice = ..; expr } }`.
    zfn NestedBlocks<A: Nat::Value, B: Nat::Value>: Nat::Value {
        {
            let Sum: Nat::Value = Add<A, B>;
            {
                let Twice: Nat::Value = Double<Sum>;
                Nat::Succ<Twice>
            }
        }
    }

    /// A list whose `Full` constructor carries a `Config` term.
    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: OfType<T>>,
    }

    /// A record holding a boxed term.
    zstruct Holder<T: Type> {
        type Item: Boxed::Value<T>;
    }

    /// Inline struct literal inside a constructor argument.
    zfn MakeFull<U: Unit::Value>: Boxed::Value<Config::AsType> {
        Boxed::Full<Config::AsType, Config::Value {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 2;
            fn label() -> &'static str { "inline" }
        }>
    }

    /// Inline struct literal as a call argument.
    zfn Retag<U: Unit::Value>: Mode::Value {
        InvertConfigMode<Config::Value {
            type Tag = Mode::Fast;
            const MAX_RETRIES: usize = 0;
            fn label() -> &'static str { "arg" }
        }>
    }

    /// Inline struct literal in a `let` right-hand side, projected by the
    /// tail `match`.
    zfn LetLit<M: Mode::Value>: Mode::Value {
        {
            let C: Config::Value = Config::Value {
                type Tag = M;
                const MAX_RETRIES: usize = 1;
                fn label() -> &'static str { "let" }
            };
            match Config::Tag<C> as Mode::Value {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }

    /// Inline struct literal nested inside a struct literal field.
    zfn NestedLit<M: Mode::Value>: Holder::Value<Config::AsType> {
        Holder::Value<Config::AsType> {
            type Item = Boxed::Full<Config::AsType, Config::Value {
                type Tag = M;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "nested" }
            }>;
        }
    }

    /// Inline struct literal as an expression scrutinee.
    zfn ScrutLit<U: Unit::Value>: Mode::Value {
        use Mode::intro::*;
        match Config::Tag<Config::Value {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 4;
            fn label() -> &'static str { "scrut" }
        }> as Mode::Value {
            Fast => Safe,
            Safe => Fast,
        }
    }

    /// Recovers the boxed `Config` term (a default one for `Empty`).
    zfn Unbox<B: Boxed::Value<Config::AsType>>: Config::Value {
        use Boxed::intro::*;
        match B {
            Empty<Config::AsType> => Config::Value {
                type Tag = Mode::Fast;
                const MAX_RETRIES: usize = 9;
                fn label() -> &'static str { "empty" }
            },
            Full<Config::AsType, C: Config::Value> => C,
        }
    }

    /// Projects the item of a `Holder`.
    zfn HolderItem<H: Holder::Value<Config::AsType>>: Boxed::Value<Config::AsType> {
        Holder::Item<Config::AsType, H>
    }

    /// Unbounded uniform parameter.
    zenum Wrap<T> {
        Pure<T>,
        Wrapped<T, X: core::fmt::Debug>,
    }

    /// Rust-trait-bounded uniform parameter, also used as a constructor coordinate.
    zenum Ring<K: core::fmt::Debug> {
        RingNil<K>,
        RingCons<K, Head: core::fmt::Debug, Tail: Ring::Value<K>>,
    }

    /// A record with one unbounded and one Rust-trait-bounded parameter.
    zstruct WrapHolder<T, E: core::fmt::Debug> {
        type Item: core::fmt::Debug;
        const WIDTH: usize;
        fn pass_through(x: T, e: E) -> (T, E);
    }

    /// Identity on `Wrap<T>` with an inferred scrutinee type.
    zfn ReWrap<T, W: Wrap::Value<T>>: Wrap::Value<T> {
        use Wrap::intro::*;
        match W {
            Pure<T> => Pure<T>,
            Wrapped<T, X: core::fmt::Debug> => Wrapped<T, X>,
        }
    }

    /// Identity on `Ring<K>`.
    zfn RingId<K: core::fmt::Debug, R: Ring::Value<K>>: Ring::Value<K> {
        use Ring::intro::*;
        match R {
            RingNil<K> => RingNil<K>,
            RingCons<K, Head: core::fmt::Debug, Tail: Ring::Value<K>> => RingCons<K, Head, Tail>,
        }
    }

    /// Builds a `WrapHolder` through a struct literal with runtime items.
    zfn MakeWrapHolder<T, E: core::fmt::Debug>: WrapHolder::Value<T, E> {
        WrapHolder::Value<T, E> {
            type Item = bool;
            const WIDTH: usize = 4;
            fn pass_through(x: T, e: E) -> (T, E) {
                (x, e)
            }
        }
    }

    /// `where` with a definitional-equality precondition.
    zfn AddZeroId<N: Nat::Value>: Nat::Value
    where
        Add<N, Nat::Zero>: IsDefEq<N>,
    {
        N
    }

    /// The `:=` form of the same precondition (generic `zfn`-application
    /// subject).
    zfn AddZeroIdDefeq<N: Nat::Value>: Nat::Value
    where
        Add<N, Nat::Zero> := N
    {
        N
    }

    /// A precondition that is false at every concrete call site.
    zfn AddOneId<N: Nat::Value>: Nat::Value
    where
        Add<N, Nat::Succ<Nat::Zero>>: IsDefEq<N>,
    {
        N
    }

    /// `where` with a Rust trait bound.
    zfn Cloned<N: Nat::Value>: Nat::Value
    where
        u8: Clone,
    {
        Double<N>
    }

    /// `where` riding every clause of a `match`, with recursive self-calls
    /// re-establishing the predicate.
    zfn SumTo<N: Nat::Value>: Nat::Value
    where
        u8: Clone,
    {
        use Nat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: Nat::Value> => Add<Succ<K>, SumTo<K>>,
        }
    }

    /// `zstruct` with a `where` clause.
    zstruct Refined<T> where T: Clone {
        type Item: core::fmt::Debug;
        const CAP: usize;
    }

    /// Builds a `Refined<T>` record.
    zfn MakeRefined<T: Clone>: Refined::Value<T> {
        Refined::Value<T> {
            type Item = bool;
            const CAP: usize = 4;
        }
    }

    /// `zstruct` whose `where` clause constrains a DTT parameter.
    zstruct Refinement<M: Mode::Value> where M: IsDefEq<Mode::Safe> {
        type Note: Nat::Value;
    }

    /// Builds a `Refinement` at `Mode::Safe`.
    zfn MakeRefinement<U: Unit::Value>: Refinement::Value<Mode::Safe> {
        Refinement::Value<Mode::Safe> {
            type Note = Nat::Zero;
        }
    }

    /// An ATB-indexed GADT whose `Tag` index is declared **unbounded**.
    zenum TagBox<T: Type>: <Tag> -> Type {
        Tagged<T, L: Type> => TagBox::Value<T, Tag = L>,
    }

    /// Identity on a `TagBox` at an abstract tag.
    zfn TagBoxId<T: Type, B: TagBox::Value<T>>: TagBox::Value<T, Tag = B::Tag> {
        use TagBox::intro::*;
        match B as TagBox::Value<T, Tag = B::Tag> {
            Tagged<T, X: Type> => Tagged<T, X>,
        }
    }

    /// Nested compute blocks capturing an unbounded parameter `U` and a
    /// Rust-trait-bounded parameter `K: core::fmt::Debug`.
    zfn BlockUnbounded<U, K: core::fmt::Debug, R: Ring::Value<K>>: Wrap::Value<U> {
        {
            let Same: Ring::Value<K> = R;
            let Boxed: Wrap::Value<U> = Wrap::Pure<U>;
            {
                let Kept: Ring::Value<K> = Same;
                Boxed
            }
        }
    }

    /// `zstruct` whose `where` clause names a `zfn` call.
    zstruct Doubled<N: Nat::Value> where N: IsDefEq<Double<Nat::Zero>> {
        type Note: Nat::Value;
    }

    /// Builds a `Doubled` record at `Nat::Zero`.
    zfn MakeDoubled<U: Unit::Value>: Doubled::Value<Nat::Zero> {
        Doubled::Value<Nat::Zero> {
            type Note = Nat::Zero;
        }
    }

    /// A `Config` whose runtime `fn` uses Rust's own `Self` (the carrier).
    zfn SelfLabel<U: Unit::Value>: Config::Value {
        Config::Value {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 1;
            fn label() -> &'static str {
                let _carrier_is_sized: bool = core::mem::size_of::<Self>() == 0;
                "self"
            }
        }
    }

    /// Top-level `let` bindings directly inside a standalone `zfn`.
    zfn TopLetExpr<A: Nat::Value, B: Nat::Value>: Nat::Value {
        let Sum: Nat::Value = Add<A, B>;
        let Doubled: Nat::Value = Double<Sum>;
        Nat::Succ<Doubled>
    }

    /// Leading `use` followed by top-level `let` followed by `match`.
    zfn TopLetUseMatch<N: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        let PlusOne: Nat::Value = Succ<N>;
        match PlusOne {
            Zero => Zero,
            Succ<P: Nat::Value> => {
                let Twice: Nat::Value = Double<P>;
                Succ<Twice>
            },
        }
    }

    /// Domain testing top-level `let` inside an associated `impl Dom { zfn ... }`.
    zenum Counter {
        Tick<N: Nat::Value>,
    }

    impl zenum Counter {
        /// Project the inner count of `Counter`.
        zfn Get<Self>: Nat::Value {
            use Counter::intro::*;
            match Self {
                Tick<N: Nat::Value> => N,
            }
        }

        /// Associated `zfn` using `Self` inside top-level `let` bindings.
        zfn AdvanceTwice<Self>: Nat::Value {
            let Cur: Nat::Value = Counter::Get<Self>;
            let Next: Nat::Value = Nat::Succ<Cur>;
            Nat::Succ<Next>
        }

        /// Associated `zfn` with leading `use`, top-level `let`, and `match`.
        zfn DoubleIfNonZero<Self>: Nat::Value {
            use Nat::intro::*;
            let Val: Nat::Value = Counter::Get<Self>;
            match Val {
                Zero => Zero,
                Succ<P: Nat::Value> => {
                    let Step: Nat::Value = Succ<P>;
                    Double<Step>
                },
            }
        }
    }
}
