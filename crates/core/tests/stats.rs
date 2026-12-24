//! Statistics against certified values, exact formulas and repeated experiments.

use nalgebra::{DMatrix, dmatrix};
use tracker_core::custom::{Curve, fit};
use tracker_core::expr::Expr;
use tracker_core::fit::Datum;
use tracker_core::geom::{Cov2, Point};
use tracker_core::kinematics::{Sample, differentiate};
use tracker_core::stats::{Note, Reading, StatsError, area, calculate, gradient, summarise};
use tracker_core::synth::Noise;

/// Readings with separate errors.
fn separate(values: &[f64], sigma: f64) -> Vec<Reading> {
    let reading = |(i, v): (usize, &f64)| Reading::new(*v, sigma, i);
    values.iter().enumerate().map(reading).collect()
}

fn near(found: f64, wanted: f64, within: f64) {
    assert!((found - wanted).abs() <= within, "{found}, not {wanted}");
}

/// Frame times that wander, with one frame missing.
fn times(n: usize, rng: &mut Noise) -> Vec<f64> {
    (0..n)
        .filter(|i| *i != n / 2)
        .map(|i| (i as f64 + 0.3 * rng.uniform()) / 30.0)
        .collect()
}

fn check_coverage(name: &str, inside: usize, total: usize) {
    let coverage = inside as f64 / total as f64;
    println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * coverage);
    assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
}

#[test]
fn certified_means_and_deviations_are_reproduced() {
    // NIST Statistical Reference Datasets, univariate, NumAcc1 to NumAcc4.
    let found = summarise(&separate(&[10000001.0, 10000003.0, 10000002.0], 0.0)).unwrap();
    assert_eq!(found.mean.value, 10000002.0);
    assert_eq!(found.deviation.unwrap().value, 1.0);
    for base in [1.0, 1000000.0, 10000000.0] {
        let mut values = vec![base + 0.2];
        for _ in 0..500 {
            values.extend([base + 0.1, base + 0.3]);
        }
        let found = summarise(&separate(&values, 0.0)).unwrap();
        near(found.mean.value, base + 0.2, 2e-15 * base);
        // No better than the last digit that the values themselves can hold.
        near(found.deviation.unwrap().value, 0.1, 2e-16 * base + 1e-15);
        assert_eq!(found.count, 1001);
    }
}

#[test]
fn a_small_table_matches_sums_done_by_hand() {
    let values = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
    let found = summarise(&separate(&values, 0.1)).unwrap();
    let deviation = (32.0f64 / 7.0).sqrt();
    near(found.sum.value, 40.0, 1e-12);
    near(found.sum.sigma(), 0.1 * 8f64.sqrt(), 1e-12);
    near(found.mean.value, 5.0, 1e-12);
    near(found.mean.sigma(), 0.1 / 8f64.sqrt(), 1e-12);
    near(
        found.standard_error.unwrap(),
        deviation / 8f64.sqrt(),
        1e-12,
    );
    let spread = found.deviation.unwrap();
    near(spread.value, deviation, 1e-12);
    near(spread.sigma(), 0.1 / 7f64.sqrt(), 1e-12);
    assert_eq!(found.minimum, Reading::new(2.0, 0.1, 0));
    assert_eq!(found.maximum, Reading::new(9.0, 0.1, 7));

    let one = summarise(&separate(&[3.0], 0.1)).unwrap();
    assert_eq!((one.deviation, one.standard_error), (None, None));
    let same = summarise(&separate(&[3.0; 5], 0.1)).unwrap();
    near(same.deviation.unwrap().sigma(), 0.05, 1e-12);
    assert_eq!(summarise(&[]), Err(StatsError::Empty));
    let broken = separate(&[1.0, f64::NAN], 0.1);
    assert_eq!(summarise(&broken), Err(StatsError::Missing(2)));
}

