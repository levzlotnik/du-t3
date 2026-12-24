//! Numerical and shape tests for the typed signal pipeline.

du_t3::setup!();
use du_t3::std::TNat;
use du_t3_ds_u2_signal_pipeline::*;

type S2 = Signal1D<TNat::lit!(2)>;
type S3 = Signal1D<TNat::lit!(3)>;
type S5 = Signal1D<TNat::lit!(5)>;
type Conv5x3 = Conv1D<TNat::lit!(5), TNat::lit!(3), TNat::lit!(3)>;
type Pool5 = Downsample<TNat::lit!(5), TNat::lit!(2)>;
type Pool3 = Downsample<TNat::lit!(3), TNat::lit!(1)>;
type Pipeline = Sequential<Conv5x3, Pool3>;

#[test]
fn convolution_matches_naive_math() {
    let input = S5::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0]);
    let layer = Conv5x3::new(vec![1.0, 0.0, -1.0]);
    let output = layer.forward(&input);
    assert_eq!(output.as_slice(), &[-2.0, -2.0, -2.0]);
}

#[test]
fn downsample_concat_and_split() {
    let input = S5::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0]);
    let pooled = Pool5::new().forward(&input);
    assert_eq!(pooled.as_slice(), &[1.5, 3.5]);

    let a = S2::from_vec(vec![1.0, 2.0]);
    let b = S3::from_vec(vec![3.0, 4.0, 5.0]);
    let joined: Signal1D<TNat::lit!(5)> = concat(&a, &b);
    assert_eq!(joined.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0]);

    let (left, right): (S2, S3) = split(&input);
    assert_eq!(left.as_slice(), &[1.0, 2.0]);
    assert_eq!(right.as_slice(), &[3.0, 4.0, 5.0]);
}

#[test]
fn sequential_composition_runs_end_to_end() {
    let input = S5::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0]);
    let pipeline = Pipeline::new(
        Conv5x3::new(vec![1.0, 0.0, -1.0]),
        Pool3::new(),
    );
    let output = pipeline.forward(&input);
    assert_eq!(output.as_slice(), &[-2.0]);
}