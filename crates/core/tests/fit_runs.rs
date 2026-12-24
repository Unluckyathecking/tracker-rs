//! Curves through points followed from more than one click.

use std::time::Instant;
use tracker_core::fit::{Datum, FitError, Model, fit, fit_runs};
use tracker_core::synth::Noise;

const SIGMA: f64 = 0.002;

/// Points every thirtieth of a second from one frame to another, off by `step`.
fn run(
    frames: std::ops::Range<u32>,
    step: f64,
    rng: &mut Noise,
    curve: impl Fn(f64) -> f64,
) -> Vec<Datum> {
    frames
        .map(|i| {
            let time = f64::from(i) / 30.0;
            Datum {
                time,
                value: curve(time) + step + SIGMA * rng.gaussian(),
                sigma: SIGMA,
            }
        })
        .collect()
}

fn throw(t: f64) -> f64 {
    0.2 + 4.0 * t - 9.81 * t * t / 2.0
}

/// Offsets written out as parameters of their own, solved exactly.
fn with_offsets(runs: &[Vec<Datum>]) -> (f64, f64) {
    use nalgebra::{DMatrix, DVector};
    let points: Vec<(usize, Datum)> = runs
        .iter()
        .enumerate()
        .flat_map(|(k, run)| run.iter().map(move |d| (k, *d)))
        .collect();
    let a = DMatrix::from_fn(points.len(), 2 + runs.len(), |i, j| {
        let (k, d) = points[i];
        let shape = match j {
            0 => 1.0,
            1 => d.time,
            2 => d.time * d.time / 2.0,
            _ => f64::from(u8::from(k == j - 2)),
        };
        shape / d.sigma
    });
    let b = DVector::from_fn(points.len(), |i, _| points[i].1.value / points[i].1.sigma);
    let cov = (a.transpose() * &a).try_inverse().unwrap();
    let best = &cov * a.transpose() * b;
    (best[2], cov[(2, 2)].sqrt())
}

#[test]
fn offsets_taken_out_give_what_solving_for_them_would() {
    let mut rng = Noise::new(1);
    let runs = [
        run(0..20, 0.0, &mut rng, throw),
        run(20..26, 0.3, &mut rng, throw),
        run(28..45, -0.1, &mut rng, throw),
    ];
    let (a, sigma) = with_offsets(&runs);
    let found = fit_runs(Model::Parabola, &runs, 0.0).unwrap();
    assert!((found.parameters[2].value - a).abs() < 1e-7);
    // Whichever run is the reference, the acceleration is the same.
    let [first, second, third] = &runs;
    let turned = fit_runs(Model::Parabola, &[third, first, second], 0.0).unwrap();
    for k in [1, 2] {
        let (p, q) = (found.parameters[k], turned.parameters[k]);
        assert!((p.value - q.value).abs() < 1e-7, "{p:?} {q:?}");
        assert!((p.sigma / q.sigma - 1.0).abs() < 1e-5, "{p:?} {q:?}");
    }
    assert!((found.rms - turned.rms).abs() < 1e-9);
    assert!(found.rms < 1.5 * SIGMA);
    // The noise judged from the scatter is close to the real one here.
    assert!((found.parameters[2].sigma / sigma - 1.0).abs() < 0.35);
}

#[test]
fn time_can_count_from_anywhere() {
    let mut rng = Noise::new(2);
    let curves: [(Model, &dyn Fn(f64) -> f64); 5] = [
        (Model::Line, &|t| 0.2 + 1.5 * t),
        (Model::Parabola, &throw),
        (Model::Sine, &|t| 0.1 + 0.3 * (4.0 * t + 1.0).sin()),
        (Model::DampedSine, &|t| {
            0.1 + 0.3 * (-0.4 * t).exp() * (6.0 * t + 1.0).sin()
        }),
        (Model::Exponential, &|t| 1.0 - 0.8 * (-1.1 * t).exp()),
    ];
    for (model, curve) in curves {
        // The points begin two seconds after time zero.
        let points = run(60..150, 0.0, &mut rng, curve);
        let near = fit(model, &points).unwrap();
        let far = fit_runs(model, &[&points], 0.0).unwrap();
        assert_eq!((near.start, far.start), (2.0, 0.0));
        for t in [2.0, 2.7, 4.9] {
            assert!((near.at(t) - far.at(t)).abs() < 1e-9, "{model:?}");
            assert!((far.at(t) - curve(t)).abs() < 0.01, "{model:?}");
        }
    }
    // What a straight line's start and slope must come to, worked out by hand.
    let points = run(60..150, 0.0, &mut rng, |t| 0.2 + 1.5 * t);
    let line = fit_runs(Model::Line, &[&points], 0.0).unwrap();
    let mean = points.iter().map(|d| d.time).sum::<f64>() / 90.0;
    let spread: f64 = points.iter().map(|d| (d.time - mean).powi(2)).sum();
    let expected = (1.0 / 90.0 + mean * mean / spread).sqrt() / spread.powf(-0.5);
    let [start, speed] = [0, 1].map(|k| line.parameters[k].sigma);
    assert!((start / speed / expected - 1.0).abs() < 1e-5);
}