#[test]
fn a_shared_error_does_not_average_away() {
    const SCALE: usize = 1000;
    let lengths: Vec<Reading> = (0..100)
        .map(|i| Reading::new(2.0, 0.1, i).with(SCALE, 0.02 * 2.0))
        .collect();
    let mean = summarise(&lengths).unwrap().mean;
    near(mean.sigma(), 0.01f64.hypot(0.04), 1e-12);
    // In a ratio of lengths the scale cancels.
    let ratio = Expr::parse("a/b", &["a", "b"]).unwrap();
    let found = calculate(&ratio, &lengths[..2]).unwrap().reading;
    near(found.sigma(), 0.05 * 2f64.sqrt(), 1e-12);
}

#[test]
fn the_uncertainty_of_a_spread_is_honest() {
    let mut rng = Noise::new(3);
    let truth: Vec<f64> = (0..20).map(|i| f64::from(i * i) / 100.0).collect();
    let wanted = summarise(&separate(&truth, 0.0)).unwrap();
    let (mut spread, mut mean) = (0, 0);
    for _ in 0..2000 {
        let values: Vec<f64> = truth.iter().map(|v| v + 0.1 * rng.gaussian()).collect();
        let found = summarise(&separate(&values, 0.1)).unwrap();
        let within =
            |a: &Reading, b: &Reading| usize::from((a.value - b.value).abs() < 1.96 * a.sigma());
        mean += within(&found.mean, &wanted.mean);
        spread += within(
            &found.deviation.unwrap(),
            wanted.deviation.as_ref().unwrap(),
        );
    }
    check_coverage("mean", mean, 2000);
    check_coverage("standard deviation", spread, 2000);
}

#[test]
fn gradients_match_the_speeds_from_tracking() {
    let mut rng = Noise::new(5);
    let times = times(40, &mut rng);
    let heights: Vec<f64> = times
        .iter()
        .map(|t| (5.0 * t).sin() + 0.01 * rng.gaussian())
        .collect();
    let samples: Vec<Sample> = times
        .iter()
        .zip(&heights)
        .map(|(time, y)| Sample {
            time: *time,
            position: Point::new(0.0, *y),
            cov: Cov2::round(0.01),
        })
        .collect();
    for window in [3, 7, 10] {
        for state in differentiate(&samples, window) {
            let speed = state.velocity.unwrap().y;
            // Tracking has already allowed for the scatter, so use its sigma.
            let readings = separate(&heights, state.position.y.sigma);
            let found = gradient(&times, &readings, state.time, window).unwrap();
            near(found.reading.value, speed.value, 1e-9);
            near(found.reading.sigma(), speed.sigma, 1e-9);
            assert_eq!(found.note, None);
        }
    }
}

#[test]
fn a_parabola_has_the_exact_gradient_and_area_at_any_times() {
    let mut rng = Noise::new(6);
    let times = times(30, &mut rng);
    let height = |t: f64| 0.2 + 4.0 * t - 4.9 * t * t;
    let whole = |t: f64| 0.2 * t + 2.0 * t * t - 4.9 * t.powi(3) / 3.0;
    let values: Vec<f64> = times.iter().map(|t| height(*t)).collect();
    let readings = separate(&values, 0.001);
    let last = times[times.len() - 1];
    for (a, b) in [(times[0], last), (0.11, 0.73), (0.401, 0.402), (0.3, 0.3)] {
        let found = area(&times, &readings, a, b).unwrap();
        near(found.reading.value, whole(b) - whole(a), 1e-12);
        assert_eq!(area(&times, &readings, b, a).unwrap(), found);
        for t in [a, b] {
            let slope = gradient(&times, &readings, t, 7).unwrap().reading;
            near(slope.value, 4.0 - 9.8 * t, 1e-9);
        }
    }
}

#[test]
fn area_under_a_curve_beats_straight_lines() {
    // Seven points on half a turn of a sine, whose area is exactly 2.
    let step = std::f64::consts::PI / 6.0;
    let times: Vec<f64> = (0..7).map(|i| f64::from(i) * step).collect();
    let values: Vec<f64> = times.iter().map(|t| t.sin()).collect();
    let found = area(&times, &separate(&values, 0.0), 0.0, times[6]).unwrap();
    let straight = step * values.iter().sum::<f64>();
    near(straight, 2.0, 0.05);
    near(found.reading.value, 2.0, 0.01);
}

