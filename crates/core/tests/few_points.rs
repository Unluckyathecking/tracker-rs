//! Stated intervals must hold the truth just as often when there is little to judge
//! the noise by.

use tracker_core::fit::{Datum, Model, fit};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, differentiate};
use tracker_core::synth::Noise;

const RUNS: usize = 4000;
/// The real scatter, five times what is stated.
const SCATTER: f64 = 0.005;
const STATED: f64 = 0.001;

type Curve<'a> = &'a dyn Fn(f64) -> f64;

fn throw(t: f64) -> f64 {
    0.2 + 4.0 * t - 9.81 * t * t / 2.0
}

fn holds(m: Measured, truth: f64) -> bool {
    (m.value - truth).abs() < 1.96 * m.sigma
}

/// Every share, in per cent, that is not close to the 95 it should be.
fn wrong(shares: Vec<(String, usize, usize)>) -> Vec<String> {
    shares
        .into_iter()
        .map(|(what, inside, of)| (what, 100.0 * inside as f64 / of as f64))
        .inspect(|(what, share)| println!("PASSMARK {what}: {share:.1} %"))
        .filter(|(_, share)| !(93.0..=98.0).contains(share))
        .map(|(what, share)| format!("{what}: {share:.1} %"))
        .collect()
}

#[test]
fn curves_through_few_points_have_honest_uncertainties() {
    let mut rng = Noise::new(21);
    let line = |t: f64| 0.2 + 1.5 * t;
    let models: [(Model, Curve, f64); 2] =
        [(Model::Line, &line, 1.5), (Model::Parabola, &throw, -9.81)];
    let mut shares = Vec::new();
    for (model, curve, last) in models {
        let count = model.parameters().len();
        for spare in [1, 2, 3, 5] {
            let mut inside = 0;
            for _ in 0..RUNS {
                let points: Vec<Datum> = (0..count + spare)
                    .map(|i| {
                        let time = i as f64 / 10.0;
                        let value = curve(time) + SCATTER * rng.gaussian();
                        Datum {
                            time,
                            value,
                            sigma: STATED,
                        }
                    })
                    .collect();
                let found = fit(model, &points).unwrap();
                inside += usize::from(holds(found.parameters[count - 1], last));
            }
            shares.push((format!("{model:?} with {spare} to spare"), inside, RUNS));
        }
    }
    let wrong = wrong(shares);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn speeds_from_short_tracks_have_honest_uncertainties() {
    let mut rng = Noise::new(22);
    let mut shares = Vec::new();
    for n in [5, 6, 7, 8, 10, 12, 16, 24] {
        let mut inside = [0; 3];
        for _ in 0..RUNS {
            let samples: Vec<Sample> = (0..n)
                .map(|i| {
                    let time = f64::from(i) / 30.0;
                    let y = throw(time) + SCATTER * rng.gaussian();
                    Sample {
                        time,
                        position: Point::new(0.0, y),
                        cov: Cov2::round(STATED),
                    }
                })
                .collect();
            for s in differentiate(&samples, 7) {
                let t = s.time;
                let (v, a) = (s.velocity.unwrap().y, s.acceleration.unwrap().y);
                inside[0] += usize::from(holds(s.position.y, throw(t)));
                inside[1] += usize::from(holds(v, 4.0 - 9.81 * t));
                inside[2] += usize::from(holds(a, -9.81));
            }
        }
        for (what, inside) in ["position", "speed", "acceleration"].iter().zip(inside) {
            shares.push((format!("{what} over {n}"), inside, RUNS * n as usize));
        }
    }
    let wrong = wrong(shares);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
