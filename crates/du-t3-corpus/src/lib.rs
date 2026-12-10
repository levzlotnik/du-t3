//! `du-t3-corpus` — validated end-to-end surface corpus for `du_t3::program!`.
//!
//! Split across independent `du_t3::program!` blocks to prove lowering is
//! purely syntactic and local (clause-functions never consult domain ASTs;
//! name resolution rides `use super::*;` chains and `du_t3::prelude::*`).
//! The first block also carries module-attached `impl Dom { ... }` blocks
//! (literal macros, associated `zfn`s with the `Self` receiver, and
//! pass-through Rust items), which must sit in the same block as the domain
//! they extend.
//!
//! This crate depends on the `du-t3` facade alone and carries no crate-level
//! `#![allow(...)]`: `du_t3::setup!();` imports the kernel prelude, and every
//! emitted module brings its own lint allowances.

du_t3::setup!();

du_t3::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    /// Polymorphic cons-lists.
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
    }

    /// Polymorphic binary trees (multi-recursive).
    zenum Tree<T: Type> {
        Leaf<T, Val: TypeCheck<T>>,
        Node<T, Left: Tree::AsTrait<T>, Right: Tree::AsTrait<T>>,
    }

    /// Simple enum tag for runtime-bridged record tests.
    zenum Mode {
        Fast,
        Safe,
    }

    /// Polymorphic dependent pair record.
    zstruct Pair<T1: Type, T2: Type> {
        type Fst: TypeCheck<T1>;
        type Snd: TypeCheck<T2>;
    }

    /// Record mixing a type-level tag with runtime `const` and `fn` items.
    zstruct Config {
        type Tag: Mode::AsTrait;
        const MAX_RETRIES: usize;
        fn label() -> &'static str;
    }

    /// Stateful record with instance methods, default bodies, a receiverless
    /// associated `fn`, and a non-dyn-compatible generic method. The default
    /// `describe` / `label` bodies run through `Self`'s items.
    zstruct Handler {
        const ID: usize;
        fn kind() -> &'static str;
        fn describe(&self) -> String {
            String::from("a handler")
        }
        fn label(&self) -> String {
            format!("handler-{}", Self::ID)
        }
        fn bump(&mut self, by: usize) -> usize;
        fn consume(self) -> usize;
        fn reset(mut self, by: usize) -> usize {
            self.bump(by)
        }
        fn tagged<T>(&self) -> usize {
            0
        }
    }

    /// Polymorphic binary list operation signature.
    decl zfn ListBinOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T>;

    /// Unary natural-number operation signature.
    decl zfn NatOp<N: Nat::AsTrait>: Nat::AsTrait;

    /// Length-preserving vector endofunction signature (strong indexed Pi).
    decl zfn VecEndo<T: Type, V: Vec::AsTrait<T>>: Vec::AsTrait<T, N = V::N>;

    /// Length-indexed vectors (ATB-indexed GADT).
    zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
            => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
    }

    /// Bounded natural numbers `0 .. N` (zero-parameter ATB-indexed GADT).
    zenum Fin: <N: Nat::AsTrait> -> Type {
        FZero<K: Nat::AsTrait> => Fin::AsTrait<N = Nat::Succ<K>>,
        FSucc<I: Fin::AsTrait<N = K>> => Fin::AsTrait<N = Nat::Succ<K>>,
    }

    /// Propositional equality (multi-index ATB-indexed GADT).
    zenum Eq<T: Type>: <A: TypeCheck<T>, B: TypeCheck<T>> -> Type {
        Refl<T, X: TypeCheck<T>> => Eq::AsTrait<T, A = X, B = X>,
    }

    /// Typed expression GADT indexed by `: Type`.
    zenum Expr: <T: Type> -> Type {
        LitNat<N: Nat::AsTrait> => Expr::AsTrait<T = Nat::AsType>,
        LitMode<M: Mode::AsTrait> => Expr::AsTrait<T = Mode::AsType>,
        AddExpr<L: Expr::AsTrait<T = Nat::AsType>, R: Expr::AsTrait<T = Nat::AsType>>
            => Expr::AsTrait<T = Nat::AsType>,
    }

    /// Peano literals, receiver-first addition, and runtime reification,
    /// attached to `Nat` (`Self` is the receiver of each `zfn`).
    impl Nat {
        /// Cross-crate literal macro: `Nat::lit!(4)` is `Succ<Succ<Succ<Succ<Zero>>>>`.
        pub macro_rules! lit {
            ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
        }

        /// Crate-internal literal macro: `Nat::double_lit!(2)` is four
        /// (the emitter re-imports it into the module as `Nat::double_lit!`).
        macro_rules! double_lit {
            ($n:literal) => { Nat::Succ<Nat::Succ<Nat::lit!($n)>> };
        }

        /// `Nat::double_lit!(2)`, spelled out for downstream definitional-equality checks.
        pub type Doubled = Nat::double_lit!(2);

        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }

        /// The receiver plus one, through a compute block and a nested match.
        zfn AddOne<Self>: Nat::AsTrait {
            {
                let Once: Nat::AsTrait = Add::Call<Self, Nat::Succ<Nat::Zero>>;
                match Once {
                    Nat::Zero => Nat::Succ<Nat::Zero>,
                    Nat::Succ<K: Nat::AsTrait> => Nat::Succ<K>,
                }
            }
        }

        /// A first-class `NatOp` written with the receiver sugar: the
        /// successor of the receiver.
        zfn as NatOp Next<Self>: Nat::AsTrait {
            Nat::Succ<Self>
        }

        /// Runtime reification of a Peano numeral.
        pub trait ToUsize {
            /// The numeral as a `usize`.
            fn to_usize() -> usize;
        }
        impl ToUsize for Zero {
            fn to_usize() -> usize {
                0
            }
        }
        impl<N: Nat::AsTrait + ToUsize> ToUsize for Succ<N> {
            fn to_usize() -> usize {
                1 + N::to_usize()
            }
        }

        /// Reifies `N` at runtime.
        pub fn to_usize<N: Nat::AsTrait + ToUsize>() -> usize {
            N::to_usize()
        }

        /// The domain's name.
        pub const NAME: &'static str = "Nat";

        /// A pass-through constant using the shift operator: its `<` is not an
        /// opening angle bracket, so the item still ends at its `;`.
        pub const MASK: u32 = 1 << 4;

        /// A pass-through constant with a brace initializer holding a
        /// statement: the brace is not the item's body, so the item still ends
        /// at its `;`.
        pub const BLOCK: u32 = {
            let half = MASK >> 1;
            half
        };

        /// A pass-through constant combining both forms.
        pub const SHIFTED_MASK: u32 = { MASK } << 1 | 0b0001;

        /// A pass-through generic type alias.
        pub type PairOf<A, B> = (A, B);

        /// A pass-through constant whose type is the generic alias.
        pub const PAIR: PairOf<u8, bool> = (MASK as u8, true);

        /// A pass-through braced import list: `use` is `;`-terminated, so the
        /// braces never truncate the item.
        pub use core::mem::{size_of, size_of_val};

        /// A pass-through `const unsafe fn`: the `const` modifier does not
        /// make the item `;`-terminated, so it keeps its brace body.
        pub const unsafe fn unsafe_id(x: u32) -> u32 {
            x
        }

        /// A pass-through `const extern "C" fn`: same shape, with an ABI.
        pub const extern "C" fn extern_id(x: u32) -> u32 {
            x
        }

        /// Pass-through constants whose initializer compares with `<`.
        pub const LOW: u8 = 3;
        pub const HIGH: u8 = 9;
        pub const ORDERED: bool = LOW < HIGH;
    }

    /// Bounded literals attached to `Fin`.
    impl Fin {
        /// Cross-crate literal macro: `Fin::lit!(2 below 5)` is the second
        /// element of `Fin<Succ<Succ<Succ<Succ<Succ<Zero>>>>>>`.
        pub macro_rules! lit {
            ($i:literal below $b:literal) => {
                ::du_t3::builtin_fin_lit!($i below $b, Fin::FZero, Fin::FSucc, Nat::Zero, Nat::Succ)
            };
        }
    }

    /// Receiver-indexed operations attached to `Vec<T>`.
    impl<T: Type> Vec<T> {
        /// The length index of the receiver.
        zfn VLength<Self>: Nat::AsTrait {
            Self::N
        }

        /// Whether the receiver is empty. An indexed receiver is matched by
        /// binding its index to the receiver's own projection,
        /// `N: Nat::AsTrait = Self::N` (as for any indexed scrutinee).
        zfn VIsEmpty<Self>: Mode::AsTrait {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => Mode::Fast,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Mode::Safe,
            }
        }

        /// Head term of a vector indexed `Succ<K>` (the refined receiver
        /// `Self<N = Nat::Succ<K>>`), using a direct `=> !` impossible arm.
        zfn VHead<K: Nat::AsTrait, Self<N = Nat::Succ<K>>>: TypeCheck<T> {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Nat::Succ<K>> {
                VNil<T> => !,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Head,
            }
        }

        /// Tail of a vector indexed `Succ<K>` (the refined receiver
        /// `Self<N = Nat::Succ<K>>`), returning `Vec<T; K>` with a direct
        /// `=> !` impossible arm.
        zfn VTail<K: Nat::AsTrait, Self<N = Nat::Succ<K>>>: Vec::AsTrait<T, N = K> {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Nat::Succ<K>> {
                VNil<T> => !,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Tail,
            }
        }
    }

    /// Operations attached to `Pair<A, B>`.
    impl<A: Type, B: Type> Pair<A, B> {
        /// Swap the two components of the receiver.
        zfn Swap<Self>: Pair::AsTrait<B, A> {
            Pair::AsTrait<B, A> {
                type Fst = Self::Snd;
                type Snd = Self::Fst;
            }
        }

        /// Swap the receiver by matching on its data carrier.
        zfn SwapMatch<Self>: Pair::AsTrait<B, A> {
            match Self as Pair::AsTrait<A, B> {
                Pair::Data<A, B, I: Pair::Interface<A, B>> => Pair::AsTrait<B, A> {
                    type Fst = <I as Pair::Interface<A, B>>::Snd;
                    type Snd = <I as Pair::Interface<A, B>>::Fst;
                },
            }
        }

        /// A runtime name for the zero-sized data carrier.
        pub trait CarrierName {
            /// The carrier's runtime name.
            const NAME: &'static str;
        }
        /// Pass-through items are ordinary Rust: they declare their own
        /// generics and do not inherit the `impl` block's parameters.
        impl<T1: Type, T2: Type, I: Pair::Interface<T1, T2>> CarrierName for Data<T1, T2, I> {
            const NAME: &'static str = "Pair";
        }
    }
}

