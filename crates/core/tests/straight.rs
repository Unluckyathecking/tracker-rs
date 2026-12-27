//! Straight lines through made-up points with errors along both axes, where the truth is
//! known.

use tracker_core::fit::{
    Common, Neighbours, Pair, Straight, StraightDoubt, StraightError, straight,
};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, differentiate};
use tracker_core::synth::Noise;

const GRADIENT: f64 = 1.5;
const INTERCEPT: f64 = 0.3;
const TRIALS: usize = 400;
/// Neighbours whose errors go together as much as those of a followed object may.
const LINK: f64 = 0.8;

/// Errors of size one, each going together with the one before.
fn errors(count: usize, link: f64, noise: &mut Noise) -> Vec<f64> {
    let mut error = noise.gaussian();
    let mut next = || {
        let now = error;
        error = link * error + (1.0 - link * link).sqrt() * noise.gaussian();
        now
    };
    (0..count).map(|_| next()).collect()
}

/// Points along the true line from x = 0 to x = 1.
fn points(count: usize, [along, up]: [f64; 2], link: f64, noise: &mut Noise) -> Vec<Pair> {
    let [of_x, of_y] = [0; 2].map(|_| errors(count, link, noise));
    let point = |k: usize| {
        let x = k as f64 / (count - 1) as f64;
        Pair {
            time: k as f64 / 30.0,
            x: Measured::new(x + along * of_x[k], along),
            y: Measured::new(INTERCEPT + GRADIENT * x + up * of_y[k], up),
        }
    };
    (0..count).map(point).collect()
}

fn fit(points: &[Pair]) -> Straight {
    straight(points, [Common::default(); 2], Neighbours::Separate).unwrap()
}

/// How often the 95 % intervals of the gradient and the intercept hold the truth, and the
/// mean gradient.
fn held(truth: [f64; 2], mut found: impl FnMut() -> Straight) -> ([f64; 2], f64) {
    let (mut held, mut sum) = ([0; 2], 0.0);
    for _ in 0..TRIALS {
        let line = found();
        sum += line.gradient.value;
        for (held, (number, truth)) in held
            .iter_mut()
            .zip([line.gradient, line.intercept].into_iter().zip(truth))
        {
            *held += usize::from((number.value - truth).abs() <= 1.96 * number.sigma);
        }
    }
    let part = held.map(|held| held as f64 / TRIALS as f64);
    (part, sum / TRIALS as f64)
}

fn close(a: f64, b: f64, part: f64) -> bool {
    (a - b).abs() <= part * a.abs().max(b.abs())
}

#[test]
fn intervals_hold_the_truth_with_errors_along_either_axis_or_both() {
    let mut noise = Noise::new(1);
    for count in [5, 12, 40, 150] {
        for sigmas in [[0.0, 0.05], [0.05, 0.0], [0.02, 0.05], [0.06, 0.02]] {
            let ([gradient, intercept], mean) = held([GRADIENT, INTERCEPT], || {
                fit(&points(count, sigmas, 0.0, &mut noise))
            });
            let of = format!("{count} points with {sigmas:?}: {gradient} {intercept} {mean}");
            assert!(gradient >= 0.91 && intercept >= 0.91, "{of}");
            assert!((mean - GRADIENT).abs() < 0.03, "{of}");
        }
    }
}

/// Without the errors along x the line would be too flat, by 1 / (1 + 0.1² / variance of x).
#[test]
fn errors_along_the_bottom_do_not_flatten_the_line() {
    let mut noise = Noise::new(2);
    let mut flat = 0.0;
    let (_, mean) = held([GRADIENT, INTERCEPT], || {
        let points = points(60, [0.1, 0.02], 0.0, &mut noise);
        let exact = |p: &Pair| Pair {
            x: Measured::new(p.x.value, 0.0),
            ..*p
        };
        let exact: Vec<Pair> = points.iter().map(exact).collect();
        flat += fit(&exact).gradient.value / TRIALS as f64;
        fit(&points)
    });
    assert!(flat < 0.93 * GRADIENT, "{flat}");
    assert!((mean - GRADIENT).abs() < 0.03, "{mean}");
}

