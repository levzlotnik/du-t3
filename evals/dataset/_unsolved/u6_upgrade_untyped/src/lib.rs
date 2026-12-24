//! Untyped fixed-capacity ring buffer.
//!
//! Task: upgrade this runtime-checked implementation to a compile-time
//! `du-t3`-checked `Ring<T, Cap, Len>` API satisfying `tests/ring_pass.rs`,
//! with `compile_fail` doctests for full pushes, empty pops, and out-of-range
//! indexing.

/// Error returned when pushing into a full ring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushError {
    /// The ring has no free slot.
    Full,
}

/// A runtime-checked fixed-capacity ring buffer.
#[derive(Clone, Debug)]
pub struct Ring<T> {
    buf: Vec<T>,
    head: usize,
    len: usize,
    cap: usize,
}

impl<T> Ring<T> {
    /// Create an empty ring with runtime capacity `cap`.
    pub fn new(cap: usize) -> Self {
        assert!(cap > 0, "capacity must be positive");
        Self {
            buf: Vec::with_capacity(cap),
            head: 0,
            len: 0,
            cap,
        }
    }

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

    /// Push a value, returning `Err(PushError::Full)` when full.
    pub fn push(&mut self, value: T) -> Result<(), PushError> {
        if self.is_full() {
            return Err(PushError::Full);
        }
        if self.buf.len() < self.cap {
            self.buf.push(value);
        } else {
            let tail = (self.head + self.len) % self.cap;
            self.buf[tail] = value;
        }
        self.len += 1;
        Ok(())
    }

    /// Pop the oldest value, or `None` when empty.
    pub fn pop(&mut self) -> Option<T>
    where
        T: Clone,
    {
        if self.is_empty() {
            return None;
        }
        let value = self.buf[self.head].clone();
        self.head = (self.head + 1) % self.cap;
        self.len -= 1;
        Some(value)
    }

    /// Borrow the value at logical index `index`, or `None` when out of bounds.
    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        self.buf.get((self.head + index) % self.cap)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untyped_ring_push_pop_and_bounds() {
        let mut ring = Ring::new(2);
        assert_eq!(ring.push(1), Ok(()));
        assert_eq!(ring.push(2), Ok(()));
        assert_eq!(ring.push(3), Err(PushError::Full));
        assert_eq!(ring.get(0), Some(&1));
        assert_eq!(ring.get(2), None);
        assert_eq!(ring.pop(), Some(1));
        assert_eq!(ring.push(3), Ok(()));
        assert_eq!(ring.to_vec(), vec![2, 3]);
    }
}