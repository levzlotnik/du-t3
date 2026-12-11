//! Runtime and type-level integration tests for the shape-checked tensor
//! showcase. Uses only the `du-t3` facade plus the example crate itself, and
//! carries no crate-level lint allowances.

du_t3::setup!();
use du_t3::std::{TBool, TList, TNat};
use du_t3_example_tensor::*;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

type One = TNat::lit!(1);
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Four = TNat::lit!(4);
type Six = TNat::lit!(6);

#[test]
fn type_level_shape_algebra() {
    assert_defeq::<Numel::Call<Shape2<Two, Three>>, Six>();
    assert_defeq::<Numel::Call<Shape3<Two, Three, Four>>, TNat::lit!(24)>();
    assert_defeq::<Numel::Call<TList::Nil<TNat::AsType>>, One>();

    assert_defeq::<Rank::Call<Shape1<Six>>, One>();
    assert_defeq::<Rank::Call<Shape2<Two, Three>>, Two>();
    assert_defeq::<Rank::Call<Shape3<Two, Three, Four>>, Three>();

    assert_defeq::<ShapeEq::Call<Shape2<Two, Three>, Shape2<Two, Three>>, TBool::True>();
    assert_defeq::<ShapeEq::Call<Shape2<Two, Three>, Shape2<Two, Four>>, TBool::False>();
    assert_defeq::<ShapeEq::Call<Shape2<Two, Three>, Shape1<Two>>, TBool::False>();
    assert_defeq::<ShapeEq::Call<Shape1<Two>, Shape1<Two>>, TBool::True>();
}

#[test]
fn zeros_and_from_vec() {
    let zeros = DenseTensor::<Shape2<Two, Three>>::zeros();
    assert_eq!(zeros.len(), 6);
    assert_eq!(zeros.as_slice(), &[0.0f32; 6]);

    let tensor = DenseTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .expect("six elements fit a [2, 3] tensor");
    assert_eq!(tensor.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    assert!(!tensor.is_empty());

    let error = match DenseTensor::<Shape2<Two, Three>>::from_vec(vec![1.0, 2.0]) {
        Ok(_) => panic!("two elements cannot fill a [2, 3] tensor"),
        Err(message) => message,
    };
    assert!(error.contains("expects 6 elements"));
}

#[test]
fn add_and_reshape() {
    let a = DenseTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .unwrap();
    let b = DenseTensor::<Shape2<Two, Three>>::from_vec(vec![
        10.0, 20.0, 30.0, 40.0, 50.0, 60.0,
    ])
    .unwrap();

    let sum = a.add(&b);
    assert_eq!(sum.as_slice(), &[11.0, 22.0, 33.0, 44.0, 55.0, 66.0]);

    let matrix = a.reshape::<Shape2<Three, Two>>();
    assert_eq!(matrix.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);

    let flat = matrix.reshape::<Shape1<Six>>();
    assert_eq!(flat.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);

    let cube = flat.reshape::<Shape3<One, Two, Three>>();
    assert_eq!(cube.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
}

#[test]
fn matmul_and_transpose() {
    let a = DenseTensor::<Shape2<Two, Three>>::from_vec(vec![
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0,
    ])
    .unwrap();
    let b = DenseTensor::<Shape2<Three, Two>>::from_vec(vec![
        7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
    ])
    .unwrap();

    let product: DenseTensor<Shape2<Two, Two>> = matmul(&a, &b);
    assert_eq!(product.as_slice(), &[58.0, 64.0, 139.0, 154.0]);

    let transposed: DenseTensor<Shape2<Three, Two>> = transpose(&a);
    assert_eq!(transposed.as_slice(), &[1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);

    let round_trip: DenseTensor<Shape2<Two, Three>> = transpose(&transposed);
    assert_eq!(round_trip.as_slice(), a.as_slice());
}

#[test]
fn tensor_buf_data_deref_and_default_sum() {
    use TensorBuf::AsTrait as _;

    let mut buffer: TensorBuf::Data<Shape2<Two, Three>, DenseStorage> =
        TensorBuf::Data::new(DenseStorage(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]));

    assert_eq!(buffer.len(), 6);
    assert_eq!(buffer.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    assert_eq!(buffer.sum(), 21.0);

    let storage: &DenseStorage = &buffer;
    assert_eq!(storage.0, vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);

    buffer.as_mut_slice()[0] = 10.0;
    {
        let storage_mut: &mut DenseStorage = &mut buffer;
        storage_mut.0[1] = 20.0;
    }
    assert_eq!(buffer.sum(), 48.0);
}

#[test]
fn heterogeneous_dyn_dispatch() {
    type Shape = Shape2<Two, Three>;
    let buffers: Vec<Box<dyn TensorBuf::AsDynTrait<Shape>>> = heterogeneous_buffers(
        DenseStorage(vec![1.0; 6]),
        ConstantStorage::filled(2.5, 6),
    );

    assert_eq!(buffers.len(), 2);
    assert_eq!(buffers[0].len(), 6);
    assert_eq!(buffers[0].sum(), 6.0);
    assert_eq!(buffers[1].len(), 6);
    assert_eq!(buffers[1].as_slice(), &[2.5f32; 6]);
    assert_eq!(buffers[1].sum(), 15.0);
}
