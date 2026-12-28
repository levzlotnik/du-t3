//! Core `zenum`, `zstruct`, indexed GADTs, and module-attached
//! `impl Dom { ... }` blocks (non-Pi).

du_t3::setup!();

du_t3::program! {
    use crate::Add is zfn;

    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::Value>,
    }

    /// Polymorphic cons-lists.
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: OfType<T>, Tail: List::Value<T>>,
    }

    /// Polymorphic binary trees (multi-recursive).
    zenum Tree<T: Type> {
        Leaf<T, Val: OfType<T>>,
        Node<T, Left: Tree::Value<T>, Right: Tree::Value<T>>,
    }

    /// Simple enum tag for runtime-bridged record tests.
    zenum Mode {
        Fast,
        Safe,
    }

    /// Polymorphic dependent pair record.
    zstruct Pair<T1: Type, T2: Type> {
        type Fst: OfType<T1>;
        type Snd: OfType<T2>;
    }

    /// Record mixing a type-level tag with runtime `const` and `fn` items.
    zstruct Config {
        type Tag: Mode::Value;
        const MAX_RETRIES: usize;
        fn label() -> &'static str;
    }

    /// Stateful record with instance methods, default bodies, a receiverless
    /// associated `fn`, and a non-dyn-compatible generic method.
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

    /// Length-indexed vectors (ATB-indexed GADT).
    zenum Vec<T: Type>: <N: Nat::Value> -> Type {
        VNil<T> => Vec::Value<T, N = Nat::Zero>,
        VCons<T, Head: OfType<T>, Tail: Vec::Value<T, N = NPrev>>
            => Vec::Value<T, N = Nat::Succ<NPrev>>,
    }

    /// Bounded natural numbers `0 .. N` (zero-parameter ATB-indexed GADT).
    zenum Fin: <N: Nat::Value> -> Type {
        FZero<K: Nat::Value> => Fin::Value<N = Nat::Succ<K>>,
        FSucc<I: Fin::Value<N = K>> => Fin::Value<N = Nat::Succ<K>>,
    }

    /// Propositional equality (multi-index ATB-indexed GADT).
    zenum Eq<T: Type>: <A: OfType<T>, B: OfType<T>> -> Type {
        Refl<T, X: OfType<T>> => Eq::Value<T, A = X, B = X>,
    }

    /// Typed expression GADT indexed by `: Type`.
    zenum Expr: <T: Type> -> Type {
        LitNat<N: Nat::Value> => Expr::Value<T = Nat::AsType>,
        LitMode<M: Mode::Value> => Expr::Value<T = Mode::AsType>,
        AddExpr<L: Expr::Value<T = Nat::AsType>, R: Expr::Value<T = Nat::AsType>>
            => Expr::Value<T = Nat::AsType>,
    }

    /// Peano literals, receiver-first addition, and runtime reification,
    /// attached to `Nat` (`Self` is the receiver of each `zfn`).
    impl zenum Nat {
        /// Cross-crate literal macro: `Nat::lit!(4)` is `Succ<Succ<Succ<Succ<Zero>>>>`.
        pub macro_rules! lit {
            ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
        }

        /// Crate-internal literal macro: `Nat::double_lit!(2)` is four.
        macro_rules! double_lit {
            ($n:literal) => { Nat::Succ<Nat::Succ<Nat::lit!($n)>> };
        }

        /// `Nat::double_lit!(2)`, spelled out for downstream definitional-equality checks.
        pub type Doubled = Nat::double_lit!(2);

        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: Nat::Value>: Nat::Value {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::Value> => Succ<Add<K, M>>,
            }
        }

        /// The receiver plus one, through a compute block and a nested match.
        zfn AddOne<Self>: Nat::Value {
            {
                let Once: Nat::Value = Add<Self, Nat::Succ<Nat::Zero>>;
                match Once {
                    Nat::Zero => Nat::Succ<Nat::Zero>,
                    Nat::Succ<K: Nat::Value> => Nat::Succ<K>,
                }
            }
        }

        /// The successor of the receiver.
        zfn Next<Self>: Nat::Value {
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
        impl<N: Nat::Value + ToUsize> ToUsize for Succ<N> {
            fn to_usize() -> usize {
                1 + N::to_usize()
            }
        }

        /// Reifies `N` at runtime.
        pub fn to_usize<N: Nat::Value>() -> usize
        where
            Eval<N>: ToUsize,
        {
            <Eval<N> as ToUsize>::to_usize()
        }

        /// The domain's name.
        pub const NAME: &'static str = "Nat";

        /// A pass-through constant using the shift operator.
        pub const MASK: u32 = 1 << 4;

        /// A pass-through constant with a brace initializer holding a statement.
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

        /// A pass-through braced import list.
        pub use core::mem::{size_of, size_of_val};

        /// A pass-through `const unsafe fn`.
        pub const unsafe fn unsafe_id(x: u32) -> u32 {
            x
        }

        /// A pass-through `const extern "C" fn`.
        pub const extern "C" fn extern_id(x: u32) -> u32 {
            x
        }

        /// Pass-through constants whose initializer compares with `<`.
        pub const LOW: u8 = 3;
        pub const HIGH: u8 = 9;
        pub const ORDERED: bool = LOW < HIGH;
    }

    /// Bounded literals attached to `Fin`.
    impl zenum Fin {
        /// Cross-crate literal macro: `Fin::lit!(2 below 5)`.
        pub macro_rules! lit {
            ($i:literal below $b:literal) => {
                ::du_t3::builtin_fin_lit!($i below $b, Fin::FZero, Fin::FSucc, Nat::Zero, Nat::Succ)
            };
        }
    }

    /// Receiver-indexed operations attached to `Vec<T>`.
    impl<T: Type> zenum Vec<T> {
        /// The length index of the receiver.
        zfn VLength<Self>: Nat::Value {
            Self::N
        }

        /// Whether the receiver is empty.
        zfn VIsEmpty<Self>: Mode::Value {
            use Vec::intro::*;
            match Self as Vec::Value<T, N: Nat::Value = Self::N> {
                VNil<T> => Mode::Fast,
                VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> => Mode::Safe,
            }
        }

        /// Head term of a vector indexed `Succ<K>`, using a direct `=> !` impossible arm.
        zfn VHead<K: Nat::Value, Self<N = Nat::Succ<K>>>: OfType<T> {
            use Vec::intro::*;
            match Self as Vec::Value<T, N: Nat::Value = Nat::Succ<K>> {
                VNil<T> => !,
                VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> => Head,
            }
        }

        /// Tail of a vector indexed `Succ<K>`, returning `Vec<T; K>`.
        zfn VTail<K: Nat::Value, Self<N = Nat::Succ<K>>>: Vec::Value<T, N = K> {
            use Vec::intro::*;
            match Self as Vec::Value<T, N: Nat::Value = Nat::Succ<K>> {
                VNil<T> => !,
                VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> => Tail,
            }
        }
    }

    /// Operations attached to `Pair<A, B>`.
    impl<A: Type, B: Type> zstruct Pair<A, B> {
        /// Swap the two components of the receiver.
        zfn Swap<Self>: Pair::Value<B, A> {
            Pair::Value<B, A> {
                type Fst = Self::Snd;
                type Snd = Self::Fst;
            }
        }

        /// Swap the receiver by matching on its data carrier.
        zfn SwapMatch<Self>: Pair::Value<B, A> {
            match Self as Pair::Value<A, B> {
                Pair::Data<A, B, I: Pair::Interface<A, B>> => Pair::Value<B, A> {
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
        /// Pass-through items are ordinary Rust.
        impl<T1: Type, T2: Type, I: Pair::Interface<T1, T2>> CarrierName for Data<T1, T2, I> {
            const NAME: &'static str = "Pair";
        }
    }
}