du_t3::program! {
    /// Double a natural number (first-class `NatOp`).
    zfn as NatOp Double<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Succ<Succ<Double::Call<K>>>,
        }
    }

    /// Increment a natural number (first-class `NatOp`, direct expression).
    zfn as NatOp Inc<N: Nat::AsTrait>: Nat::AsTrait {
        Nat::Succ<N>
    }

    /// Quadruple via nested direct calls.
    zfn Quadruple<N: Nat::AsTrait>: Nat::AsTrait {
        Double::Call<Double::Call<N>>
    }

    /// Addition on natural numbers.
    zfn Add<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match A as Nat::AsTrait {
            Zero => B,
            Succ<K: Nat::AsTrait> => Succ<Add::Call<K, B>>,
        }
    }

    /// Multiplication via `Add`.
    zfn Mul<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match A as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Add::Call<B, Mul::Call<K, B>>,
        }
    }

    /// `ComputeBlock` `let`-telescope chaining `Add` and `Double`.
    zfn AddThenDouble<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        {
            let Sum: Nat::AsTrait = Add::Call<A, B>;
            Double::Call<Sum>
        }
    }

    /// Double every element of a `List<Nat>`.
    zfn DoubleAll<L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, Double::Call<Head>, DoubleAll::Call<Tail>>,
        }
    }

    /// Polymorphic list concatenation (first-class `ListBinOp`).
    zfn as ListBinOp Concat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                Cons<T, Head, Concat::Call<T, Tail, L2>>,
        }
    }

    /// Nested polymorphic `Concat`.
    zfn DoubleConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>, L3: List::AsTrait<T>>: List::AsTrait<T> {
        Concat::Call<T, Concat::Call<T, L1, L2>, L3>
    }

    /// Polymorphic second-projection (direct expression `ListBinOp`).
    zfn as ListBinOp Second<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        L2
    }

    /// Nested match inside `zfn as Sig`: returns `L2` if `L1` is empty,
    /// otherwise checks `L2` and returns `L1` if `L2` is empty, else concats.
    zfn as ListBinOp SmartConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> => match L2 as List::AsTrait<T> {
                Nil<T> => Cons<T, Head, Tail>,
                Cons<T, H2: TypeCheck<T>, T2: List::AsTrait<T>> =>
                    Cons<T, Head, Concat::Call<T, Tail, Cons<T, H2, T2>>>,
            },
        }
    }

    /// Multi-recursive binary tree mirror.
    zfn MirrorTree<T: Type, Tr: Tree::AsTrait<T>>: Tree::AsTrait<T> {
        use Tree::intro::*;
        match Tr as Tree::AsTrait<T> {
            Leaf<T, Val: TypeCheck<T>> => Leaf<T, Val>,
            Node<T, Left: Tree::AsTrait<T>, Right: Tree::AsTrait<T>> =>
                Node<T, MirrorTree::Call<T, Right>, MirrorTree::Call<T, Left>>,
        }
    }

    /// Swap a `Pair` using top-level projections and a struct literal.
    zfn Swap<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
        Pair::AsTrait<T2, T1> {
            type Fst = Pair::Snd<T1, T2, P>;
            type Snd = Pair::Fst<T1, T2, P>;
        }
    }

    /// Swap a `Pair` by pattern matching on `Pair::Data`.
    zfn SwapMatch<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
        match P as Pair::AsTrait<T1, T2> {
            Pair::Data<T1, T2, I: Pair::Interface<T1, T2>> => Pair::AsTrait<T2, T1> {
                type Fst = <I as Pair::Interface<T1, T2>>::Snd;
                type Snd = <I as Pair::Interface<T1, T2>>::Fst;
            },
        }
    }

    /// Construct a `Config` record with type-level tag and runtime `const`/`fn`.
    zfn MakeConfig<M: Mode::AsTrait>: Config::AsTrait {
        use Mode::intro::*;
        match M as Mode::AsTrait {
            Fast => Config::AsTrait {
                type Tag = Fast;
                const MAX_RETRIES: usize = 0;
                fn label() -> &'static str { "fast" }
            },
            Safe => Config::AsTrait {
                type Tag = Safe;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "safe" }
            },
        }
    }

    /// Higher-order `ListBinOp` application.
    zfn ApplyOp<T: Type, F: ListBinOp::AsTrait<T>, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        ListBinOp::Apply<T, F, L1, L2>
    }

    /// Nested higher-order `ListBinOp` application.
    zfn ApplyTwice<T: Type, F: ListBinOp::AsTrait<T>, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        ListBinOp::Apply<T, F, ListBinOp::Apply<T, F, L1, L2>, L2>
    }

    /// Recursive higher-order map over `List<Nat>`.
    zfn MapNat<F: NatOp::AsTrait, L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, NatOp::Apply<F, Head>, MapNat::Call<F, Tail>>,
        }
    }

    /// Match whose scrutinee is a call expression (`Double::Call<N>`).
    zfn IsDoubleZero<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        match Double::Call<N> as Nat::AsTrait {
            Zero => Mode::Fast,
            Succ<K: Nat::AsTrait> => Mode::Safe,
        }
    }

    /// Match whose scrutinee is a `zstruct` projection of a call expression.
    zfn InvertConfigMode<C: Config::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        match Config::Tag<C> as Mode::AsTrait {
            Fast => Safe,
            Safe => Fast,
        }
    }

    /// Construct a `Pair` from two terms.
    zfn MakePair<T1: Type, T2: Type, A: TypeCheck<T1>, B: TypeCheck<T2>>: Pair::AsTrait<T1, T2> {
        Pair::AsTrait<T1, T2> {
            type Fst = A;
            type Snd = B;
        }
    }

    /// Double every element of a `Vec<Nat; N>`, preserving length `V::N`.
    zfn VecDoubleAll<V: Vec::AsTrait<Nat::AsType>>: Vec::AsTrait<Nat::AsType, N = V::N> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<Nat::AsType, N: Nat::AsTrait = V::N> {
            VNil<Nat::AsType> => VNil<Nat::AsType>,
            VCons<Nat::AsType, Head: Nat::AsTrait, Tail: Vec::AsTrait<Nat::AsType>> =>
                VCons<Nat::AsType, Double::Call<Head>, VecDoubleAll::Call<Tail>>,
        }
    }

    /// Sum all elements of a `Vec<Nat; N>`.
    zfn VecSum<V: Vec::AsTrait<Nat::AsType>>: Nat::AsTrait {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<Nat::AsType, N: Nat::AsTrait = V::N> {
            VNil<Nat::AsType> => Nat::Zero,
            VCons<Nat::AsType, Head: Nat::AsTrait, Tail: Vec::AsTrait<Nat::AsType>> =>
                Add::Call<Head, VecSum::Call<Tail>>,
        }
    }

    /// Length-preserving vector concatenation (`N = Add<V1::N, V2::N>`).
    zfn VecAppend<T: Type, V1: Vec::AsTrait<T>, V2: Vec::AsTrait<T>>:
        Vec::AsTrait<T, N = Add::Call<V1::N, V2::N>>
    {
        use super::Vec::intro::*;
        match V1 as Vec::AsTrait<T, N: Nat::AsTrait = V1::N> {
            VNil<T> => V2,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                VCons<T, Head, VecAppend::Call<T, Tail, V2>>,
        }
    }

    /// Chained vector concatenation (`N = Add<Add<V1::N, V2::N>, V3::N>`).
    zfn DoubleVecAppend<
        T: Type,
        V1: Vec::AsTrait<T>,
        V2: Vec::AsTrait<T>,
        V3: Vec::AsTrait<T>,
    >: Vec::AsTrait<T, N = Add::Call<Add::Call<V1::N, V2::N>, V3::N>> {
        VecAppend::Call<T, VecAppend::Call<T, V1, V2>, V3>
    }

    /// The `FSucc` layers of a bounded index: a match on an indexed GADT
    /// whose constructor field is bounded by another domain's `AsTrait`
    /// (`FZero<K: Nat::AsTrait>`), restated verbatim in the witness.
    zfn FinDepth<I: Fin::AsTrait>: Nat::AsTrait {
        use super::Fin::intro::*;
        match I as Fin::AsTrait<N: Nat::AsTrait = I::N> {
            FZero<K: Nat::AsTrait> => Nat::Zero,
            FSucc<Prev: Fin::AsTrait> => Nat::Succ<FinDepth::Call<Prev>>,
        }
    }

    /// The tag of a typed expression: a match on an index-`Type` GADT with
    /// fields bounded by `Nat::AsTrait` and `Mode::AsTrait`, and recursive
    /// fields at a concrete index.
    zfn ExprTag<E: Expr::AsTrait>: Mode::AsTrait {
        use super::Expr::intro::*;
        match E as Expr::AsTrait<T: Type = E::T> {
            LitNat<N: Nat::AsTrait> => Mode::Fast,
            LitMode<M: Mode::AsTrait> => M,
            AddExpr<L: Expr::AsTrait<T = Nat::AsType>, R: Expr::AsTrait<T = Nat::AsType>> =>
                ExprTag::Call<L>,
        }
    }

    /// Boxes a `Pair<Nat, List<Nat>>` through an inline struct literal whose
    /// type arguments are spelled out inside the constructor arguments.
    zfn BoxPair<X: TypeCheck<Nat::AsType>, L: List::AsTrait<Nat::AsType>>:
        Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>
    {
        Boxed::Full<
            Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
            Pair::AsTrait<Nat::AsType, List::AsType<Nat::AsType>> {
                type Fst = X;
                type Snd = L;
            },
        >
    }

    /// The first component of a boxed `Pair<Nat, List<Nat>>`, matching the
    /// box and narrowing its payload to the pair's point judgement.
    zfn BoxedFst<B: Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>>:
        TypeCheck<Nat::AsType>
    {
        match B as Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> {
            Boxed::Full<
                Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
                C: Pair::AsTrait<Nat::AsType, List::AsType<Nat::AsType>>
            > => Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, C>,
            Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> => Nat::Zero,
        }
    }

    /// The second component of a boxed `Pair<Nat, List<Nat>>`. A polymorphic
    /// `zstruct` projection only guarantees `TypeCheck<T>` for its field, so
    /// the result is typed with the checking judgement rather than the point
    /// judgement of `List`.
    zfn BoxedSnd<B: Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>>:
        TypeCheck<List::AsType<Nat::AsType>>
    {
        match B as Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> {
            Boxed::Full<
                Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
                C: Pair::AsTrait<Nat::AsType, List::AsType<Nat::AsType>>
            > => Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, C>,
            Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> => List::Nil<Nat::AsType>,
        }
    }

    /// Large-eliminating discriminator (`Zero => P`, `Succ<_> => Unit::AsType`)
    /// for constructive `noConfusion`.
    zfn IfSuccOr<P: Type, M: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => P,
            Succ<K: Nat::AsTrait> => Unit::AsType,
        }
    }

    /// Exhaustive helper for total `VecHead` via constructive `IfSuccOr`.
    zfn VecHeadHelper<
        T: Type,
        V: Vec::AsTrait<T>,
        H: TypeCheck<IfSuccOr::Call<T, V::N>>,
    >: TypeCheck<T> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => H,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Head,
        }
    }

    /// Total head of a non-empty vector `Vec<T; Succ<K>>`.
    zfn VecHead<T: Type, K: Nat::AsTrait, V: Vec::AsTrait<T, N = Nat::Succ<K>>>: TypeCheck<T> {
        VecHeadHelper::Call<T, V, Unit::Tt>
    }

    /// Predecessor on `Nat`: `Zero => Zero`, `Succ<K> => K`.
    zfn Pred<M: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => K,
        }
    }

    /// Exhaustive helper for `VecTail` (`N = Pred<V::N>`).
    zfn VecTailHelper<T: Type, V: Vec::AsTrait<T>>: Vec::AsTrait<T, N = Pred::Call<V::N>> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => VNil<T>,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Tail,
        }
    }

    /// Total tail of a non-empty vector `Vec<T; Succ<K>>` returning `Vec<T; K>`.
    zfn VecTail<T: Type, K: Nat::AsTrait, V: Vec::AsTrait<T, N = Nat::Succ<K>>>:
        Vec::AsTrait<T, N = K>
    {
        Vec::VTail::Call<T, K, V>
    }

    /// Length-preserving zip of two same-length vectors.
    zfn VecZip<
        T1: Type,
        T2: Type,
        V1: Vec::AsTrait<T1>,
        V2: Vec::AsTrait<T2, N = V1::N>,
    >: Vec::AsTrait<Pair::AsType<T1, T2>, N = V1::N> {
        use super::Vec::intro::*;
        match V1 as Vec::AsTrait<T1, N: Nat::AsTrait = V1::N> {
            VNil<T1> => VNil<Pair::AsType<T1, T2>>,
            VCons<T1, H1: TypeCheck<T1>, T1s: Vec::AsTrait<T1>> => VCons<
                Pair::AsType<T1, T2>,
                MakePair::Call<T1, T2, H1, VecHead::Call<T2, T1s::N, V2>>,
                VecZip::Call<T1, T2, T1s, VecTail::Call<T2, T1s::N, V2>>,
            >,
        }
    }

    /// Symmetry of propositional equality `Eq<T; A, B> -> Eq<T; B, A>`.
    zfn EqSym<T: Type, P: Eq::AsTrait<T>>: Eq::AsTrait<T, A = P::B, B = P::A> {
        use super::Eq::intro::*;
        match P as Eq::AsTrait<T, A: TypeCheck<T> = P::A, B: TypeCheck<T> = P::B> {
            Refl<T, X: TypeCheck<T>> => Refl<T, X>,
        }
    }

    /// Transitivity of propositional equality `Eq<T; A, B> -> Eq<T; B, C> -> Eq<T; A, C>`.
    zfn EqTrans<
        T: Type,
        P1: Eq::AsTrait<T>,
        P2: Eq::AsTrait<T, A = P1::B>,
    >: Eq::AsTrait<T, A = P1::A, B = P2::B> {
        use super::Eq::intro::*;
        match P1 as Eq::AsTrait<T, A: TypeCheck<T> = P1::A, B: TypeCheck<T> = P1::B> {
            Refl<T, X: TypeCheck<T>> => P2,
        }
    }

    /// Large-eliminating discriminator (`Zero => Unit::AsType`, `Succ<_> => P`).
    zfn IfZeroOr<P: Type, M: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => Unit::AsType,
            Succ<K: Nat::AsTrait> => P,
        }
    }

    /// Ex falso quodlibet via kernel `Void::Absurd`.
    zfn FromVoid<T: Type, V: Void::AsTrait>: TypeCheck<T> {
        Void::Absurd<T, V>
    }

    /// Strong indexed `zfn as VecEndo<Nat::AsType>` preserving vector length.
    zfn as VecEndo<Nat::AsType> VecId<V: Vec::AsTrait<Nat::AsType>>:
        Vec::AsTrait<Nat::AsType, N = V::N>
    {
        V
    }

    /// Three-deep un-staged nested call; `CanCall` exposes no inner callees.
    zfn ThreeDeep<N: Nat::AsTrait>: Nat::AsTrait {
        Double::Call<Double::Call<Inc::Call<N>>>
    }
}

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

    /// Identity on `Ring<K>` implementing `RingOp`.
    zfn as RingOp RingId<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K> {
        use Ring::intro::*;
        match R {
            RingNil<K> => RingNil<K>,
            RingCons<K, Head: core::fmt::Debug, Tail: Ring::AsTrait<K>> => RingCons<K, Head, Tail>,
        }
    }

    /// Higher-order application of `RingOp`.
    zfn UseRingOp<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K> {
        RingOp::Apply<RingId::AsTerm, K, R>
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

    /// `where` with a definitional-equality precondition (bare `AssertEq` sugar
    /// for `Add::Call<N, Nat::Zero>: AssertEq<N>`).
    zfn AddZeroId<N: Nat::AsTrait>: Nat::AsTrait
    where
        AssertEq<Add::Call<N, Nat::Zero>, N>,
    {
        N
    }

    /// A precondition that is false at every concrete call site.
    zfn AddOneId<N: Nat::AsTrait>: Nat::AsTrait
    where
        AssertEq<Add::Call<N, Nat::Succ<Nat::Zero>>, N>,
    {
        N
    }

    /// `where` with a Rust trait bound, on `zfn as Sig`.
    zfn as NatOp Cloned<N: Nat::AsTrait>: Nat::AsTrait
    where
        u8: Clone,
    {
        Double::Call<N>
    }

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

    /// Implements `MkCloned`; like any Rust impl, it carries the signature's
    /// precondition.
    zfn as MkCloned MkClonedImpl<T: Clone>: Config::AsTrait
    where
        T: Clone,
    {
        Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 1;
            fn label() -> &'static str { "cloned" }
        }
    }

    /// Higher-order application under the signature's `where` clause.
    zfn UseMkCloned<T: Clone>: Config::AsTrait {
        MkCloned::Apply<MkClonedImpl::AsTerm, T>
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
    zstruct Refinement<M: Mode::AsTrait> where M: AssertEq<Mode::Safe> {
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

    /// `zstruct` whose `where` clause names a `zfn` call, written as the bare
    /// `AssertEq` sugar with a trailing comma.
    zstruct Doubled<N: Nat::AsTrait> where AssertEq<N, Double::Call<Nat::Zero>,> {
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
}

du_t3::program! {
    /// A zero-copy borrowed record: methods return the borrow lifetime `'a`.
    zstruct Borrowed<'a> {
        fn get(&self) -> &'a str;
        fn get_explicit(&'a self) -> &'a str {
            self.get()
        }
        fn len(&self) -> usize {
            self.get().len()
        }
        fn label(&self) -> String {
            format!("{}", self.get())
        }
    }

    /// A record carrying both a borrow lifetime and a type parameter, so the
    /// carrier exercises the lifetime-and-parameter `Data` form.
    zstruct BorrowedBox<'a, T: Type> {
        type Item: TypeCheck<T>;
        fn borrow(&self) -> &'a str;
    }

    /// A list whose nodes carry a borrow lifetime.
    zenum BorrowedList<'a> {
        BNil<'a>,
        BCons<'a, Head: Nat::AsTrait, Tail: BorrowedList::AsTrait<'a>>,
    }

    /// The length of a lifetime-parameterized borrowed list.
    zfn BorrowedLen<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait {
        use BorrowedList::intro::*;
        match L as BorrowedList::AsTrait<'a> {
            BNil<'a> => Nat::Zero,
            BCons<'a, Head: Nat::AsTrait, Tail: BorrowedList::AsTrait<'a>> =>
                Nat::Succ<BorrowedLen::Call<'a, Tail>>,
        }
    }

    /// A `decl zfn` carrying a lifetime parameter.
    decl zfn BorrowOp<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait;

    /// An implementation of the lifetime-carrying signature.
    zfn as BorrowOp BorrowOpImpl<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait {
        BorrowedLen::Call<'a, L>
    }

    /// Lifetime-parameterized associated items: the `impl` lifetime `'a`
    /// precedes the receiver on the generated `zfn`.
    impl<'a> Borrowed<'a> {
        /// The constant type-level tag of a borrowed record.
        zfn Constant<Self>: Nat::AsTrait {
            Nat::Zero
        }
    }

    /// Builds a borrowed record through a struct literal whose runtime `fn`
    /// body mentions the borrow lifetime.
    zfn MakeEmptyBorrowed<'a, U: Unit::AsTrait>: Borrowed::AsTrait<'a> {
        Borrowed::AsTrait<'a> {
            fn get(&self) -> &'a str { "" }
        }
    }

    /// A compute block that captures the borrow lifetime `'a`.
    zfn BlockBorrowedLen<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait {
        {
            let N: Nat::AsTrait = BorrowedLen::Call<'a, L>;
            N
        }
    }
}