#[test]
fn a_swing_is_found_across_a_large_step() {
    let mut rng = Noise::new(3);
    let swing = |t: f64| 0.05 * (std::f64::consts::TAU * t / 0.9).sin();
    let runs = [
        run(0..70, 0.0, &mut rng, swing),
        run(70..130, 0.4, &mut rng, swing),
    ];
    let period = fit_runs(Model::Sine, &runs, 0.0).unwrap().parameters[3];
    assert!((period.value - 0.9).abs() < 0.005, "{period:?}");
}

#[test]
fn runs_that_say_nothing_are_not_counted() {
    let mut rng = Noise::new(4);
    let long = run(0..20, 0.0, &mut rng, throw);
    let lone = |k: u32| run(k..k + 1, 0.0, &mut Noise::new(9), throw);
    let alone = fit_runs(Model::Parabola, std::slice::from_ref(&long), 0.0).unwrap();
    let more = fit_runs(Model::Parabola, &[long, lone(30), lone(31)], 0.0).unwrap();
    assert_eq!(alone, more);
    let few = fit_runs(Model::Parabola, &[lone(0), lone(1), lone(2)], 0.0);
    assert_eq!(few, Err(FitError::TooFewPoints(4)));
    let none: [Vec<Datum>; 0] = [];
    assert!(fit_runs(Model::Line, &none, 0.0).is_err());
    // Four points, and three parameters with an offset.
    let pairs = [0, 2].map(|k| run(k..k + 2, 0.0, &mut rng, throw));
    assert_eq!(
        fit_runs(Model::Parabola, &pairs, 0.0),
        Err(FitError::TooFewPoints(5))
    );
}

#[test]
fn thousands_of_runs_take_no_longer_than_one() {
    let mut rng = Noise::new(5);
    let runs: Vec<Vec<Datum>> = (0..20_000)
        .map(|k| run(2 * k..2 * k + 2, 0.1, &mut rng, throw))
        .collect();
    let began = Instant::now();
    let found = fit_runs(Model::Parabola, &runs, 0.0).unwrap().parameters[2];
    println!("20,000 runs in {:.2} s", began.elapsed().as_secs_f64());
    assert!((found.value + 9.81).abs() < 0.01, "{found:?}");
    assert!(began.elapsed().as_secs() < 20);
}

#[test]
fn the_order_of_the_points_makes_no_difference() {
    let mut rng = Noise::new(6);
    let swing = |t: f64| 0.1 * (std::f64::consts::TAU * t / 0.7).sin();
    let points = run(0..90, 0.0, &mut rng, swing);
    // Every seventh in turn, so that neighbours in time are far apart.
    let mixed: Vec<Datum> = (0..90).map(|i| points[(7 * i) % 90]).collect();
    for model in Model::ALL {
        assert_eq!(fit(model, &mixed), fit(model, &points), "{model:?}");
    }
    let period = fit(Model::Sine, &mixed).unwrap().parameters[3];
    assert!((period.value - 0.7).abs() < 0.005, "{period:?}");
}

#[test]
fn the_unit_of_length_makes_no_difference() {
    let mut rng = Noise::new(7);
    let points = run(0..90, 0.0, &mut rng, |t| {
        0.1 + 0.3 * (-0.4 * t).exp() * (6.0 * t + 1.0).sin()
    });
    for model in Model::ALL {
        let usual = fit(model, &points).unwrap();
        // Atoms, and planets.
        for unit in [1e-12, 1e12] {
            let scaled: Vec<Datum> = points
                .iter()
                .map(|d| Datum {
                    value: d.value * unit,
                    sigma: d.sigma * unit,
                    ..*d
                })
                .collect();
            let found = fit(model, &scaled).unwrap();
            let powers = model.parameters().iter().map(|(_, length, _)| *length);
            for ((p, q), length) in usual.parameters.iter().zip(&found.parameters).zip(powers) {
                let k = unit.powi(length);
                let off = (q.value / k - p.value).abs() / p.sigma;
                assert!(off < 0.01, "{model:?} in {unit}: {p:?} {q:?}");
                assert!((q.sigma / k / p.sigma - 1.0).abs() < 0.01, "{model:?}");
            }
        }
    }
}
