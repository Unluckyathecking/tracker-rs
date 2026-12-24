//! Whether a sine wave through the height of a pendulum says that it has half the period, and
//! says so of nothing else.

use std::f64::consts::TAU;
use tracker_core::analysis::Analysis;
use tracker_core::fit::{Doubt, Fit, FitError, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 30.0;
/// Seconds for one small swing.
const PERIOD: f64 = 1.42;
/// Pixels from the pivot to the bob.
const LENGTH: f64 = 400.0;
const WAVES: [Model; 2] = [Model::Sine, Model::DampedSine];

/// How places are found: followed from one click, or each put by hand.
#[derive(Clone, Copy, Debug)]
enum By {
    Tracking,
    Hand,
}

/// Places right of and above the middle of the picture, in pixels, a little off.
fn seen(places: &[Point], rate: f64, by: By, rng: &mut Noise) -> Analysis {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 1280,
        height: 720,
        frames: places.len(),
        rate,
    });
    project.objects.push(TrackedObject::new("Bob"));
    let (error, run) = match by {
        By::Tracking => (0.05, Some(0)),
        By::Hand => (1.6, None),
    };
    for (frame, place) in places.iter().enumerate() {
        let off = Point::new(rng.gaussian(), rng.gaussian()) * error;
        let at = Point::new(640.0 + place.x, 360.0 - place.y) + off;
        let mark = Mark::by_hand(frame as f64 / rate, at, 9.0);
        let mark = match by {
            By::Tracking => Mark {
                cov: Cov2::round(error),
                run,
                ..mark
            },
            By::Hand => mark,
        };
        project.put(0, frame, mark);
    }
    project.analyse(&project.objects[0]).unwrap()
}

/// A bob let go at this many degrees, `late` seconds before the clip begins. It fades to a
/// third in 22 seconds, and the camera is `tilt` degrees off level.
fn swing(degrees: f64, turns: f64, late: f64, tilt: f64) -> Vec<Point> {
    const STEPS: usize = 40;
    let pull = (TAU / PERIOD).powi(2);
    let step = 1.0 / (RATE * STEPS as f64);
    let (mut angle, mut speed) = (degrees.to_radians(), 0.0);
    let mut go = |steps: usize| {
        for _ in 0..steps {
            // Speed first, which keeps the energy right.
            speed -= (pull * f64::sin(angle) + 0.09 * speed) * step;
            angle += speed * step;
        }
        Point::new(angle.sin(), -angle.cos()) * LENGTH
    };
    go((late / step) as usize);
    let frames = (turns * PERIOD * RATE) as usize;
    (0..frames)
        .map(|_| go(STEPS).rotated(tilt.to_radians()))
        .collect()
}

fn try_fit(analysis: &Analysis, axis: Axis, model: Model) -> Result<Fit, FitError> {
    analysis.fit(FitChoice {
        axis,
        model,
        between: None,
    })
}

fn fit(analysis: &Analysis, axis: Axis, model: Model) -> Fit {
    try_fit(analysis, axis, model).unwrap()
}

fn says(fit: &Fit) -> bool {
    fit.doubts.contains(&Doubt::TwiceEachSwing)
}

#[test]
fn the_height_of_a_swing_is_said_to_have_half_its_period() {
    let mut rng = Noise::new(41);
    for (by, angles) in [
        (By::Tracking, &[5.0, 10.0, 20.0, 45.0, 60.0][..]),
        (By::Hand, &[20.0, 45.0]),
    ] {
        for &degrees in angles {
            for turns in [1.4, 3.0, 8.0] {
                for model in WAVES {
                    let late = PERIOD * rng.uniform();
                    let analysis = seen(&swing(degrees, turns, late, 0.0), RATE, by, &mut rng);
                    let what = format!("{by:?}, {degrees} degrees, {turns} swings, {model:?}");
                    let height = fit(&analysis, Axis::Y, model);
                    let sideways = fit(&analysis, Axis::X, model);
                    let times = sideways.parameters[3].value / height.parameters[3].value;
                    assert!((times - 2.0).abs() < 0.06, "{what}: {times}");
                    // It leads, as only the first warning is always in sight.
                    assert_eq!(height.doubts[0], Doubt::TwiceEachSwing, "{what}");
                    assert!(!says(&sideways), "{what}");
                }
            }
        }
    }
}

/// Then some of the sideways motion is in the height. The curve finds whichever is larger, and
/// what is said has to follow it.
#[test]
fn a_camera_off_level_is_told_only_if_the_period_is_half() {
    let mut rng = Noise::new(44);
    let mut said = 0;
    for degrees in [5.0, 10.0, 20.0, 40.0] {
        for tilt in [-8.0, -4.0, -1.0, 1.0, 4.0, 8.0] {
            let places = swing(degrees, 5.0, PERIOD * rng.uniform(), tilt);
            let analysis = seen(&places, RATE, By::Tracking, &mut rng);
            let height = fit(&analysis, Axis::Y, Model::Sine);
            let times = PERIOD / height.parameters[3].value;
            let right = if says(&height) { 2.0 } else { 1.0 };
            assert!((times - right).abs() < 0.1, "{degrees}, {tilt}: {times}");
            said += usize::from(says(&height));
        }
    }
    assert!((8..24).contains(&said), "{said} of 24");
}

fn wave(turns: f64) -> f64 {
    (TAU * turns).sin()
}