#[test]
fn intervals_allow_for_neighbours_that_err_together() {
    let mut noise = Noise::new(3);
    for count in [12, 40, 150] {
        for sigmas in [[0.0, 0.05], [0.04, 0.05], [0.05, 0.02]] {
            let points = &mut || points(count, sigmas, LINK, &mut noise);
            let ([gradient, intercept], _) = held([GRADIENT, INTERCEPT], || {
                straight(&points(), [Common::default(); 2], Neighbours::Linked).unwrap()
            });
            let of = format!("{count} points with {sigmas:?}: {gradient} {intercept}");
            assert!(gradient >= 0.91 && intercept >= 0.91, "{of}");
        }
    }
}

/// A speed is worked out from the same marks as the place, so that their errors do have to do
/// with each other. Something slows down in proportion to how far it still has to go.
#[test]
fn intervals_hold_for_speed_against_place() {
    const FADING: f64 = -1.2;
    let mut noise = Noise::new(4);
    for count in [20, 60] {
        for sigma in [0.0005, 0.004] {
            let ([gradient, intercept], mean) = held([FADING, 0.0], || {
                let errors = errors(count, 0.5, &mut noise);
                let sample = |k: usize| {
                    let time = k as f64 / 30.0;
                    Sample {
                        time,
                        position: Point::new(0.0, (FADING * time).exp() + sigma * errors[k]),
                        cov: Cov2::round(sigma),
                    }
                };
                let samples: Vec<Sample> = (0..count).map(sample).collect();
                let states = differentiate(&samples, 7);
                let pairs = states.iter().map(|state| Pair {
                    time: state.time,
                    x: state.position.y,
                    y: state.velocity.unwrap().y,
                });
                let pairs: Vec<Pair> = pairs.collect();
                straight(&pairs, [Common::default(); 2], Neighbours::Linked).unwrap()
            });
            let of = format!("{count} points with {sigma}: {gradient} {intercept} {mean}");
            assert!(gradient >= 0.93 && intercept >= 0.93, "{of}");
            assert!((mean - FADING).abs() < 0.05, "{of}");
        }
    }
}

/// The length that was typed in is wrong by the same part for every point, and the click at
/// zero moves them all by the same amount.
#[test]
fn intervals_hold_what_all_points_share() {
    const SCALE: f64 = 0.03;
    const SHIFT: f64 = 0.04;
    let mut noise = Noise::new(5);
    let common = Common {
        scale: SCALE,
        shift: SHIFT,
        ..Common::default()
    };
    // Lengths against times, and against other lengths.
    for is_length in [false, true] {
        let along = if is_length { common } else { Common::default() };
        let (part, _) = held([GRADIENT, INTERCEPT], || {
            let by = 1.0 + SCALE * noise.gaussian();
            let [right, up] = [0; 2].map(|_| SHIFT * noise.gaussian());
            let mut points = points(20, [0.01, 0.01], 0.0, &mut noise);
            let moved = |m: Measured, shift: f64| {
                let value = by * (m.value + shift);
                Measured::new(value, m.sigma.hypot(SCALE * value))
            };
            for point in &mut points {
                point.y = moved(point.y, up);
                if is_length {
                    point.x = moved(point.x, right);
                }
            }
            straight(&points, [along, common], Neighbours::Separate).unwrap()
        });
        assert!(part.iter().all(|held| *held >= 0.92), "{part:?}");
    }
    // The gradient of a length against a length loses the scale.
    let points = points(20, [0.0; 2], 0.0, &mut noise);
    let sigma = |common| {
        let line = straight(&points, common, Neighbours::Separate).unwrap();
        line.gradient.sigma
    };
    assert!(sigma([common, common]) < 1e-6);
    assert!(close(
        sigma([Common::default(), common]),
        SCALE * GRADIENT,
        1e-3
    ));
}

#[test]
fn no_more_is_shared_than_the_surest_point_allows() {
    let zero = Measured::new(0.0, 0.0);
    let [one, two] = [Measured::new(1.0, 0.1), Measured::new(-4.0, 0.2)];
    let common = Common::at_most([zero, one, two]);
    assert_eq!((common.part, common.shift, common.scale), (0.05, 0.1, 0.0));
    for exact in [vec![], vec![zero], vec![zero, Measured::new(3.0, 0.0)]] {
        assert_eq!(Common::at_most(exact), Common::default());
    }
}

