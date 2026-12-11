//! Lifetime-parameterized `zstruct`, `zenum`, `decl zfn`, `zfn`, attachments,
//! `impl<'a> Dom<'a>`, and compute blocks.

du_t3::setup!();
use crate::*;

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
    zfn BorrowOpImpl<'a, L: BorrowedList::AsTrait<'a>>: Nat::AsTrait {
        BorrowedLen::Call<'a, L>
    }
    impl<'a, L: BorrowedList::AsTrait<'a>> BorrowOpImpl<'a, L> as BorrowOp<'a>(L);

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
