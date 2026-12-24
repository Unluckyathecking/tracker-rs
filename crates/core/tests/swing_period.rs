//! Whether a sine wave through the height of a pendulum says that it has half the period, and
//! says so of nothing else.

use std::f64::consts::{FRAC_PI_2, TAU};
use tracker_core::analysis::Analysis;
use tracker_core::fit::{Doubt, Fit, Model};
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

/// Places in a picture, each known to this many pixels.
fn analyse(places: &[Point], by: By, error: f64, rate: f64) -> Analysis {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 1280,
        height: 720,
        frames: places.len(),
        rate,
    });
    project.objects.push(TrackedObject::new("Bob"));
    for (frame, place) in places.iter().enumerate() {
        let mark = Mark::by_hand(frame as f64 / rate, *place, 9.0);
        let mark = match by {
            By::Tracking => Mark {
                cov: Cov2::round(error),
                run: Some(0),
                ..mark
            },
            By::Hand => mark,
        };
        project.put(0, frame, mark);
    }
    project.analyse(&project.objects[0]).unwrap()
}

/// Places right of and above the middle, in pixels, a little off.
fn seen(places: &[Point], by: By, rng: &mut Noise) -> Analysis {
    let error = match by {
        By::Tracking => 0.05,
        By::Hand => 1.6,
    };
    let mut off = |place: &Point| {
        let off = Point::new(rng.gaussian(), rng.gaussian()) * error;
        Point::new(640.0 + place.x, 360.0 - place.y) + off
    };
    let places: Vec<Point> = places.iter().map(&mut off).collect();
    analyse(&places, by, error, RATE)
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

/// A mass that bobs once a second, 80 pixels each way, and sways as `sway` gives for a time.
fn spring(turns: f64, start: f64, sway: impl Fn(f64) -> f64) -> Vec<Point> {
    let place = |frame: usize| {
        let t = frame as f64 / RATE;
        let fade = (-t / 30.0).exp();
        Point::new(sway(t), 80.0 * (TAU * t + start).sin()) * fade
    };
    (0..(turns * RATE) as usize).map(place).collect()
}

fn fit(analysis: &Analysis, axis: Axis, model: Model) -> Fit {
    let choice = FitChoice {
        axis,
        model,
        between: None,
    };
    analysis.fit(choice).unwrap()
}

fn says(fit: &Fit) -> bool {
    fit.doubts.contains(&Doubt::TwiceEachSwing)
}

#[test]
fn the_height_of_a_swing_is_said_to_have_half_its_period() {
    let mut rng = Noise::new(41);
    for (by, angles) in [
        (By::Tracking, &[5.0, 10.0, 20.0, 45.0][..]),
        (By::Hand, &[20.0, 45.0]),
    ] {
        for &degrees in angles {
            for turns in [1.4, 3.0, 8.0] {
                for model in WAVES {
                    let late = PERIOD * rng.uniform();
                    let analysis = seen(&swing(degrees, turns, late, 0.0), by, &mut rng);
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

/// Real swings fade, and a plain sine wave misses them by more than tracking is ever out.
#[test]
fn it_is_said_of_a_curve_that_misses_its_points_too() {
    let analysis = seen(
        &swing(20.0, 8.0, 0.3, 0.0),
        By::Tracking,
        &mut Noise::new(5),
    );
    let height = fit(&analysis, Axis::Y, Model::Sine);
    assert_eq!(height.doubts[0], Doubt::TwiceEachSwing);
    assert!(height.doubts.contains(&Doubt::Misses));
    let worth = |doubt: &&Doubt| doubt.is_worth_saying(&height.doubts);
    assert_eq!(height.doubts.iter().filter(worth).count(), 2);
}

#[test]
fn a_mass_on_a_spring_is_never_taken_for_a_swing() {
    let mut rng = Noise::new(42);
    let mut said = 0;
    for by in [By::Tracking, By::Hand] {
        // Sways in one bob: none, one, two, and half of one, as a swing has.
        for (sways, size) in [
            (0.0, 0.0),
            (1.0, 20.0),
            (2.0, 20.0),
            (0.5, 20.0),
            (0.5, 70.0),
        ] {
            for turns in [1.4, 3.0, 8.0] {
                for _ in 0..10 {
                    let (start, other) = (TAU * rng.uniform(), TAU * rng.uniform());
                    let sway = |t: f64| size * (sways * TAU * t + other).sin();
                    let analysis = seen(&spring(turns, start, sway), by, &mut rng);
                    said += usize::from(says(&fit(&analysis, Axis::Y, Model::Sine)));
                }
            }
        }
    }
    assert_eq!(said, 0, "of 300");
}

/// Even one that sways as far as a pendulum. Only the time at which it is highest differs.
#[test]
fn a_wide_sway_is_no_swing_unless_it_is_highest_at_both_ends() {
    let mut rng = Noise::new(43);
    for (late, swings) in [(0.0, true), (0.25, false), (0.5, false), (0.75, false)] {
        let sway = |t: f64| 400.0 * (TAU * t / 2.0).sin();
        // It is highest half a second from the start, where the sway ends.
        let places = spring(6.0, -FRAC_PI_2 + TAU * late, sway);
        let height = fit(&seen(&places, By::Tracking, &mut rng), Axis::Y, Model::Sine);
        assert_eq!(says(&height), swings, "{late} of a cycle");
    }
}

/// Then some of the sideways motion is in the height, and in the end the curve finds that.
#[test]
fn a_camera_off_level_never_makes_it_say_what_is_not_so() {
    let mut rng = Noise::new(44);
    let mut said = 0;
    for degrees in [5.0, 10.0, 20.0, 40.0] {
        for tilt in [-8.0, -4.0, -1.0, 1.0, 4.0, 8.0] {
            let places = swing(degrees, 5.0, PERIOD * rng.uniform(), tilt);
            let analysis = seen(&places, By::Tracking, &mut rng);
            let height = fit(&analysis, Axis::Y, Model::Sine);
            if says(&height) {
                let times = PERIOD / height.parameters[3].value;
                assert!((times - 2.0).abs() < 0.2, "{degrees}, {tilt}: {times}");
                said += 1;
            }
        }
    }
    // Silent when the height has the period of the swing itself.
    assert!((8..24).contains(&said), "{said} of 24");
}

#[test]
fn less_than_a_swing_is_not_enough_and_other_curves_say_nothing() {
    let mut rng = Noise::new(45);
    let part = seen(&swing(20.0, 0.8, 0.2, 0.0), By::Tracking, &mut rng);
    assert!(!says(&fit(&part, Axis::Y, Model::Sine)));
    let whole = seen(&swing(20.0, 3.0, 0.2, 0.0), By::Tracking, &mut rng);
    for model in [Model::Line, Model::Parabola] {
        assert!(!says(&fit(&whole, Axis::Y, model)), "{model:?}");
    }
}

/// The curve is right for the height, so its numbers stay as they are.
#[test]
fn what_is_said_changes_no_number() {
    let places = swing(20.0, 1.4, 0.2, 0.0);
    // The same heights straight above each other are no swing.
    let upright: Vec<Point> = places.iter().map(|p| Point::new(0.0, p.y)).collect();
    let [said, unsaid] = [&places, &upright].map(|places| {
        let analysis = seen(places, By::Hand, &mut Noise::new(46));
        fit(&analysis, Axis::Y, Model::Sine)
    });
    assert!(says(&said) && !says(&unsaid));
    assert_eq!(said.parameters, unsaid.parameters);
    let period = said.value(said.parameters[3]).unwrap();
    assert!(!period.is_not_known());
}

/// How often it speaks was counted by a program written apart from this one, so the two have
/// to agree. `swings.txt` has a clip on each side of each limit.
#[test]
fn it_agrees_with_the_program_that_counted_how_often_it_speaks() {
    let text = include_str!("data/swings.txt");
    let clips: Vec<&str> = text.split("\nclip ").skip(1).collect();
    assert_eq!(clips.len(), 12);
    for clip in clips {
        let mut lines = clip.lines();
        let words: Vec<&str> = lines.next().unwrap().split(' ').collect();
        let [name, answer, sideways, up, rate] = words[..] else {
            panic!("{words:?}");
        };
        let [sideways, up, rate] = [sideways, up, rate].map(|n| n.parse::<f64>().unwrap());
        let place = |line: &str| {
            let (x, y) = line.split_once(' ').unwrap();
            let [x, y] = [x, y].map(|n| n.parse::<f64>().unwrap());
            Point::new(640.0 + x, 360.0 - y)
        };
        let places: Vec<Point> = lines.map(place).collect();
        let analysis = analyse(&places, By::Tracking, 0.05, rate);
        let height = fit(&analysis, Axis::Y, Model::Sine);
        let is_near = |found: f64, told: f64| (found / told - 1.0).abs() < 1e-3;
        let found = height.parameters[3].value;
        assert!(is_near(found, up), "{name}: {found} and not {up}");
        let found = fit(&analysis, Axis::X, Model::Sine).parameters[3].value;
        assert!(
            is_near(found, sideways),
            "{name}: {found} and not {sideways}"
        );
        assert_eq!(says(&height), answer == "yes", "{name}");
    }
}
