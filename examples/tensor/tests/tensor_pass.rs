//! Runtime and type-level integration tests for the compile-time layout and
//! raw-pointer storage tensor showcase. Uses only the `du-t3` facade plus the
//! example crate itself, and carries no crate-level lint allowances.

du_t3::setup!();
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::panic::{AssertUnwindSafe, catch_unwind};

use du_t3::std::{TBool, TNat, TOrdering, TVec};
use du_t3_example_tensor::*;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

/// Bound assertion helper: `I` is a bounded index of the dimension `B`.
fn assert_bound<I: DimIdx::AsTrait<S = B>, B: Size::AsTrait>() {}

type One = Size::lit!(1);
type Two = Size::lit!(2);
type Three = Size::lit!(3);
type Four = Size::lit!(4);
type Five = Size::lit!(5);
type Six = Size::lit!(6);

type L23 = Contiguous::Call<Shape2<Two, Three>>;
type L23T = TensorLayout::Transpose::Call<TNat::lit!(2), L23>;

#[test]
fn pointer_sized_runtime_representations() {
    assert_eq!(size_of::<Buffer<Six, f32>>(), size_of::<*mut f32>());
    assert_eq!(size_of::<BufferRef<'_, Six, f32>>(), size_of::<*const f32>());
    assert_eq!(size_of::<Buffer<Six, u64>>(), size_of::<*mut u64>());
    assert_eq!(size_of::<SafeIndex<Six>>(), size_of::<usize>());
    assert_eq!(size_of::<SafeAxisIdx<Two>>(), size_of::<usize>());

    assert_eq!(
        size_of::<ContiguousTensor<Shape2<Two, Three>>>(),
        size_of::<*mut f32>()
    );
    assert_eq!(
        size_of::<ContiguousTensor<Shape3<Two, Three, Four>>>(),
        size_of::<*mut f32>()
    );
    assert_eq!(
        size_of::<Tensor<TNat::lit!(2), L23, Six>>(),
        size_of::<*mut f32>()
    );
    assert_eq!(
        size_of::<BorrowedTensor<'_, TNat::lit!(2), L23T, Six>>(),
        size_of::<*mut f32>()
    );
}

#[test]
fn type_level_size_index_and_layout_algebra() {
    assert_defeq::<Size::ToNat::Call<One>, TNat::lit!(1)>();
    assert_defeq::<Size::ToNat::Call<Four>, TNat::lit!(4)>();
    assert_defeq::<Size::Pred::Call<One>, TNat::Zero>();
    assert_defeq::<Size::Pred::Call<Four>, TNat::lit!(3)>();
    assert_defeq::<Size::Add::Call<Two, Three>, Five>();
    assert_defeq::<Size::Mul::Call<Two, Three>, Six>();
    assert_defeq::<Size::Compare::Call<Two, Three>, TOrdering::Less>();
    assert_defeq::<Size::Compare::Call<Three, Three>, TOrdering::Equal>();
    assert_defeq::<Size::Compare::Call<Four, Three>, TOrdering::Greater>();
    assert_defeq::<Size::EqSize::Call<Three, Three>, TBool::True>();
    assert_defeq::<Size::EqSize::Call<Two, Three>, TBool::False>();

    assert_defeq::<Size::Le::Call<Two, Six>, TBool::True>();
    assert_defeq::<Size::Le::Call<Six, Six>, TBool::True>();
    assert_defeq::<Size::Le::Call<Six, Two>, TBool::False>();
    assert_defeq::<Size::SubLe::Call<Six, Two>, TNat::lit!(4)>();
    assert_defeq::<Size::SubLe::Call<Six, Six>, TNat::Zero>();
    assert_defeq::<Size::SubLe::Call<Two, Six>, TNat::Zero>();
    assert_defeq::<NatSuccToSize::Call<TNat::Zero>, One>();
    assert_defeq::<NatSuccToSize::Call<TNat::lit!(5)>, Six>();

    assert_eq!(<Size::ToUSize::Call<Six> as USize::AsTrait>::SIZE, 6);
    assert_eq!(<NatToUSize::Call<TNat::lit!(0)> as USize::AsTrait>::SIZE, 0);
    assert_eq!(<NatToUSize::Call<TNat::lit!(7)> as USize::AsTrait>::SIZE, 7);
    assert_eq!(len_of::<Six>(), 6);
    assert_eq!(len_of::<One>(), 1);

    assert_defeq::<DimIdx::ToNat::Call<DimIdx::lit!(0 below 3)>, TNat::lit!(0)>();
    assert_defeq::<DimIdx::ToNat::Call<DimIdx::lit!(2 below 3)>, TNat::lit!(2)>();
    assert_eq!(idx_of::<DimIdx::lit!(2 below 3)>(), 2);
    assert_eq!(idx_of::<DimIdx::lit!(0 below 3)>(), 0);
    assert_eq!(
        <DimIdx::ToUSize::Call<DimIdx::lit!(2 below 3)> as USize::AsTrait>::SIZE,
        2
    );

    type S234 = Shape3<Two, Three, Four>;
    assert_defeq::<ShapeNumel::Call<S234>, Size::lit!(24)>();
    assert_defeq::<
        RowMajorStrides::Call<S234>,
        TVec::lit![TNat::AsType; TNat::lit!(12), TNat::lit!(4), TNat::lit!(1)],
    >();

    type LRow1 = SliceAxis0::Call<TNat::lit!(1), L23, DimIdx::lit!(1 below 2)>;
    type LBcast = TensorLayout::BroadcastPrepend::Call<
        TNat::lit!(1),
        Contiguous::Call<Shape1<Three>>,
        Five,
    >;

    assert_defeq::<TensorLayout::Numel::Call<TNat::lit!(2), L23>, Six>();
    assert_defeq::<TensorLayout::Cosize::Call<TNat::lit!(2), L23>, Six>();
    assert_defeq::<TensorLayout::IsContiguous::Call<TNat::lit!(2), L23>, TBool::True>();

    assert_defeq::<TensorLayout::Numel::Call<TNat::lit!(2), L23T>, Six>();
    assert_defeq::<TensorLayout::Cosize::Call<TNat::lit!(2), L23T>, Six>();
    assert_defeq::<TensorLayout::IsContiguous::Call<TNat::lit!(2), L23T>, TBool::False>();

    assert_defeq::<TensorLayout::Numel::Call<TNat::lit!(1), LRow1>, Three>();
    assert_defeq::<TensorLayout::Cosize::Call<TNat::lit!(1), LRow1>, Six>();
    assert_defeq::<TensorLayout::IsContiguous::Call<TNat::lit!(1), LRow1>, TBool::False>();

    assert_defeq::<TensorLayout::Numel::Call<TNat::lit!(2), LBcast>, Size::lit!(15)>();
    assert_defeq::<TensorLayout::Cosize::Call<TNat::lit!(2), LBcast>, Three>();
    assert_defeq::<TensorLayout::IsContiguous::Call<TNat::lit!(2), LBcast>, TBool::False>();

    assert_defeq::<RowExtent::Call<L23>, Two>();
    assert_defeq::<RowExtent::Call<L23T>, Three>();
    assert_defeq::<ColExtent::Call<L23>, Three>();
    assert_defeq::<ColExtent::Call<L23T>, Two>();

    assert_defeq::<
        CoordToFlat::Call<TNat::lit!(2), L23, Coord::lit![1 below 2, 2 below 3]>,
        TNat::lit!(5),
    >();
    assert_defeq::<
        CoordToFlat::Call<TNat::lit!(2), L23T, Coord::lit![1 below 3, 1 below 2]>,
        TNat::lit!(4),
    >();
    assert_defeq::<
        CoordToFlat::Call<TNat::lit!(1), LRow1, Coord::lit![2 below 3]>,
        TNat::lit!(5),
    >();
    assert_defeq::<
        CoordToFlat::Call<TNat::lit!(2), LBcast, Coord::lit![4 below 5, 2 below 3]>,
        TNat::lit!(2),
    >();
}

#[test]
fn constructive_flat_index_is_a_bounded_index_of_the_storage_length() {
    type IdxContig = CoordToFlatIdx::Call<
        TNat::lit!(2),
        L23,
        Six,
        Coord::lit![1 below 2, 2 below 3],
    >;
    assert_defeq::<DimIdx::ToNat::Call<IdxContig>, TNat::lit!(5)>();
    assert_defeq::<IdxContig, DimIdx::lit!(5 below 6)>();
    assert_bound::<IdxContig, Six>();
    assert_eq!(idx_of::<IdxContig>(), 5);
    assert_eq!(SafeIndex::<Six>::from_dim_idx::<IdxContig>().as_usize(), 5);

    type IdxTransposed = CoordToFlatIdx::Call<
        TNat::lit!(2),
        L23T,
        Six,
        Coord::lit![1 below 3, 1 below 2],
    >;
    assert_defeq::<DimIdx::ToNat::Call<IdxTransposed>, TNat::lit!(4)>();
    assert_bound::<IdxTransposed, Six>();
    assert_eq!(idx_of::<IdxTransposed>(), 4);

    type LRow1 = SliceAxis0::Call<TNat::lit!(1), L23, DimIdx::lit!(1 below 2)>;
    type IdxSliced =
        CoordToFlatIdx::Call<TNat::lit!(1), LRow1, Six, Coord::lit![2 below 3]>;
    assert_defeq::<DimIdx::ToNat::Call<IdxSliced>, TNat::lit!(5)>();
    assert_bound::<IdxSliced, Six>();

    type LBcast = TensorLayout::BroadcastPrepend::Call<
        TNat::lit!(1),
        Contiguous::Call<Shape1<Three>>,
        Five,
    >;
    type IdxBcast =
        CoordToFlatIdx::Call<TNat::lit!(2), LBcast, Three, Coord::lit![4 below 5, 2 below 3]>;
    assert_defeq::<DimIdx::ToNat::Call<IdxBcast>, TNat::lit!(2)>();
    assert_bound::<IdxBcast, Three>();

    type Scalar = CoordToFlatIdx::Call<
        TNat::Zero,
        SliceAxis0::Call<TNat::Zero, LRow1, DimIdx::lit!(2 below 3)>,
        Six,
        Coord::lit![],
    >;
    assert_defeq::<DimIdx::ToNat::Call<Scalar>, TNat::lit!(5)>();
    assert_bound::<Scalar, Six>();
}

#[test]
fn safe_index_literals_and_span_iteration() {
    let buf = Buffer::<Six, f32>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
        .expect("six elements fit Six");

    assert_eq!(buf[safe_idx!(0 below 6)], 1.0);
    assert_eq!(buf[safe_idx!(2 below 6)], 3.0);
    assert_eq!(buf[safe_idx!(5 below 6)], 6.0);
    assert_eq!(safe_idx!(4 below 6).as_usize(), 4);

    let run = Span::<DimIdx::lit!(2 below 6), DimIdx::lit!(4 below 6), Six>::new();
    assert_eq!(run.len(), 3);
    assert_eq!(
        run.map(|idx| buf[idx]).collect::<Vec<_>>(),
        vec![3.0, 4.0, 5.0]
    );

    let singleton = Span::<DimIdx::lit!(3 below 6), DimIdx::lit!(3 below 6), Six>::new();
    assert_eq!(
        singleton.map(|idx| buf[idx]).collect::<Vec<_>>(),
        vec![4.0]
    );

    let whole = Span::<DimIdx::lit!(0 below 6), DimIdx::lit!(5 below 6), Six>::new();
    assert_eq!(whole.len(), 6);
    assert_eq!(
        whole.map(SafeIndex::as_usize).sum::<usize>(),
        0 + 1 + 2 + 3 + 4 + 5
    );

    let axes: Vec<usize> = DimSpan::<Three>::new().map(SafeAxisIdx::as_usize).collect();
    assert_eq!(axes, vec![0, 1, 2]);
    assert_eq!(DimSpan::<Three>::new().len(), 3);
}

#[test]
fn layout_spans_walk_every_logical_coordinate() {
    let a = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .expect("six elements fit [2, 3]");

    let contiguous: Vec<usize> = a.layout_span().map(SafeIndex::as_usize).collect();
    assert_eq!(contiguous, vec![0, 1, 2, 3, 4, 5]);

    let tr = a.transpose();
    let transposed: Vec<usize> = tr.layout_span().map(SafeIndex::as_usize).collect();
    assert_eq!(transposed, vec![0, 3, 1, 4, 2, 5]);
    let transposed_values: Vec<f32> = tr.layout_span().map(|idx| tr[idx]).collect();
    assert_eq!(transposed_values, vec![1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);

    let row0 = a.slice_axis0::<DimIdx::lit!(0 below 2)>();
    let row0_idx: Vec<usize> = row0.layout_span().map(SafeIndex::as_usize).collect();
    assert_eq!(row0_idx, vec![0, 1, 2]);

    let axes: Vec<usize> = DimSpan::<Two>::new().map(SafeAxisIdx::as_usize).collect();
    assert_eq!(axes, vec![0, 1]);
}

#[test]
fn axis_spans_yield_rows_and_columns() {
    let a = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .expect("six elements fit [2, 3]");

    let rows: Vec<SafeAxisIdx<Two>> = DimSpan::<Two>::new().collect();
    let cols: Vec<SafeAxisIdx<Three>> = DimSpan::<Three>::new().collect();

    let first_row: Vec<f32> = a.row_span(rows[0]).map(|idx| a[idx]).collect();
    assert_eq!(first_row, vec![1.0, 2.0, 3.0]);
    let second_row: Vec<f32> = a.row_span(rows[1]).map(|idx| a[idx]).collect();
    assert_eq!(second_row, vec![4.0, 5.0, 6.0]);

    let typed_row: Vec<usize> = AxisSpan::<Six>::row::<Two, Three, L23>(rows[1])
        .map(SafeIndex::as_usize)
        .collect();
    assert_eq!(typed_row, vec![3, 4, 5]);

    let middle_col: Vec<f32> = a.col_span(cols[1]).map(|idx| a[idx]).collect();
    assert_eq!(middle_col, vec![2.0, 5.0]);

    let tr = a.transpose();
    let tr_cols: Vec<SafeAxisIdx<Two>> = DimSpan::<Two>::new().collect();
    let transposed_col: Vec<f32> = tr.col_span(tr_cols[1]).map(|idx| tr[idx]).collect();
    assert_eq!(transposed_col, vec![4.0, 5.0, 6.0]);

    let typed_col: Vec<usize> = AxisSpan::<Six>::col::<Three, Two, L23T>(tr_cols[0])
        .map(SafeIndex::as_usize)
        .collect();
    assert_eq!(typed_col, vec![0, 1, 2]);
}

#[test]
fn unchecked_compile_time_indexing_and_zero_copy_views() {
    let mut t = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .expect("six elements fit [2, 3]");

    assert_eq!(*t.get::<Coord::lit![0 below 2, 0 below 3]>(), 1.0);
    assert_eq!(*t.get::<Coord::lit![0 below 2, 2 below 3]>(), 3.0);
    assert_eq!(*t.get::<Coord::lit![1 below 2, 1 below 3]>(), 5.0);

    let spelled = t.index_of::<Coord::lit![1 below 2, 1 below 3]>();
    assert_eq!(t[spelled], 5.0);
    assert_eq!(t[safe_idx!(4 below 6)], 5.0);

    *t.get_mut::<Coord::lit![1 below 2, 1 below 3]>() = 50.0;
    assert_eq!(*t.get::<Coord::lit![1 below 2, 1 below 3]>(), 50.0);
    let spelled = t.index_of::<Coord::lit![1 below 2, 1 below 3]>();
    t[spelled] = 60.0;
    assert_eq!(*t.get::<Coord::lit![1 below 2, 1 below 3]>(), 60.0);
    t[spelled] = 50.0;

    let orig_ptr = t.as_ptr();

    let borrowed = t.as_borrowed();
    assert!(ptr::eq(orig_ptr, borrowed.as_ptr()));
    assert_eq!(*borrowed.get::<Coord::lit![1 below 2, 1 below 3]>(), 50.0);
    assert_eq!(borrowed.buffer_len(), 6);
    assert_eq!(borrowed.sum(), 1.0 + 2.0 + 3.0 + 4.0 + 50.0 + 6.0);

    let tr = t.transpose();
    assert!(ptr::eq(orig_ptr, tr.as_ptr()));
    assert_eq!(*tr.get::<Coord::lit![0 below 3, 1 below 2]>(), 4.0);
    assert_eq!(*tr.get::<Coord::lit![1 below 3, 1 below 2]>(), 50.0);
    assert_eq!(*tr.get::<Coord::lit![2 below 3, 0 below 2]>(), 3.0);

    let double_tr = tr.transpose();
    assert!(ptr::eq(orig_ptr, double_tr.as_ptr()));
    assert_eq!(*double_tr.get::<Coord::lit![1 below 2, 1 below 3]>(), 50.0);

    let row1 = t.slice_axis0::<DimIdx::lit!(1 below 2)>();
    assert!(ptr::eq(orig_ptr, row1.as_ptr()));
    assert_eq!(*row1.get::<Coord::lit![0 below 3]>(), 4.0);
    assert_eq!(*row1.get::<Coord::lit![1 below 3]>(), 50.0);
    assert_eq!(*row1.get::<Coord::lit![2 below 3]>(), 6.0);

    let scalar = row1.slice_axis0::<DimIdx::lit!(2 below 3)>();
    assert!(ptr::eq(orig_ptr, scalar.as_ptr()));
    assert_eq!(*scalar.get::<Coord::lit![]>(), 6.0);

    let bcast = row1.broadcast_prepend::<Four>();
    assert!(ptr::eq(orig_ptr, bcast.as_ptr()));
    assert_eq!(*bcast.get::<Coord::lit![0 below 4, 1 below 3]>(), 50.0);
    assert_eq!(*bcast.get::<Coord::lit![3 below 4, 1 below 3]>(), 50.0);

    let reshaped = t.reshape::<TNat::lit!(2), Shape2<Three, Two>>();
    assert!(ptr::eq(orig_ptr, reshaped.as_ptr()));
    assert_eq!(*reshaped.get::<Coord::lit![0 below 3, 1 below 2]>(), 2.0);
    assert_eq!(*reshaped.get::<Coord::lit![2 below 3, 0 below 2]>(), 50.0);

    let flat = reshaped.reshape::<TNat::lit!(1), Shape1<Six>>();
    assert!(ptr::eq(orig_ptr, flat.as_ptr()));
    assert_eq!(*flat.get::<Coord::lit![4 below 6]>(), 50.0);

    let owned = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .unwrap();
    let moved = owned.into_transposed();
    assert_eq!(*moved.get::<Coord::lit![2 below 3, 1 below 2]>(), 6.0);
    assert_eq!(*moved.get::<Coord::lit![0 below 3, 1 below 2]>(), 4.0);
}

#[test]
fn strided_to_contiguous_add_and_matmul() {
    let a = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .unwrap();
    let b = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        10.0, 20.0, 30.0, 40.0, 50.0, 60.0,
    ])
    .unwrap();

    let tr_mat = to_contiguous(&a.transpose());
    assert_eq!(tr_mat.as_slice(), &[1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);

    let row1_mat = to_contiguous(&a.slice_axis0::<DimIdx::lit!(1 below 2)>());
    assert_eq!(row1_mat.as_slice(), &[4.0, 5.0, 6.0]);

    let bias = ContiguousTensor::<Shape1<Two>>::from_slice(&[100.0, 200.0]).unwrap();
    let bcast_plus_tr = add(&bias.broadcast_prepend::<Three>(), &a.transpose());
    assert_eq!(
        bcast_plus_tr.as_slice(),
        &[101.0, 204.0, 102.0, 205.0, 103.0, 206.0]
    );

    let ab_t = matmul(&a, &b.transpose());
    assert_eq!(ab_t.as_slice(), &[140.0, 320.0, 320.0, 770.0]);

    let c = ContiguousTensor::<Shape2<Three, Two>>::from_vec(vec![
        7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
    ])
    .unwrap();
    let ac = matmul(&a, &c);
    assert_eq!(ac.as_slice(), &[58.0, 64.0, 139.0, 154.0]);

    let tr_a = a.transpose();
    let tr_tr = matmul(&tr_a, &a);
    assert_eq!(
        tr_tr.as_slice(),
        &[17.0, 22.0, 27.0, 22.0, 29.0, 36.0, 27.0, 36.0, 45.0]
    );

    let err = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![1.0, 2.0]).unwrap_err();
    assert!(err.contains("expects 6 elements"));
}