/// It doesn't matter which quantity is along which axis, or what it is measured in.
#[test]
fn the_line_is_the_same_turned_round_and_in_any_unit() {
    let mut noise = Noise::new(6);
    let points = points(25, [0.03, 0.05], 0.0, &mut noise);
    let line = fit(&points);
    let turned = points.iter().map(|p| Pair {
        x: p.y,
        y: p.x,
        ..*p
    });
    let turned = fit(&turned.collect::<Vec<_>>());
    assert!(close(
        turned.gradient.value,
        line.gradient.value.recip(),
        1e-6
    ));
    let part = |m: Measured| m.sigma / m.value;
    assert!(close(part(turned.gradient), part(line.gradient), 0.05));

    let by = |m: Measured, by: f64| Measured::new(by * m.value, by * m.sigma);
    for [along, up] in [[1e-9, 1e12], [1e15, 1e-6], [1e-30, 1e30]] {
        let scaled = points.iter().map(|p| Pair {
            x: by(p.x, along),
            y: by(p.y, up),
            ..*p
        });
        let scaled = fit(&scaled.collect::<Vec<_>>());
        for (a, b) in [
            (scaled.gradient, by(line.gradient, up / along)),
            (scaled.intercept, by(line.intercept, up)),
        ] {
            assert!(close(a.value, b.value, 1e-6) && close(a.sigma, b.sigma, 1e-6));
        }
    }
}

#[test]
fn points_without_uncertainties_and_level_lines_have_a_line_too() {
    let mut noise = Noise::new(7);
    let (part, _) = held([GRADIENT, INTERCEPT], || {
        let mut points = points(15, [0.0, 0.05], 0.0, &mut noise);
        points.iter_mut().for_each(|p| p.y.sigma = 0.0);
        let line = fit(&points);
        assert_eq!(line.doubts, []);
        line
    });
    assert!(part.iter().all(|held| *held >= 0.91), "{part:?}");

    let level = |k: i32| Pair {
        time: f64::from(k),
        x: Measured::new(f64::from(k), 0.0),
        y: Measured::new(2.0, 0.0),
    };
    let line = fit(&(0..5).map(level).collect::<Vec<_>>());
    assert_eq!((line.gradient.value, line.intercept.value), (0.0, 2.0));
}

/// The first point is where zero is, so it has no uncertainty. The line need not go through
/// it.
#[test]
fn the_point_at_zero_does_not_hold_the_line() {
    let mut noise = Noise::new(8);
    let mut points = points(20, [0.02, 0.02], 0.0, &mut noise);
    points[0].x = Measured::new(0.0, 0.0);
    points[0].y = Measured::new(0.0, 0.0);
    let line = fit(&points);
    assert!((line.gradient.value - GRADIENT).abs() < 0.3, "{line:?}");
    assert!(line.intercept.value > 0.1, "{line:?}");
}

#[test]
fn doubts_are_told() {
    let mut noise = Noise::new(9);
    let mut bent = |by: f64, sigma: f64| {
        let mut points = points(40, [0.0, sigma], 0.0, &mut noise);
        points
            .iter_mut()
            .for_each(|p| p.y.value += by * p.x.value.powi(2));
        let line = straight(&points, [Common::default(); 2], Neighbours::Separate);
        line.unwrap().doubts
    };
    assert_eq!(bent(0.0, 0.02), []);
    assert!(bent(1.0, 0.002).contains(&StraightDoubt::Misses));
    assert!(bent(1.0, 0.06).contains(&StraightDoubt::Linked));
    let blurred = fit(&points(40, [0.2, 0.05], 0.0, &mut noise));
    assert!(blurred.doubts.contains(&StraightDoubt::Blurred));
}

#[test]
fn there_is_no_line_through_too_little_or_through_nonsense() {
    let mut noise = Noise::new(10);
    let good = points(5, [0.01, 0.01], 0.0, &mut noise);
    let why =
        |points: &[Pair]| straight(points, [Common::default(); 2], Neighbours::Linked).unwrap_err();
    assert_eq!(why(&[]), StraightError::TooFewPoints);
    assert_eq!(why(&good[..2]), StraightError::TooFewPoints);
    let with = |change: fn(&mut Pair)| {
        let mut points = good.clone();
        points.iter_mut().for_each(change);
        points
    };
    assert_eq!(why(&with(|p| p.x.value = 3.0)), StraightError::Upright);
    for change in [
        (|p| p.x.value = f64::NAN) as fn(&mut Pair),
        |p| p.y.value = f64::INFINITY,
        |p| p.y.sigma = -1.0,
        |p| p.x.sigma = f64::NAN,
        |p| p.time = f64::NAN,
    ] {
        assert_eq!(why(&with(change)), StraightError::BadPoint);
    }
}
