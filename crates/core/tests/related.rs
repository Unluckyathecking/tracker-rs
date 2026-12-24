//! Errors of neighbouring points that go together, as from a lens, slow frames or a
//! curve that isn't quite right.

use tracker_core::fit::{Datum, Fit, Model, fit_runs};
use tracker_core::synth::Noise;

const SCATTER: f64 = 0.005;
const PERIOD: f64 = 0.9;
const RATE: f64 = 60.0;

fn swing(t: f64) -> f64 {
    0.1 + 0.2 * (std::f64::consts::TAU * t / PERIOD + 1.0).sin()
}

fn fading(t: f64) -> f64 {
    0.1 + 0.2 * (-t / 12.0).exp() * (std::f64::consts::TAU * t / PERIOD + 1.0).sin()
}

fn line(t: f64) -> f64 {
    0.2 + 1.5 * t
}

fn throw(t: f64) -> f64 {
    0.2 + 4.0 * t - 9.81 * t * t / 2.0
}

/// Errors that each keep `link` of the one before.
fn linked(n: usize, link: f64, rng: &mut Noise) -> Vec<f64> {
    let mut error = rng.gaussian();
    let next = |_| {
        let now = error;
        error = link * error + (1.0 - link * link).sqrt() * rng.gaussian();
        now
    };
    (0..n).map(next).collect()
}

fn points(from: usize, errors: &[f64], curve: &dyn Fn(f64) -> f64) -> Vec<Datum> {
    let datum = |(i, error): (usize, &f64)| {
        let time = (from + i) as f64 / RATE;
        Datum {
            time,
            value: curve(time) + SCATTER * error,
            sigma: SCATTER,
        }
    };
    errors.iter().enumerate().map(datum).collect()
}

struct Example<'a> {
    model: Model,
    curve: &'a dyn Fn(f64) -> f64,
    /// Which parameter to look at, and what it should be.
    place: usize,
    truth: f64,
}

const EXAMPLES: [Example; 4] = [
    Example {
        model: Model::Line,
        curve: &line,
        place: 1,
        truth: 1.5,
    },
    Example {
        model: Model::Parabola,
        curve: &throw,
        place: 2,
        truth: -9.81,
    },
    Example {
        model: Model::Sine,
        curve: &swing,
        place: 3,
        truth: PERIOD,
    },
    Example {
        model: Model::DampedSine,
        curve: &fading,
        place: 3,
        truth: PERIOD,
    },
];

/// Share of 95 % intervals that hold the truth, and their size compared with what
/// the real spread asks for.
fn judge(
    example: &Example,
    count: usize,
    runs: usize,
    make: &mut dyn FnMut() -> Vec<f64>,
    seen: &mut dyn FnMut(&Fit, bool),
) -> (f64, f64) {
    let (mut inside, mut size, mut square) = (0, 0.0, 0.0);
    for _ in 0..count {
        let errors = make();
        let each = errors.len() / runs;
        let data: Vec<Vec<Datum>> = (0..runs)
            .map(|k| points(k * each, &errors[k * each..(k + 1) * each], example.curve))
            .collect();
        let found = fit_runs(example.model, &data, 0.0).unwrap();
        let m = found.parameters[example.place];
        let off = m.value - example.truth;
        let holds = off.abs() < 1.96 * m.sigma;
        inside += usize::from(holds);
        size += m.sigma;
        square += off * off;
        seen(&found, holds);
    }
    let real = (square / count as f64).sqrt();
    (
        100.0 * inside as f64 / count as f64,
        size / count as f64 / real,
    )
}

#[test]
fn linked_errors_are_allowed_for() {
    let mut rng = Noise::new(41);
    let mut wrong = Vec::new();
    for example in &EXAMPLES {
        for (n, link) in [
            (300, 0.5),
            (300, 0.8),
            (900, 0.9),
            (900, 0.95),
            (1800, 0.97),
        ] {
            for runs in [1, 3] {
                let (share, size) = judge(
                    example,
                    500,
                    runs,
                    &mut || linked(n, link, &mut rng),
                    &mut |_, _| {},
                );
                let line = format!(
                    "{:?}, {n} points in {runs}, link {link}: {share:.1} %, {size:.2} times",
                    example.model
                );
                println!("PASSMARK {line}");
                if !(90.0..=98.5).contains(&share) || size > 1.5 {
                    wrong.push(line);
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn unlinked_errors_are_hardly_made_larger() {
    let mut rng = Noise::new(42);
    let mut wrong = Vec::new();
    for example in &EXAMPLES {
        for n in [100, 300, 900] {
            let (share, size) = judge(
                example,
                1000,
                1,
                &mut || linked(n, 0.0, &mut rng),
                &mut |_, _| {},
            );
            let line = format!(
                "{:?}, {n} points: {share:.1} %, {size:.2} times",
                example.model
            );
            println!("PASSMARK {line}");
            if !(93.0..=98.5).contains(&share) || size > 1.35 {
                wrong.push(line);
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