#[test]
fn speeds_that_share_points_still_give_honest_results() {
    // The area under a speed graph is the distance moved.
    let height = |t: f64| 0.2 + 4.0 * t - 4.9 * t * t;
    let mut rng = Noise::new(7);
    let (mut distance, mut naive, mut mean, mut steepness) = (0, 0, 0, 0);
    const RUNS: usize = 1000;
    for _ in 0..RUNS {
        let times = times(30, &mut rng);
        let heights: Vec<f64> = times
            .iter()
            .map(|t| height(*t) + 0.002 * rng.gaussian())
            .collect();
        let heights = separate(&heights, 0.002);
        let speeds: Vec<Reading> = times
            .iter()
            .map(|t| gradient(&times, &heights, *t, 7).unwrap().reading)
            .collect();
        let inside = |found: &Reading, truth: f64| {
            usize::from((found.value - truth).abs() < 1.96 * found.sigma())
        };
        let moved = height(0.8) - height(0.1);
        distance += inside(&area(&times, &speeds, 0.1, 0.8).unwrap().reading, moved);
        let true_mean = times.iter().map(|t| 4.0 - 9.8 * t).sum::<f64>() / times.len() as f64;
        mean += inside(&summarise(&speeds).unwrap().mean, true_mean);
        steepness += inside(&gradient(&times, &speeds, 0.5, 7).unwrap().reading, -9.8);
        // The same speeds, wrongly taken to have separate errors.
        let apart: Vec<Reading> = (0..speeds.len())
            .map(|i| Reading::new(speeds[i].value, speeds[i].sigma(), i))
            .collect();
        naive += inside(&gradient(&times, &apart, 0.5, 7).unwrap().reading, -9.8);
    }
    check_coverage("distance from speeds", distance, RUNS);
    check_coverage("mean speed", mean, RUNS);
    check_coverage("acceleration from speeds", steepness, RUNS);
    println!("PASSMARK the same, sharing ignored: {naive} in {RUNS}");
}

#[test]
fn gaps_and_impossible_times_are_reported() {
    let mut times: Vec<f64> = (0..40).map(|i| f64::from(i) / 30.0).collect();
    times.drain(10..20);
    let readings = separate(&times, 0.01);
    let missing = Some(Note::Gap {
        from: times[9],
        to: times[10],
    });
    assert_eq!(area(&times, &readings, 0.0, 1.0).unwrap().note, missing);
    assert_eq!(area(&times, &readings, 0.0, 0.2).unwrap().note, None);
    assert_eq!(gradient(&times, &readings, 0.5, 7).unwrap().note, missing);
    assert_eq!(gradient(&times, &readings, 0.1, 7).unwrap().note, None);
    let outside = StatsError::Outside {
        from: 0.0,
        to: times[29],
    };
    assert_eq!(area(&times, &readings, 0.0, 2.0), Err(outside));
    assert_eq!(gradient(&times, &readings, -0.1, 7), Err(outside));
    assert_eq!(gradient(&times, &readings, f64::NAN, 7), Err(outside));
    let few = gradient(&times[..2], &readings[..2], 0.0, 7);
    assert_eq!(few, Err(StatsError::TooFewPoints(3)));
    let muddled = area(&[0.0, 0.0, 1.0], &readings[..3], 0.0, 1.0);
    assert_eq!(muddled, Err(StatsError::TimesOutOfOrder));
}

