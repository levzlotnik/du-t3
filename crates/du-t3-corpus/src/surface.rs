//! Surface-sugar corpus: inferred matches, composable compute blocks, inline
//! struct literals, unbounded / Rust-trait-bounded parameters, and explicit
//! `where` clauses.

du_t3::setup!();
use crate::*;

du_t3::program! {
    /// Triple a natural number, matching `N` without restating its type.
    zfn Triple<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Succ<Succ<Succ<Triple::Call<K>>>>,
        }
    }

    /// Nested inferred matches on a polymorphic list of naturals: pairs up
    /// adjacent elements (dropping a dangling head).
    zfn PairUp<L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L {
            Nil<Nat::AsType> => Cons<Nat::AsType, Nat::Zero, Nil<Nat::AsType>>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> => match Tail {
                Nil<Nat::AsType> => Cons<Nat::AsType, Nat::Succ<Head>, Nil<Nat::AsType>>,
                Cons<Nat::AsType, H2: Nat::AsTrait, T2: List::AsTrait<Nat::AsType>> =>
                    Cons<Nat::AsType, Add::Call<Head, H2>, PairUp::Call<T2>>,
            },
        }
    }

    /// `{ let ...; match ... }`: the tail `match` infers its scrutinee type
    /// from the `let`-bound variable `M`.
    zfn BlockMatch<N: Nat::AsTrait>: Mode::AsTrait {
        {
            let M: Mode::AsTrait = IsDoubleZero::Call<N>;
            match M {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }

    /// `{ let ...; Dom::AsTrait { ... } }`: a struct literal as the block tail
    /// reads the `let`-bound `Tag`.
    zfn BlockLit<M: Mode::AsTrait>: Config::AsTrait {
        {
            let Tag: Mode::AsTrait = M;
            Config::AsTrait {
                type Tag = Tag;
                const MAX_RETRIES: usize = 7;
                fn label() -> &'static str { "block" }
            }
        }
    }

    /// Nested compute blocks: `{ let Sum = ..; { let Twice = ..; expr } }`.
    zfn NestedBlocks<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        {
            let Sum: Nat::AsTrait = Add::Call<A, B>;
            {
                let Twice: Nat::AsTrait = Double::Call<Sum>;
                Nat::Succ<Twice>
            }
        }
    }

    /// A list whose `Full` constructor carries a `Config` term.
    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: TypeCheck<T>>,
    }

    /// A record holding a boxed term.
    zstruct Holder<T: Type> {
        type Item: Boxed::AsTrait<T>;
    }

    /// Inline struct literal inside a constructor argument.
    zfn MakeFull<U: Unit::AsTrait>: Boxed::AsTrait<Config::AsType> {
        Boxed::Full<Config::AsType, Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 2;
            fn label() -> &'static str { "inline" }
        }>
    }

    /// Inline struct literal as a call argument.
    zfn Retag<U: Unit::AsTrait>: Mode::AsTrait {
        InvertConfigMode::Call<Config::AsTrait {
            type Tag = Mode::Fast;
            const MAX_RETRIES: usize = 0;
            fn label() -> &'static str { "arg" }
        }>
    }

    /// Inline struct literal in a `let` right-hand side, projected by the
    /// tail `match`.
    zfn LetLit<M: Mode::AsTrait>: Mode::AsTrait {
        {
            let C: Config::AsTrait = Config::AsTrait {
                type Tag = M;
                const MAX_RETRIES: usize = 1;
                fn label() -> &'static str { "let" }
            };
            match Config::Tag<C> as Mode::AsTrait {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }

    /// Inline struct literal nested inside a struct literal field.
    zfn NestedLit<M: Mode::AsTrait>: Holder::AsTrait<Config::AsType> {
        Holder::AsTrait<Config::AsType> {
            type Item = Boxed::Full<Config::AsType, Config::AsTrait {
                type Tag = M;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "nested" }
            }>;
        }
    }

    /// Inline struct literal as an expression scrutinee.
    zfn ScrutLit<U: Unit::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        match Config::Tag<Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 4;
            fn label() -> &'static str { "scrut" }
        }> as Mode::AsTrait {
            Fast => Safe,
            Safe => Fast,
        }
    }

    /// Recovers the boxed `Config` term (a default one for `Empty`).
    zfn Unbox<B: Boxed::AsTrait<Config::AsType>>: Config::AsTrait {
        use Boxed::intro::*;
        match B {
            Empty<Config::AsType> => Config::AsTrait {
                type Tag = Mode::Fast;
                const MAX_RETRIES: usize = 9;
                fn label() -> &'static str { "empty" }
            },
            Full<Config::AsType, C: Config::AsTrait> => C,
        }
    }

    /// Projects the item of a `Holder`.
    zfn HolderItem<H: Holder::AsTrait<Config::AsType>>: Boxed::AsTrait<Config::AsType> {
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
        RingCons<K, Head: core::fmt::Debug, Tail: Ring::AsTrait<K>>,
    }

    /// A record with one unbounded and one Rust-trait-bounded parameter.
    zstruct WrapHolder<T, E: core::fmt::Debug> {
        type Item: core::fmt::Debug;
        const WIDTH: usize;
        fn pass_through(x: T, e: E) -> (T, E);
    }

    /// Identity on `Wrap<T>` with an inferred scrutinee type.
    zfn ReWrap<T, W: Wrap::AsTrait<T>>: Wrap::AsTrait<T> {
        use Wrap::intro::*;
        match W {
            Pure<T> => Pure<T>,
            Wrapped<T, X: core::fmt::Debug> => Wrapped<T, X>,
        }
    }

    /// `decl zfn` with a Rust-trait-bounded (non-`Type`) parameter.
    decl zfn RingOp<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K>;

    /// Identity on `Ring<K>` attached to `RingOp`.
    zfn RingId<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K> {
        use Ring::intro::*;
        match R {
            RingNil<K> => RingNil<K>,
            RingCons<K, Head: core::fmt::Debug, Tail: Ring::AsTrait<K>> => RingCons<K, Head, Tail>,
        }
    }
    impl<K: core::fmt::Debug, R: Ring::AsTrait<K>> RingId<K, R> as RingOp(K, R);

    /// Higher-order application of `RingOp`.
    zfn UseRingOp<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K> {
        RingOp::Call<RingOp::Lambda<RingId::AsTerm>, K, R>
    }

    /// Builds a `WrapHolder` through a struct literal with runtime items.
    zfn MakeWrapHolder<T, E: core::fmt::Debug>: WrapHolder::AsTrait<T, E> {
        WrapHolder::AsTrait<T, E> {
            type Item = bool;
            const WIDTH: usize = 4;
            fn pass_through(x: T, e: E) -> (T, E) {
                (x, e)
            }
        }
    }

    /// `where` with a definitional-equality precondition.
    zfn AddZeroId<N: Nat::AsTrait>: Nat::AsTrait
    where
        Add::Call<N, Nat::Zero>: IsDefEq<N>,
    {
        N
    }

    /// A precondition that is false at every concrete call site.
    zfn AddOneId<N: Nat::AsTrait>: Nat::AsTrait
    where
        Add::Call<N, Nat::Succ<Nat::Zero>>: IsDefEq<N>,
    {
        N
    }

    /// `where` with a Rust trait bound, attached to `NatOp`.
    zfn Cloned<N: Nat::AsTrait>: Nat::AsTrait
    where
        u8: Clone,
    {
        Double::Call<N>
    }
    impl<N: Nat::AsTrait> Cloned<N> as NatOp(N)
    where
        u8: Clone;

    /// `where` riding every clause of a `match`, with recursive self-calls
    /// re-establishing the predicate.
    zfn SumTo<N: Nat::AsTrait>: Nat::AsTrait
    where
        u8: Clone,
    {
        use Nat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Add::Call<Succ<K>, SumTo::Call<K>>,
        }
    }

    /// `decl zfn` with a `where` precondition.
    decl zfn MkCloned<T>: Config::AsTrait
    where
        T: Clone,
    ;

    /// Implements `MkCloned` via ad-hoc attachment.
    zfn MkClonedImpl<T: Clone>: Config::AsTrait {
        Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 1;
            fn label() -> &'static str { "cloned" }
        }
    }
    impl<T> MkClonedImpl<T> as MkCloned(T)
    where
        T: Clone;

    /// Higher-order application under the signature's `where` clause.
    zfn UseMkCloned<T: Clone>: Config::AsTrait {
        MkCloned::Call<MkCloned::Lambda<MkClonedImpl::AsTerm>, T>
    }

    /// `zstruct` with a `where` clause.
    zstruct Refined<T> where T: Clone {
        type Item: core::fmt::Debug;
        const CAP: usize;
    }

    /// Builds a `Refined<T>` record.
    zfn MakeRefined<T: Clone>: Refined::AsTrait<T> {
        Refined::AsTrait<T> {
            type Item = bool;
            const CAP: usize = 4;
        }
    }

    /// `zstruct` whose `where` clause constrains a DTT parameter.
    zstruct Refinement<M: Mode::AsTrait> where M: IsDefEq<Mode::Safe> {
        type Note: Nat::AsTrait;
    }

    /// Builds a `Refinement` at `Mode::Safe`.
    zfn MakeRefinement<U: Unit::AsTrait>: Refinement::AsTrait<Mode::Safe> {
        Refinement::AsTrait<Mode::Safe> {
            type Note = Nat::Zero;
        }
    }

    /// An ATB-indexed GADT whose `Tag` index is declared **unbounded**: its
    /// index associated types on `Motive` / `HasElim` carry no bound, and a
    /// `match` binds it without a bound too (`Tag = B::Tag`).
    zenum TagBox<T: Type>: <Tag> -> Type {
        Tagged<T, L: Type> => TagBox::AsTrait<T, Tag = L>,
    }

    /// Identity on a `TagBox` at an abstract tag, binding the unbounded index
    /// explicitly through the scrutinee's own projection.
    zfn TagBoxId<T: Type, B: TagBox::AsTrait<T>>: TagBox::AsTrait<T, Tag = B::Tag> {
        use TagBox::intro::*;
        match B as TagBox::AsTrait<T, Tag = B::Tag> {
            Tagged<T, X: Type> => Tagged<T, X>,
        }
    }

    /// Nested compute blocks capturing an unbounded parameter `U` and a
    /// Rust-trait-bounded parameter `K: core::fmt::Debug`, each mentioned
    /// inside another capture's bound.
    zfn BlockUnbounded<U, K: core::fmt::Debug, R: Ring::AsTrait<K>>: Wrap::AsTrait<U> {
        {
            let Same: Ring::AsTrait<K> = R;
            let Boxed: Wrap::AsTrait<U> = Wrap::Pure<U>;
            {
                let Kept: Ring::AsTrait<K> = Same;
                Boxed
            }
        }
    }

    /// `zstruct` whose `where` clause names a `zfn` call.
    zstruct Doubled<N: Nat::AsTrait> where N: IsDefEq<Double::Call<Nat::Zero>> {
        type Note: Nat::AsTrait;
    }

    /// Builds a `Doubled` record at `Nat::Zero`, the fixed point of `Double`.
    zfn MakeDoubled<U: Unit::AsTrait>: Doubled::AsTrait<Nat::Zero> {
        Doubled::AsTrait<Nat::Zero> {
            type Note = Nat::Zero;
        }
    }

    /// A `Config` whose runtime `fn` uses Rust's own `Self` (the carrier of
    /// the lowered literal); runtime function bodies are never entered by
    /// the surface compiler, so this stays ordinary Rust.
    zfn SelfLabel<U: Unit::AsTrait>: Config::AsTrait {
        Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 1;
            fn label() -> &'static str {
                let _carrier_is_sized: bool = core::mem::size_of::<Self>() == 0;
                "self"
            }
        }
    }

    /// Top-level `let` bindings directly inside a standalone `zfn` (no extra
    /// braces required), ending in a direct expression.
    zfn TopLetExpr<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        let Sum: Nat::AsTrait = Add::Call<A, B>;
        let Doubled: Nat::AsTrait = Double::Call<Sum>;
        Nat::Succ<Doubled>
    }

    /// Leading `use` followed by top-level `let` followed by `match`, with a
    /// nested braced `let` inside a match arm.
    zfn TopLetUseMatch<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        let PlusOne: Nat::AsTrait = Succ<N>;
        match PlusOne {
            Zero => Zero,
            Succ<P: Nat::AsTrait> => {
                let Twice: Nat::AsTrait = Double::Call<P>;
                Succ<Twice>
            },
        }
    }

    /// Domain testing top-level `let` inside an associated `impl Dom { zfn ... }`.
    zenum Counter {
        Tick<N: Nat::AsTrait>,
    }

    impl Counter {
        /// Project the inner count of `Counter`.
        zfn Get<Self>: Nat::AsTrait {
            use Counter::intro::*;
            match Self {
                Tick<N: Nat::AsTrait> => N,
            }
        }

        /// Associated `zfn` using `Self` inside top-level `let` bindings.
        zfn AdvanceTwice<Self>: Nat::AsTrait {
            let Cur: Nat::AsTrait = Counter::Get::Call<Self>;
            let Next: Nat::AsTrait = Nat::Succ<Cur>;
            Nat::Succ<Next>
        }

        /// Associated `zfn` with leading `use`, top-level `let`, and `match`.
        zfn DoubleIfNonZero<Self>: Nat::AsTrait {
            use Nat::intro::*;
            let Val: Nat::AsTrait = Counter::Get::Call<Self>;
            match Val {
                Zero => Zero,
                Succ<P: Nat::AsTrait> => {
                    let Step: Nat::AsTrait = Succ<P>;
                    Double::Call<Step>
                },
            }
        }
    }
}
