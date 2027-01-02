use lim_motion::{Mapping, MappingOp::*, TweenCurve};

#[test]
fn shared_inputs_drive_curves_and_piecewise_outputs() {
    let m = Mapping::new(
        1,
        Box::new([
            Input(0),
            Constant(-2.),
            Constant(6.),
            Curve(0, TweenCurve::Smooth),
            Lerp(1, 2, 3),
            Stops(0, Box::new([[0., 0.], [0.25, 1.], [1., 2.]])),
            Mul(4, 5),
            Round(1),
        ]),
        Box::new([4, 5, 6, 7]),
    )
    .unwrap();
    let mut scratch = vec![0.; m.scratch_len()];
    let mut out = [0.; 4];
    for (t, a, b) in [(0., -2., 0.), (0.25, -0.75, 1.), (1., 6., 2.)] {
        m.eval(&[t], &mut scratch, &mut out).unwrap();
        assert_eq!(out, [a, b, a * b, -2.]);
    }
}

#[test]
fn invalid_ops_and_partial_publication_are_rejected() {
    for op in [
        Input(1),
        Abs(0),
        Constant(f64::INFINITY),
        Stops(0, Box::new([[1., 2.], [1., 3.]])),
    ] {
        assert!(Mapping::new(1, Box::new([op]), Box::new([0])).is_err());
    }
    let m = Mapping::new(
        1,
        Box::new([Input(0), Constant(1.), Div(1, 0)]),
        Box::new([1, 2]),
    )
    .unwrap();
    let mut out = [7., 8.];
    for bad in [0., f64::NAN] {
        assert!(m.eval(&[bad], &mut [0.; 3], &mut out).is_err());
        assert_eq!(out, [7., 8.]);
    }
    assert!(m.eval(&[1.], &mut [0.; 2], &mut out).is_err());
}
