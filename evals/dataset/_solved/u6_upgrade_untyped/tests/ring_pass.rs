//! Typed ring-buffer contract tests.

du_t3::setup!();
use du_t3::std::{TFin, TNat};
use du_t3_ds_u6_upgrade_untyped::Ring;

type Cap3 = TNat::lit!(3);
type Empty = Ring<i32, Cap3, TNat::Zero>;
type One = Ring<i32, Cap3, TNat::lit!(1)>;
type Two = Ring<i32, Cap3, TNat::lit!(2)>;
type Three = Ring<i32, Cap3, TNat::lit!(3)>;

#[test]
fn fifo_order_and_wraparound() {
    let r0: Empty = Empty::new();
    assert!(r0.is_empty());
    let r1: One = r0.push(10);
    let r2: Two = r1.push(20);
    let r3: Three = r2.push(30);
    assert!(r3.is_full());
    assert_eq!(r3.to_vec(), vec![10, 20, 30]);

    let (first, r2_after): (i32, Two) = r3.pop();
    assert_eq!(first, 10);
    assert_eq!(r2_after.to_vec(), vec![20, 30]);

    let r3_again: Three = r2_after.push(40);
    assert_eq!(r3_again.to_vec(), vec![20, 30, 40]);
    assert_eq!(*r3_again.front(), 20);
}

#[test]
fn bounded_indexing_and_capacity() {
    let ring = Ring::<i32, Cap3, TNat::Zero>::new().push(7).push(8);
    assert_eq!(ring.capacity(), 3);
    assert_eq!(ring.len(), 2);
    assert_eq!(*ring.get::<TFin::lit!(0 below 2)>(), 7);
    assert_eq!(*ring.get::<TFin::lit!(1 below 2)>(), 8);
}