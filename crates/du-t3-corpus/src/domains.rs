//! Core `zenum`, `zstruct`, `decl zfn`, indexed GADTs, and module-attached
//! `impl Dom { ... }` blocks.

du_t3::setup!();
use crate::Add;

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

        /// A standalone associated function (attached to `NatOp` in `funcs`): the
        /// successor of the receiver.
        zfn Next<Self>: Nat::AsTrait {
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
