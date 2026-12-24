//! The noise judged from few marks, or from marks with a gap between them, must not
//! pass for more than it is worth.

use tracker_core::analysis::Quantity;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{DEFAULT_WINDOW, Sample, differentiate};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
/// Pixels a second each second, downwards.
const G: f64 = 2550.0;
/// Clicks three times as rough as assumed.
const ROUGH: f64 = 1.5;

fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

/// Height, speed and acceleration in pixels, upwards.
fn motion(t: f64) -> [f64; 3] {
    [80.0 + 1275.0 * t - G * t * t / 2.0, 1275.0 - G * t, -G]
}

fn holds(m: Measured, truth: f64) -> usize {
    usize::from((m.value - truth).abs() < 1.96 * m.sigma)
}

/// What is wrong with the share of 95 % intervals that hold. Correct ones would only
/// fall short by chance: three times the usual spread between this many trials, if
/// the marks of a trial were all right or wrong together.
fn fault(what: &str, inside: usize, marks: usize, trials: usize) -> Option<String> {
    let share = 100.0 * inside as f64 / (trials * marks) as f64;
    let chance = 3.0 * 100.0 * (0.95 * 0.05 / trials as f64).sqrt();
    let line = format!("{what}: {share:.1} %");
    println!("PASSMARK {line}");
    (!(95.0 - chance..=98.0).contains(&share)).then_some(line)
}

/// Every interval from marks on these frames.
fn judge(what: &str, frames: &[usize], rng: &mut Noise) -> Vec<String> {
    const TRIALS: usize = 4000;
    let mut inside = [0; 3];
    for _ in 0..TRIALS {
        let sample = |frame: &usize| {
            let time = time(*frame);
            Sample {
                time,
                position: Point::new(0.0, motion(time)[0] + ROUGH * rng.gaussian()),
                cov: Cov2::round(0.5),
            }
        };
        let samples: Vec<Sample> = frames.iter().map(sample).collect();
        for s in differentiate(&samples, DEFAULT_WINDOW) {
            let found = [
                s.position.y,
                s.velocity.unwrap().y,
                s.acceleration.unwrap().y,
            ];
            for ((count, m), truth) in inside.iter_mut().zip(found).zip(motion(s.time)) {
                *count += holds(m, truth);
            }
        }
    }
    let names = ["position", "speed", "acceleration"];
    let each = names.iter().zip(inside);
    each.filter_map(|(name, inside)| {
        fault(&format!("{what}, {name}"), inside, frames.len(), TRIALS)
    })
    .collect()
}

#[test]
fn intervals_hold_without_a_gap() {
    let mut rng = Noise::new(63);
    let mut wrong = Vec::new();
    for n in (5..=12).chain([30, 100, 300]) {
        let frames: Vec<usize> = (0..n).map(|i| 4 * i).collect();
        wrong.extend(judge(&format!("{n} even marks"), &frames, &mut rng));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn intervals_hold_wherever_the_gap_is() {
    let mut rng = Noise::new(61);
    let mut wrong = Vec::new();
    for n in 5..=12 {
        for before in 1..n {
            let place = |i: usize| 4 * i + if i < before { 0 } else { 48 };
            let frames: Vec<usize> = (0..n).map(place).collect();
            let what = format!("{before} and {} marks", n - before);
            wrong.extend(judge(&what, &frames, &mut rng));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn intervals_hold_on_both_sides_of_tracking() {
    const TRIALS: usize = 1500;
    let mut rng = Noise::new(62);
    let mut wrong = Vec::new();
    let mark = |frame: usize, off: Point| {
        let t = time(frame);
        let place = Point::new(80.0 + 416.0 * t, 480.0 - motion(t)[0]);
        Mark::by_hand(t, place + off, 14.0)
    };
    for (before, after) in [(1, 5), (2, 5), (3, 5), (3, 6), (4, 5), (5, 5)] {
        let by_hand = (0..before).chain((0..after).map(|i| 11 + i)).map(|i| 5 * i);
        let by_hand: Vec<usize> = by_hand.collect();
        let mut inside = 0;
        for _ in 0..TRIALS {
            let mut project = Project::new(Clip {
                name: "a.mp4".into(),
                width: 640,
                height: 480,
                frames: 100,
                rate: RATE,
            });
            project.objects.push(TrackedObject::new("Ball"));
            let mut error = |sigma: f64| Point::new(rng.gaussian(), rng.gaussian()) * sigma;
            for frame in &by_hand {
                project.put(0, *frame, mark(*frame, error(ROUGH)));
            }
            let click = error(0.5);
            for frame in 25..50 {
                let sigma = if frame == 25 { 0.0 } else { 0.05 };
                let followed = Mark {
                    cov: Cov2::round(sigma),
                    run: Some(0),
                    ..mark(frame, click + error(sigma))
                };
                project.put(0, frame, followed);
            }
            let analysis = project.analyse(&project.objects[0]).unwrap();
            for row in analysis.rows.iter().filter(|row| row.by_hand) {
                let speed = analysis.value(row, Quantity::Vy).unwrap();
                inside += holds(speed, motion(time(row.frame))[1]);
            }
        }
        let what = format!("{before} and {after} marks beside tracking, speed");
        wrong.extend(fault(&what, inside, by_hand.len(), TRIALS));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
