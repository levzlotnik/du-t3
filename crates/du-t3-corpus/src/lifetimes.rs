//! Lifetime-parameterized `zstruct`, `zenum`, `zfn`, `impl<'a> Dom<'a>`, and
//! compute blocks (non-Pi).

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

    /// A record carrying both a borrow lifetime and a type parameter.
    zstruct BorrowedBox<'a, T: Type> {
        type Item: OfType<T>;
        fn borrow(&self) -> &'a str;
    }

    /// A list whose nodes carry a borrow lifetime.
    zenum BorrowedList<'a> {
        BNil<'a>,
        BCons<'a, Head: Nat::Value, Tail: BorrowedList::Value<'a>>,
    }

    /// The length of a lifetime-parameterized borrowed list.
    zfn BorrowedLen<'a, L: BorrowedList::Value<'a>>: Nat::Value {
        use BorrowedList::intro::*;
        match L as BorrowedList::Value<'a> {
            BNil<'a> => Nat::Zero,
            BCons<'a, Head: Nat::Value, Tail: BorrowedList::Value<'a>> =>
                Nat::Succ<BorrowedLen<'a, Tail>>,
        }
    }

    /// Lifetime-parameterized associated items.
    impl<'a> zstruct Borrowed<'a> {
        /// The constant type-level tag of a borrowed record.
        zfn Constant<Self>: Nat::Value {
            Nat::Zero
        }
    }

    /// Builds a borrowed record through a struct literal whose runtime `fn`
    /// body mentions the borrow lifetime.
    zfn MakeEmptyBorrowed<'a, U: Unit::Value>: Borrowed::Value<'a> {
        Borrowed::Value<'a> {
            fn get(&self) -> &'a str { "" }
        }
    }

    /// A compute block that captures the borrow lifetime `'a`.
    zfn BlockBorrowedLen<'a, L: BorrowedList::Value<'a>>: Nat::Value {
        {
            let N: Nat::Value = BorrowedLen<'a, L>;
            N
        }
    }
}
