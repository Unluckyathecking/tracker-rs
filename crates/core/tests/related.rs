//! Errors of neighbouring points that go together, as from a lens, slow frames or a
//! curve that isn't quite right.

use tracker_core::fit::{Datum, Doubt, Model, fit, fit_runs};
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

fn points(from: usize, errors: &[f64], curve: fn(f64) -> f64) -> Vec<Datum> {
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

struct Example {
    model: Model,
    curve: fn(f64) -> f64,
    /// Which parameter to look at, and what it should be.
    place: usize,
    truth: f64,
}

const EXAMPLES: [Example; 4] = [
    Example {
        model: Model::Line,
        curve: line,
        place: 1,
        truth: 1.5,
    },
    Example {
        model: Model::Parabola,
        curve: throw,
        place: 2,
        truth: -9.81,
    },
    Example {
        model: Model::Sine,
        curve: swing,
        place: 3,
        truth: PERIOD,
    },
    Example {
        model: Model::DampedSine,
        curve: fading,
        place: 3,
        truth: PERIOD,
    },
];

struct Answer {
    off: f64,
    sigma: f64,
    doubts: Vec<Doubt>,
}

impl Answer {
    fn holds(&self) -> bool {
        self.off.abs() < 1.96 * self.sigma
    }

    fn says_too_short(&self) -> bool {
        let says = |doubt| self.doubts.contains(&doubt);
        says(Doubt::TooShort) || says(Doubt::Linked)
    }
}

/// Fits to `count` tracks of `n` points cut into `runs`. Every curve gets the same
/// errors, and each track has a seed of its own, so that the answers are the same
/// however many cores there are.
fn answers(example: &Example, count: u64, n: usize, link: f64, runs: usize) -> Vec<Answer> {
    const PARTS: u64 = 8;
    let case = ((n as u64) << 32) + (((100.0 * link) as u64) << 16);
    let answer = |seed: u64| {
        let errors = linked(n, link, &mut Noise::new(case + seed));
        let each = n / runs;
        let data: Vec<Vec<Datum>> = (0..runs)
            .map(|k| points(k * each, &errors[k * each..(k + 1) * each], example.curve))
            .collect();
        let found = fit_runs(example.model, &data, 0.0).unwrap();
        let m = found.parameters[example.place];
        Answer {
            off: m.value - example.truth,
            sigma: m.sigma,
            doubts: found.doubts,
        }
    };
    std::thread::scope(|scope| {
        let part = |k| {
            scope.spawn(move || {
                (k..count)
                    .step_by(PARTS as usize)
                    .map(answer)
                    .collect::<Vec<_>>()
            })
        };
        let parts: Vec<_> = (0..PARTS).map(part).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    })
}

/// How many are so, in per cent.
fn share(answers: &[Answer], is_so: impl Fn(&Answer) -> bool) -> f64 {
    100.0 * answers.iter().filter(|a| is_so(a)).count() as f64 / answers.len() as f64
}

/// Size of the stated errors compared with the real ones.
fn size(answers: &[Answer]) -> f64 {
    let count = answers.len() as f64;
    let real = answers.iter().map(|a| a.off * a.off).sum::<f64>() / count;
    answers.iter().map(|a| a.sigma).sum::<f64>() / count / real.sqrt()
}

/// Print a line about a case, and keep it if something is wrong.
fn note(line: String, is_right: bool) -> Option<String> {
    println!("PASSMARK {line}");
    (!is_right).then_some(line)
}

#[test]
fn linked_errors_are_allowed_for() {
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
                let answers = answers(example, 300, n, link, runs);
                let (held, size) = (share(&answers, Answer::holds), size(&answers));
                wrong.extend(note(
                    format!(
                        "{:?}, {n} points in {runs}, link {link}: {held:.1} %, {size:.2} times",
                        example.model
                    ),
                    (90.0..=98.5).contains(&held) && size <= 1.5,
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The lower limit is 95 % less three times the chance spread of so many tracks.
#[test]
fn unlinked_errors_are_hardly_made_larger() {
    let mut wrong = Vec::new();
    for example in &EXAMPLES {
        for n in [100, 300, 900] {
            let answers = answers(example, 1200, n, 0.0, 1);
            let (held, size) = (share(&answers, Answer::holds), size(&answers));
            wrong.extend(note(
                format!(
                    "{:?}, {n} points: {held:.1} %, {size:.2} times",
                    example.model
                ),
                (93.1..=98.5).contains(&held) && size <= 1.35,
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn short_runs_say_that_they_cannot_tell() {
    let mut wrong = Vec::new();
    for example in &EXAMPLES[..3] {
        for (n, link) in [
            (12, 0.5),
            (30, 0.5),
            (30, 0.9),
            (40, 0.5),
            (45, 0.5),
            (60, 0.5),
            (60, 0.8),
            (60, 0.95),
            (120, 0.9),
            (120, 0.95),
            (300, 0.95),
            (300, 0.98),
        ] {
            let answers = answers(example, 400, n, link, 1);
            let held = share(&answers, Answer::holds);
            let told = share(&answers, Answer::says_too_short);
            let silent = share(&answers, |a| !a.holds() && !a.says_too_short());
            wrong.extend(note(
                format!(
                    "{:?}, {n} points, link {link}: {held:.1} %, told {told:.1} %, wrong and silent {silent:.1} %",
                    example.model
                ),
                silent <= 9.0,
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn long_runs_without_links_raise_no_doubt() {
    let mut rng = Noise::new(44);
    for example in &EXAMPLES {
        let mut doubted = 0;
        for _ in 0..300 {
            let errors = linked(300, 0.0, &mut rng);
            // Tracking tends to claim two or three times too little.
            let mut data = points(0, &errors, example.curve);
            data.iter_mut().for_each(|d| d.sigma /= 3.0);
            doubted += usize::from(!fit(example.model, &data).unwrap().doubts.is_empty());
        }
        println!("PASSMARK {:?}: {doubted} doubted in 300", example.model);
        assert!(doubted <= 6, "{:?} {doubted}", example.model);
    }
}

#[test]
fn a_curve_of_the_wrong_shape_is_doubted() {
    let mut rng = Noise::new(45);
    let data = points(0, &linked(60, 0.0, &mut rng), throw);
    let doubted = |model| {
        let doubts = fit(model, &data).unwrap().doubts;
        doubts.contains(&Doubt::Misses)
    };
    assert!(doubted(Model::Line));
    assert!(!doubted(Model::Parabola));
}