/// Where each is after a time in seconds, given two parts of a turn to start from. All but the
/// last go up and down once a second.
type Motion = fn(f64, f64, f64) -> Point;
const NO_SWINGS: [(&str, Motion); 9] = [
    ("a mass on a spring", |t, a, _| {
        Point::new(0.0, 80.0 * wave(t + a))
    }),
    ("one that sways once in each bob", |t, a, b| {
        Point::new(20.0 * wave(t + b), 80.0 * wave(t + a))
    }),
    (
        "one that sways once in two bobs, as a swing does",
        |t, a, b| Point::new(70.0 * wave(t / 2.0 + b), 80.0 * wave(t + a)),
    ),
    ("one that sways far, in a time of its own", |t, a, b| {
        Point::new(400.0 * wave(0.4 * t + b), 80.0 * wave(t + a))
    }),
    ("one seen by a camera off level", |t, a, _| {
        Point::new(0.0, 80.0 * wave(t + a)).rotated(0.2)
    }),
    ("a liquid that settles", |t, a, _| {
        Point::new(0.0, 60.0 * (-t / 2.0).exp() * wave(t + a))
    }),
    ("a ball that bounces on the spot", |t, a, _| {
        let part = (t + a).fract();
        Point::new(0.0, 1000.0 * part * (1.0 - part))
    }),
    ("a ball that bounces along", |t, a, _| {
        let part = (t + a).fract();
        Point::new(90.0 * t, 1000.0 * part * (1.0 - part))
    }),
    ("a trolley on a level track", |t, a, _| {
        Point::new(300.0 * wave(t + a), 0.0)
    }),
];

#[test]
fn nothing_else_is_taken_for_a_swing() {
    let mut rng = Noise::new(42);
    let (mut said, mut fitted) = (Vec::new(), 0);
    for (name, place) in NO_SWINGS {
        // The first are the few points of somebody who marks by hand.
        for (frames, rate) in [(8, 6.0), (45, RATE), (90, RATE), (180, RATE)] {
            for by in [By::Tracking, By::Hand] {
                for model in WAVES {
                    for _ in 0..4 {
                        let (a, b) = (rng.uniform(), rng.uniform());
                        let at = |frame| place(f64::from(frame) / rate, a, b);
                        let places: Vec<Point> = (0..frames).map(at).collect();
                        let analysis = seen(&places, rate, by, &mut rng);
                        // Some curves cannot be found from so few points.
                        let Ok(height) = try_fit(&analysis, Axis::Y, model) else {
                            continue;
                        };
                        fitted += 1;
                        if says(&height) {
                            said.push(format!("{name}, {frames} points, {by:?}, {model:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(fitted > 500, "{fitted} of 576");
    assert!(said.is_empty(), "{} of {fitted}: {said:?}", said.len());
}

/// Each of these is a swing but for one thing.
#[test]
fn it_needs_twice_the_period_the_right_moment_a_low_height_and_a_whole_swing() {
    let mut rng = Noise::new(43);
    // Cycles of the height in each half swing, how late it is highest as a part of a cycle,
    // how far it moves for each distance sideways, and swings in the clip.
    for (cycles, late, height, swings, is_swing) in [
        (1.0, 0.0, 0.1, 3.0, true),
        (1.02, 0.0, 0.1, 3.0, true),
        (1.04, 0.0, 0.1, 3.0, false),
        (0.96, 0.0, 0.1, 3.0, false),
        (1.0, 0.03, 0.1, 3.0, true),
        (1.0, 0.055, 0.1, 3.0, false),
        (1.0, -0.055, 0.1, 3.0, false),
        // Lowest at both ends.
        (1.0, 0.5, 0.1, 3.0, false),
        (1.0, 0.0, 0.28, 3.0, true),
        (1.0, 0.0, 0.32, 3.0, false),
        (1.0, 0.0, 0.1, 1.1, true),
        (1.0, 0.0, 0.1, 0.9, false),
    ] {
        let frames = (swings * PERIOD * RATE) as usize;
        let place = |frame: usize| {
            // From the middle of the clip, where the two are compared.
            let turns = (frame as f64 - (frames - 1) as f64 / 2.0) / (PERIOD * RATE);
            let up = wave(2.0 * cycles * turns - late - 0.25);
            Point::new(wave(turns), height * up) * LENGTH
        };
        let places: Vec<Point> = (0..frames).map(place).collect();
        let analysis = seen(&places, RATE, By::Tracking, &mut rng);
        let found = says(&fit(&analysis, Axis::Y, Model::Sine));
        let what = format!("{cycles}, {late}, {height}, {swings}");
        assert_eq!(found, is_swing, "{what}");
    }
}

/// The curve is right for the height, so its numbers stay as they are.
#[test]
fn what_is_said_changes_no_number() {
    let places = swing(45.0, 1.4, 0.2, 0.0);
    // The same heights straight above each other are no swing.
    let upright: Vec<Point> = places.iter().map(|p| Point::new(0.0, p.y)).collect();
    let [said, unsaid] = [&places, &upright].map(|places| {
        let analysis = seen(places, RATE, By::Hand, &mut Noise::new(46));
        fit(&analysis, Axis::Y, Model::Sine)
    });
    assert_eq!(said.doubts[0], Doubt::TwiceEachSwing);
    let but_for_it = Fit {
        doubts: said.doubts[1..].to_vec(),
        ..said.clone()
    };
    assert_eq!(but_for_it, unsaid);
    let period = said.value(said.parameters[3]).unwrap();
    assert!(!period.is_not_known());
}
