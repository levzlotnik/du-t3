//! Compile-time-checked fixed-capacity ring buffer.
//!
//! `Ring<T, Cap, Len>` carries both its capacity and its current length at the
//! type level. `push` requires `Len < Cap`, `pop`/`front` require a non-empty
//! length, and `get` requires a `TFin` index below the current length.

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::{TBool, TFin, TNat};

/// A fixed-capacity ring buffer with type-level capacity and length.
pub struct Ring<T, Cap: TNat::Value, Len: TNat::Value> {
    buf: Vec<T>,
    head: usize,
    len: usize,
    cap: usize,
    _marker: PhantomData<fn() -> (Cap, Len)>,
}

du_t3::program! {
    extern TNat::Lt is zfn;

    impl<T, Cap: TNat::Value> Ring<T, Cap, TNat::Zero> {
        /// Create an empty ring with capacity `Cap`.
        pub fn new() -> Self
        where
            Eval<Cap>: TNat::Reify,
        {
            let cap = TNat::to_usize::<Cap>();
            Self {
                buf: Vec::with_capacity(cap),
                head: 0,
                len: 0,
                cap,
                _marker: PhantomData,
            }
        }
    }

    impl<T, Cap: TNat::Value, Len: TNat::Value> Ring<T, Cap, Len> {
        /// Runtime capacity.
        pub fn capacity(&self) -> usize {
            self.cap
        }

        /// Runtime length.
        pub fn len(&self) -> usize {
            self.len
        }

        /// Whether the ring is empty.
        pub fn is_empty(&self) -> bool {
            self.len == 0
        }

        /// Whether the ring is full.
        pub fn is_full(&self) -> bool {
            self.len == self.cap
        }

        /// Push a value, requiring `Len < Cap`.
        ///
        /// Pushing into a full ring fails to compile:
        /// ```compile_fail
        /// use du_t3::std::TNat;
        /// use du_t3_ds_u6_upgrade_untyped::Ring;
        /// let full = Ring::<i32, TNat::lit!(1), TNat::Zero>::new().push(1);
        /// let _ = full.push(2);
        /// ```
        pub fn push(mut self, value: T) -> Ring<T, Cap, TNat::Succ<Len>>
        where
            TNat::Lt<Len, Cap> := TBool::True,
        {
            if self.buf.len() < self.cap {
                self.buf.push(value);
            } else {
                let tail = (self.head + self.len) % self.cap;
                self.buf[tail] = value;
            }
            self.len += 1;
            Ring {
                buf: self.buf,
                head: self.head,
                len: self.len,
                cap: self.cap,
                _marker: PhantomData,
            }
        }

        /// Read the element at compile-time-bounded index `Ix`.
        ///
        /// An index outside the current length fails to compile:
        /// ```compile_fail
        /// use du_t3::std::{TFin, TNat};
        /// use du_t3_ds_u6_upgrade_untyped::Ring;
        /// let ring = Ring::<i32, TNat::lit!(3), TNat::Zero>::new().push(1).push(2);
        /// let _ = ring.get::<TFin::lit!(0 below 3)>();
        /// ```
        pub fn get<Ix: TFin::Value<N = Len>>(&self) -> &T
        where
            Eval<Ix>: TFin::Reify,
        {
            let index = TFin::to_usize::<Ix>();
            &self.buf[(self.head + index) % self.cap]
        }

        /// Collect the logical contents in FIFO order.
        pub fn to_vec(&self) -> Vec<T>
        where
            T: Clone,
        {
            let mut out = Vec::with_capacity(self.len);
            for index in 0..self.len {
                out.push(self.buf[(self.head + index) % self.cap].clone());
            }
            out
        }
    }

    impl<T, Cap: TNat::Value, K: TNat::Value> Ring<T, Cap, TNat::Succ<K>> {
        /// Pop the oldest element, returning the new ring of length `K`.
        pub fn pop(mut self) -> (T, Ring<T, Cap, K>)
        where
            T: Clone,
        {
            let value = self.buf[self.head].clone();
            self.head = (self.head + 1) % self.cap;
            self.len -= 1;
            (
                value,
                Ring {
                    buf: self.buf,
                    head: self.head,
                    len: self.len,
                    cap: self.cap,
                    _marker: PhantomData,
                },
            )
        }

        /// Borrow the oldest element.
        pub fn front(&self) -> &T {
            &self.buf[self.head]
        }
    }
}