#[test]
fn logical_equality_never_compares_whole_backing_storages() {
    let a = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .unwrap();

    let tr = a.transpose();
    let borrowed = a.as_borrowed();
    let tr_again = borrowed.transpose();
    assert_eq!(tr, tr_again);

    let row0 = a.slice_axis0::<DimIdx::lit!(0 below 2)>();
    assert_eq!(row0.as_slice(), a.as_slice());
    assert_eq!(row0.buffer_len(), a.buffer_len());
    assert_ne!(
        to_contiguous(&row0).as_slice(),
        to_contiguous(&a).as_slice()
    );
}

#[test]
fn heterogeneous_storage_dispatch() {
    let owned = Buffer::<Six, f32>::from_fn(|i| (i as f32) + 1.0);
    let other = Buffer::<Six, f32>::from_fn(|i| (i as f32) * 10.0);
    let borrowed = other.as_ref();

    let storages: Vec<Box<dyn BufferStorage::AsDynTrait<Six>>> = vec![
        Box::new(BufferStorage::Data::new(owned)),
        Box::new(BufferStorage::Data::new(borrowed)),
    ];

    assert_eq!(storages[0].len(), 6);
    assert_eq!(storages[0].sum(), 21.0);
    assert_eq!(storages[0].as_slice()[5], 6.0);
    assert_eq!(*storages[0].get_idx(safe_idx!(2 below 6)), 3.0);
    assert_eq!(storages[1].len(), 6);
    assert_eq!(storages[1].sum(), 150.0);
    assert_eq!(storages[1].as_slice()[5], 50.0);
    assert_eq!(*storages[1].get_idx(safe_idx!(5 below 6)), 50.0);
}

