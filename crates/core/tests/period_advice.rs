//! A period from a curve of the wrong shape comes with what to do about it.

use tracker_core::fit::{Datum, Doubt, Fit, Model, fit};
use tracker_core::synth::Noise;

const SCATTER: f64 = 0.001;

fn fitted(model: Model, curve: fn(f64) -> f64) -> Fit {
    let mut rng = Noise::new(31);
    let points: Vec<Datum> = (0..300)
        .map(|i| {
            let time = f64::from(i) / 60.0;
            Datum {
                time,
                value: curve(time) + SCATTER * rng.gaussian(),
                sigma: SCATTER,
            }
        })
        .collect();
    fit(model, &points).unwrap()
}

fn swing(t: f64) -> f64 {
    0.2 * (std::f64::consts::TAU * t / 0.9).sin()
}

/// As the swing, with a part at twice its rate.
fn lopsided(t: f64) -> f64 {
    swing(t) + 0.02 * (2.0 * std::f64::consts::TAU * t / 0.9).cos()
}

#[test]
fn a_period_that_fits_badly_comes_with_advice() {
    for model in [Model::Sine, Model::DampedSine] {
        let found = fitted(model, lopsided);
        assert!(found.doubts.contains(&Doubt::Misses));
        assert!(found.advice().unwrap().contains("repeat the recording"));
    }
}

#[test]
fn other_fits_are_left_alone() {
    let good = fitted(Model::Sine, swing);
    assert!(!good.doubts.contains(&Doubt::Misses));
    assert_eq!(good.advice(), None);
    let line = fitted(Model::Line, lopsided);
    assert!(line.doubts.contains(&Doubt::Misses));
    assert_eq!(line.advice(), None);
}