#[test]
fn formulas_carry_uncertainties_by_their_slopes() {
    let names = ["a", "b"];
    let run = |text: &str, inputs: &[Reading]| {
        calculate(&Expr::parse(text, &names).unwrap(), inputs).unwrap()
    };
    let ab = [Reading::new(3.0, 0.03, 0), Reading::new(4.0, 0.02, 1)];
    for (text, sigma) in [
        ("a + b", 0.03f64.hypot(0.02)),
        ("a - b", 0.03f64.hypot(0.02)),
        // Fractions add in quadrature for products.
        ("a*b", 12.0 * 0.01f64.hypot(0.005)),
        ("a/b", 0.75 * 0.01f64.hypot(0.005)),
        ("a^2", 9.0 * 0.02),
        ("5*a", 0.15),
        ("a - a", 0.0),
        ("a/a", 0.0),
        ("7", 0.0),
    ] {
        let found = run(text, &ab);
        near(found.reading.sigma(), sigma, 1e-12);
        assert_eq!(found.note, None, "{text}");
    }
    // Errors that go together: the variance of a sum gains twice the covariance.
    let tied = Reading::correlated(&[3.0, 4.0], &dmatrix![0.04, -0.03; -0.03, 0.09], 5);
    near(tied[0].sigma(), 0.2, 1e-12);
    near(tied[1].sigma(), 0.3, 1e-12);
    near(run("a + b", &tied).reading.sigma(), 0.07f64.sqrt(), 1e-12);
    near(run("a - b", &tied).reading.sigma(), 0.19f64.sqrt(), 1e-12);
    let same = Reading::correlated(&[1.0, 1.0], &DMatrix::from_element(2, 2, 0.01), 0);
    near(run("a - b", &same).reading.sigma(), 0.0, 1e-12);
    let root = Expr::parse("sqrt(a)", &["a"]).unwrap();
    let below = calculate(&root, &[Reading::new(-1.0, 0.1, 0)]);
    assert_eq!(below, Err(StatsError::NoValue));
}

#[test]
fn a_fit_predicts_through_its_covariance() {
    let mut rng = Noise::new(8);
    let data: Vec<Datum> = (0..30)
        .map(|i| Datum {
            time: f64::from(i),
            value: 2.0 * f64::from(i) + rng.gaussian(),
            sigma: 1.0,
        })
        .collect();
    let line = fit(&Curve::parse("m*t + c", "t").unwrap(), &data, &[1.0, 0.0]).unwrap();
    let values: Vec<f64> = line.parameters.iter().map(|m| m.value).collect();
    let mut inputs = Reading::correlated(&values, &line.covariance, 0);
    inputs.push(Reading::exact(12.5));
    let formula = Expr::parse("m*t + c", &["m", "c", "t"]).unwrap();
    let found = calculate(&formula, &inputs).unwrap().reading;
    near(found.value, line.at(12.5).value, 1e-9);
    near(found.sigma(), line.at(12.5).sigma, 1e-9);
}

#[test]
fn bends_do_not_make_uncertainty_vanish() {
    let names = ["v", "w"];
    let run = |text: &str, v: f64, w: f64| {
        let inputs = [Reading::new(v, 0.1, 0), Reading::new(w, 0.1, 1)];
        calculate(&Expr::parse(text, &names).unwrap(), &inputs).unwrap()
    };
    for (text, v, w, least) in [
        ("v^2", 0.0, 0.0, 0.01),
        ("v*w", 0.0, 0.0, 0.01),
        ("abs(v)", 0.0, 0.0, 0.1),
        ("sqrt(v)", 0.0, 0.0, 0.3),
        ("if(v > 0, 1, 0)", 0.05, 0.0, 1.0),
        ("1/v", 0.05, 0.0, 10.0),
    ] {
        let found = run(text, v, w);
        assert_eq!(found.note, Some(Note::Rough), "{text}");
        assert!(found.reading.sigma() > 0.99 * least, "{text}: {found:?}");
    }
    assert_eq!(run("v^2 + w", 1.0, 0.0).note, None);

    // The kinetic energy of something slowing down, stopping and turning back.
    let energy = Expr::parse("0.5*2*v^2", &["v"]).unwrap();
    let mut rng = Noise::new(9);
    let (mut inside, mut total) = (0, 0);
    for _ in 0..500 {
        for i in -10..=10 {
            let truth = f64::from(i) * 0.05;
            let speed = Reading::new(truth + 0.1 * rng.gaussian(), 0.1, 0);
            let found = calculate(&energy, &[speed]).unwrap().reading;
            inside += usize::from((found.value - truth * truth).abs() < 1.96 * found.sigma());
            total += 1;
        }
    }
    check_coverage("energy about a turning point", inside, total);
}