#[test]
fn tensor_storage_is_dyn_inspectable() {
    let t = ContiguousTensor::<Shape2<Two, Three>>::from_fn(|i| i as f32);

    fn inspect<N: Size::AsTrait>(storage: &dyn BufferStorage::AsDynTrait<N>) -> (usize, f32) {
        (storage.len(), storage.sum())
    }

    assert_eq!(inspect(t.as_dyn()), (6, 15.0));
    assert_eq!(t.as_dyn().as_slice()[4], 4.0);
    assert_eq!(t.as_dyn().as_ptr(), t.as_ptr());
    assert_eq!(*t.as_dyn().get_idx(safe_idx!(4 below 6)), 4.0);
}

#[test]
fn buffer_drop_count_panic_safety_and_zst() {
    static DROPS: AtomicUsize = AtomicUsize::new(0);

    struct Tracked(usize);

    impl Drop for Tracked {
        fn drop(&mut self) {
            DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    DROPS.store(0, Ordering::SeqCst);
    {
        let buf = Buffer::<Five, Tracked>::from_fn(Tracked);
        assert_eq!(buf.len(), 5);
        assert!(!buf.is_empty());
        assert_eq!(buf.get::<DimIdx::lit!(3 below 5)>().0, 3);
        assert_eq!(buf[safe_idx!(3 below 5)].0, 3);
        assert_eq!(DROPS.load(Ordering::SeqCst), 0);
    }
    assert_eq!(DROPS.load(Ordering::SeqCst), 5);

    DROPS.store(0, Ordering::SeqCst);
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _buf = Buffer::<Five, Tracked>::from_fn(|i| {
            if i == 3 {
                panic!("simulated failure partway through Buffer::from_fn");
            }
            Tracked(i)
        });
    }));
    assert!(panicked.is_err());
    assert_eq!(DROPS.load(Ordering::SeqCst), 3);

    let zst_buf = Buffer::<Five, ()>::filled(());
    assert_eq!(zst_buf.len(), 5);
    assert_eq!(*zst_buf.get::<DimIdx::lit!(4 below 5)>(), ());
    assert_eq!(zst_buf[safe_idx!(4 below 5)], ());
}

#[test]
fn borrowed_storage_is_a_copy_handle_over_the_same_elements() {
    let buf = Buffer::<Four, f32>::from_slice(&[1.0, 2.0, 3.0, 4.0]).unwrap();
    let borrowed = buf.as_ref();
    let copied = borrowed;
    assert_eq!(borrowed.as_slice(), copied.as_slice());
    assert_eq!(*borrowed.get::<DimIdx::lit!(2 below 4)>(), 3.0);
    assert_eq!(borrowed[safe_idx!(1 below 4)], 2.0);
    assert_eq!(borrowed.len(), 4);
    assert!(ptr::eq(buf.as_ptr(), borrowed.as_ptr()));
}
