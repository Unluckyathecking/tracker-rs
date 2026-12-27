//! Speeds on both sides of a marked bounce, and how often they are as certain as they say.

mod bounced;

use bounced::{Flight, G, analyse, clicked, followed, project, times};
use serde_json::{Value, json};
use tracker_core::analysis::{NoRatio, NoSpeed, Quantity};
use tracker_core::calibration::Scale;
use tracker_core::export::csv;
use tracker_core::fit::Model;
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, Bounce, FitChoice, Project, ProjectError};
use tracker_core::stats::{area, gradient};
use tracker_core::synth::Noise;
use tracker_core::table::Decimal;

const CLIPS: usize = 1000;

/// How often 95 % intervals hold, and how large they are beside the real errors.
#[derive(Clone, Default)]
struct Tally {
    held: usize,
    total: usize,
    off: f64,
    stated: f64,
}

impl Tally {
    fn add(&mut self, found: Measured, truth: f64) {
        self.held += usize::from((found.value - truth).abs() < 1.96 * found.sigma);
        self.total += 1;
        self.off += (found.value - truth).powi(2);
        self.stated += found.sigma.powi(2);
    }

    fn share(&self) -> f64 {
        self.held as f64 / self.total as f64
    }

    fn width(&self) -> f64 {
        (self.stated / self.off).sqrt()
    }
}

const NAMES: [&str; 9] = [
    "vy at the last points before",
    "vy at the first points after",
    "ay at the last points before",
    "ay at the first points after",
    "vy just before",
    "vy just after",
    "vx just before",
    "ratio",
    "time",
];

struct Trial {
    rate: f64,
    /// How much of the time between frames each frame is late by, at most.
    uneven: f64,
    link: f64,
    window: usize,
    /// Points on each side.
    sides: [usize; 2],
    is_followed: bool,
    is_marked: bool,
}

const USUAL: Trial = Trial {
    rate: 60.0,
    uneven: 0.0,
    link: 0.0,
    window: 7,
    sides: [20, 20],
    is_followed: true,
    is_marked: true,
};

/// A ball hits the ground at any moment between two frames.
fn tally(trial: &Trial, clips: usize) -> Vec<Tally> {
    let mut rng = Noise::new(11);
    let mut held = vec![Tally::default(); NAMES.len()];
    let [before, after] = trial.sides;
    for _ in 0..clips {
        let times = times(before + after, trial.rate, trial.uneven, &mut rng);
        let (from, to) = (times[before - 1], times[before]);
        let hit = from + (to - from) * rng.uniform();
        let share = 0.8;
        // It comes down at 4 m/s.
        let speed = -4.0 + G * hit;
        let flight = Flight {
            place: Point::new(0.5, 4.0 * hit - G * hit * hit / 2.0),
            velocity: Point::new(0.4, speed),
            gravity: G,
            hits: vec![(hit, Point::new(0.9, -share))],
        };
        let count = before + after;
        let marks = if trial.is_followed {
            followed(&flight, &times, 0..count, 0, trial.link, &mut rng)
        } else {
            clicked(&flight, &times, 0..count, &mut rng)
        };
        let mut project = project(trial.rate, marks);
        project.window = trial.window;
        if trial.is_marked {
            project.objects[0].bounces = vec![Bounce::after(before - 1)];
        }
        let analysis = analyse(&project);
        for (k, frame) in [before - 2, before - 1, before, before + 1]
            .into_iter()
            .enumerate()
        {
            let row = &analysis.rows[frame];
            let truth = flight.at(times[frame]).1.y;
            held[k / 2].add(analysis.value(row, Quantity::Vy).unwrap(), truth);
            held[2 + k / 2].add(analysis.value(row, Quantity::Ay).unwrap(), -G);
        }
        if let [bounce] = &analysis.bounces()[..] {
            let start = analysis.rows[0].state.time - times[0];
            held[4].add(bounce.before.unwrap().y, -4.0);
            held[5].add(bounce.after.unwrap().y, 4.0 * share);
            held[6].add(bounce.before.unwrap().x, 0.4);
            if let Ok(ratio) = bounce.ratio {
                held[7].add(ratio, share);
            }
            held[8].add(bounce.time.unwrap(), hit + start);
        }
    }
    held
}

fn told(name: &str, held: &[Tally]) {
    for (what, tally) in NAMES.iter().zip(held).filter(|(_, tally)| tally.total > 0) {
        println!(
            "PASSMARK {name}, {what}: {:.1} % of {}, {:.2} times the real error",
            100.0 * tally.share(),
            tally.total,
            tally.width()
        );
    }
}

/// Checks that every interval holds, and that none is needlessly wide.
fn check(name: &str, trial: &Trial, widest: f64) {
    let held = tally(trial, CLIPS);
    told(name, &held);
    for (what, tally) in NAMES.iter().zip(&held) {
        assert!(tally.share() >= 0.92, "{name}, {what}: {}", tally.share());
        assert!(tally.width() < widest, "{name}, {what}: {}", tally.width());
    }
}

#[test]
fn without_a_mark_the_speeds_beside_a_bounce_are_wrong() {
    let unmarked = Trial {
        is_marked: false,
        ..USUAL
    };
    let held = tally(&unmarked, 300);
    told("no mark", &held);
    assert!(held[..4].iter().all(|tally| tally.share() < 0.5));
}

#[test]
fn both_sides_of_a_marked_bounce_hold_for_even_and_uneven_times() {
    for (when, uneven) in [("even", 0.0), ("uneven", 0.6)] {
        for link in [0.0, 0.45, 0.85] {
            let trial = Trial {
                uneven,
                link,
                ..USUAL
            };
            check(&format!("{when} times, link {link}"), &trial, 4.0);
        }
        // A click has its own error each time, so nothing is hidden.
        let by_hand = Trial {
            is_followed: false,
            uneven,
            ..USUAL
        };
        check(&format!("{when} times, by hand"), &by_hand, 1.6);
    }
}

#[test]
fn few_points_on_a_side_still_hold() {
    for sides in [[3, 20], [20, 4], [5, 5], [8, 9]] {
        for link in [0.0, 0.85] {
            let trial = Trial {
                sides,
                link,
                uneven: 0.3,
                rate: 30.0,
                ..USUAL
            };
            check(&format!("{sides:?} points, link {link}"), &trial, 7.0);
        }
        let by_hand = Trial {
            sides,
            is_followed: false,
            uneven: 0.3,
            ..USUAL
        };
        check(&format!("{sides:?} points by hand"), &by_hand, 2.5);
    }
}

#[test]
fn a_wide_window_reaches_no_further_than_the_bounce() {
    let trial = Trial {
        window: 31,
        sides: [40, 40],
        uneven: 0.3,
        link: 0.45,
        ..USUAL
    };
    check("over 31 points", &trial, 16.0);
}

/// A ball dropped from 1.2 m that keeps 0.8 of its speed, followed without any error.
fn dropped(rate: f64, count: usize) -> (Flight, Vec<f64>, Project) {
    let flight = Flight::drop(1.2, 0.8);
    let mut rng = Noise::new(1);
    let times = times(count, rate, 0.0, &mut rng);
    let marks = followed(&flight, &times, 0..count, 0, 0.0, &mut rng);
    let exact = marks.into_iter().map(|(frame, mut mark)| {
        mark.pixel = bounced::pixel(flight.at(times[frame]).0);
        (frame, mark)
    });
    let project = project(rate, exact);
    (flight, times, project)
}

/// The frame after each hit that was filmed.
fn next_frames(flight: &Flight, times: &[f64]) -> Vec<usize> {
    let hits = flight.hits.iter();
    let next = hits.map(|(when, _)| times.partition_point(|t| t < when));
    next.filter(|next| *next < times.len()).collect()
}

#[test]
fn a_bounce_during_a_frame_or_over_several_leaves_those_frames_out() {
    let (flight, times, mut project) = dropped(60.0, 60);
    let next = next_frames(&flight, &times)[0];
    for bounce in [
        Bounce::after(next - 1),
        Bounce::during(next).unwrap(),
        Bounce {
            before: next - 2,
            after: next + 2,
        },
    ] {
        project.objects[0].bounces = vec![bounce];
        let analysis = analyse(&project);
        for row in &analysis.rows {
            let is_between = bounce.between().contains(&row.frame);
            let Some(speed) = row.state.velocity else {
                assert!(is_between, "frame {}", row.frame);
                continue;
            };
            assert!(!is_between, "frame {}", row.frame);
            let truth = flight.at(times[row.frame]).1;
            assert!((speed.y.value - truth.y).abs() < 1e-6, "{}", row.frame);
        }
        let found = &analysis.bounces()[0];
        let (before, after) = (found.before.unwrap(), found.after.unwrap());
        // Over several frames, each side ends beside the last that it has.
        let is_long = bounce.between().len() > 1;
        let halfway = |frame: usize| flight.at((times[frame] + times[frame + 1]) / 2.0).1.y;
        let truth = match is_long {
            true => [halfway(bounce.before), halfway(bounce.after - 1)],
            false => [flight.before(0).y, -0.8 * flight.before(0).y],
        };
        for (speed, truth) in [before.y, after.y].into_iter().zip(truth) {
            let off = (speed.value - truth).abs();
            assert!(off < 1.96 * speed.sigma, "{bounce:?}: {speed:?} {truth}");
            assert!(speed.sigma < 0.3, "{bounce:?}: {speed:?}");
        }
        assert!(!found.is_apart);
        let ratio = found.ratio.unwrap();
        assert!((ratio.value + truth[1] / truth[0]).abs() < 1.96 * ratio.sigma);
    }
}

#[test]
fn a_ball_that_is_clicked_again_at_the_bounce_holds_too() {
    let mut rng = Noise::new(23);
    let mut held = vec![Tally::default(); 4];
    let flight = Flight::drop(1.2, 0.8);
    for _ in 0..CLIPS {
        let times = times(50, 60.0, 0.3, &mut rng);
        let next = next_frames(&flight, &times)[0];
        let mut marks = followed(&flight, &times, 0..next, 0, 0.45, &mut rng);
        marks.extend(followed(&flight, &times, next..50, 1, 0.45, &mut rng));
        let mut project = project(60.0, marks);
        project.objects[0].bounces = vec![Bounce::after(next - 1)];
        let bounce = &analyse(&project).bounces()[0];
        assert!(!bounce.is_apart);
        let truth = flight.before(0).y;
        let zero = times[0];
        held[0].add(bounce.before.unwrap().y, truth);
        held[1].add(bounce.after.unwrap().y, -0.8 * truth);
        held[2].add(*bounce.ratio.as_ref().unwrap(), 0.8);
        held[3].add(bounce.time.unwrap(), flight.hits[0].0 - zero);
    }
    for (what, tally) in ["before", "after", "ratio", "time"].iter().zip(&held) {
        println!(
            "PASSMARK clicked again, {what}: {:.1} %",
            100.0 * tally.share()
        );
        assert!(tally.share() >= 0.92, "{what}: {}", tally.share());
    }
}

#[test]
fn sides_that_do_not_meet_are_told() {
    let (flight, times, mut project) = dropped(60.0, 60);
    let next = next_frames(&flight, &times)[0];
    project.objects[0].bounces = vec![Bounce::after(next - 1)];
    assert!(!analyse(&project).bounces()[0].is_apart);
    for (_, mark) in project.objects[0].marks.range_mut(next..) {
        mark.pixel = mark.pixel + Point::new(0.0, 40.0);
    }
    assert!(analyse(&project).bounces()[0].is_apart);
}

#[test]
fn only_a_vertical_bounce_has_a_ratio() {
    let ratio = |velocity: Point, share: Point| {
        let flight = Flight {
            place: Point::new(1.0, 1.0),
            velocity,
            gravity: 0.0,
            hits: vec![(0.33, share)],
        };
        let mut rng = Noise::new(2);
        let times = times(40, 60.0, 0.0, &mut rng);
        let marks = followed(&flight, &times, 0..40, 0, 0.0, &mut rng);
        let mut project = project(60.0, marks);
        project.objects[0].bounces = vec![Bounce::after(19)];
        analyse(&project).bounces()[0]
            .ratio
            .map(|ratio| ratio.value)
    };
    let sideways = ratio(Point::new(2.0, 0.0), Point::new(-0.7, 1.0));
    assert_eq!(sideways, Err(NoRatio::NotVertical));
    let slowed = ratio(Point::new(0.0, -2.0), Point::new(1.0, 0.5));
    assert_eq!(slowed, Err(NoRatio::NotVertical));
    let up = ratio(Point::new(0.5, -2.0), Point::new(1.0, -0.6)).unwrap();
    assert!((up - 0.6).abs() < 0.05, "{up}");
}

#[test]
fn a_bounce_without_points_on_a_side_says_nothing_of_it() {
    let (_, _, mut project) = dropped(60.0, 60);
    project.objects[0].bounces = vec![Bounce::after(57), Bounce::after(900)];
    let bounces = analyse(&project).bounces();
    assert!(bounces[0].before.is_ok());
    assert_eq!(bounces[0].after, Err(NoSpeed::TooFew));
    assert_eq!(bounces[0].ratio, Err(NoRatio::OneSide));
    assert_eq!(
        (bounces[1].time, bounces[1].before),
        (None, Err(NoSpeed::TooFew))
    );
    project.objects[0].marks.clear();
    assert_eq!(analyse(&project).bounces().len(), 2);
}

#[test]
fn the_error_of_the_scale_is_in_the_speeds_and_not_in_the_ratio() {
    let (_, _, mut project) = dropped(60.0, 60);
    project.objects[0].bounces = vec![Bounce::after(29)];
    let found = |scale: Scale| {
        let mut project = project.clone();
        project.calibration.scale = Some(scale);
        analyse(&project).bounces()[0].clone()
    };
    let line = |pixels: f64| Scale::Line {
        a: Point::new(10.0, 10.0),
        b: Point::new(10.0, 10.0 + pixels),
        length: pixels / bounced::METRE,
    };
    let (long, short) = (found(line(400.0)), found(line(20.0)));
    let speed = |bounce: &tracker_core::analysis::AtBounce| bounce.before.unwrap().y;
    assert!(speed(&short).sigma > 5.0 * speed(&long).sigma);
    let ratio = |bounce: &tracker_core::analysis::AtBounce| bounce.ratio.unwrap();
    assert!((ratio(&short).sigma / ratio(&long).sigma - 1.0).abs() < 1e-6);
    // A rectangle corrects the picture, so no one fraction is the error of every length.
    let corner = |x: f64, y: f64| bounced::pixel(Point::new(x, y));
    let sheet = found(Scale::Rectangle {
        corners: [
            corner(0.0, 0.0),
            corner(1.0, 0.0),
            corner(1.0, 1.5),
            corner(0.0, 1.5),
        ],
        width: 1.0,
        height: 1.5,
    });
    assert!((speed(&sheet).value - speed(&long).value).abs() < 1e-3);
    assert!(speed(&sheet).sigma > speed(&long).sigma);
    assert!(ratio(&sheet).sigma > ratio(&long).sigma);
}

#[test]
fn a_curve_uses_one_side_and_says_so() {
    let (flight, times, mut project) = dropped(60.0, 60);
    let next = next_frames(&flight, &times)[0];
    let choice = |between| FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between,
    };
    let bend = |project: &Project, between| {
        let analysis = analyse(project);
        let (fit, notes) = analysis.fit_with_notes(choice(between)).unwrap();
        let between = analysis.fitted_between(choice(between)).unwrap();
        (fit.parameters[2], notes.concat(), between)
    };
    let (across, notes, _) = bend(&project, None);
    assert!((across.value.abs() - G / 2.0).abs() > 0.5 && !notes.contains("bounce"));
    project.objects[0].bounces = vec![Bounce::after(next - 1)];
    let (one, notes, (from, to)) = bend(&project, None);
    assert!((one.value + G / 2.0).abs() < 1e-6 || (one.value + G).abs() < 1e-6);
    assert!(notes.contains("A bounce is marked"), "{notes}");
    let zero = times[0];
    let longer = if next * 2 >= 60 {
        (0, next - 1)
    } else {
        (next, 59)
    };
    let expected = (times[longer.0] - zero, times[longer.1] - zero);
    assert!((from - expected.0).abs() < 1e-9 && (to - expected.1).abs() < 1e-9);
    // A stretch on one side is just as it was chosen.
    let (other, notes, _) = bend(&project, Some((times[0], times[next - 1])));
    assert!((other.value - one.value).abs() < 1e-6 && !notes.contains("bounce"));
}

#[test]
fn a_gradient_and_an_area_use_one_side_too() {
    let (flight, times, mut project) = dropped(60.0, 60);
    let next = next_frames(&flight, &times)[0];
    project.objects[0].bounces = vec![Bounce::after(next - 1)];
    let analysis = analyse(&project);
    let (at, places) = analysis.readings(Quantity::Y);
    for k in [next - 1, next] {
        let slope = gradient(&at, &places, at[k], 7).unwrap().reading;
        assert!((slope.value - flight.at(times[k]).1.y).abs() < 1e-6);
    }
    // Under a speed is the way it went. Only the step across the bounce is a straight line.
    let (at, speeds) = analysis.readings(Quantity::Vy);
    let fall = area(&at, &speeds, at[2], at[next - 1]).unwrap().reading;
    let way = flight.at(times[next - 1]).0.y - flight.at(times[2]).0.y;
    assert!((fall.value - way).abs() < 1e-6, "{} {way}", fall.value);
}

#[test]
fn few_points_beside_a_bounce_are_told() {
    let (_, _, mut project) = dropped(60.0, 60);
    project.objects[0].bounces = vec![Bounce::after(57)];
    let notes = analyse(&project).notes.concat();
    let told = "2 points have no speed or acceleration";
    assert!(notes.contains(told) && notes.contains("on one side of a bounce"));
}

#[test]
fn marks_are_kept_in_the_project_file() {
    let (_, _, mut project) = dropped(60.0, 60);
    let plain = String::from_utf8(project.to_bytes().unwrap()).unwrap();
    // So a file from before there were marks reads the same, and stays the same when saved.
    assert!(!plain.contains("bounces"));
    assert_eq!(Project::from_bytes(plain.as_bytes()).unwrap(), project);
    project.objects[0].bounces = vec![Bounce::after(20), Bounce::during(41).unwrap()];
    let bytes = project.to_bytes().unwrap();
    assert_eq!(Project::from_bytes(&bytes).unwrap(), project);
}

#[test]
fn damaged_marks_are_refused() {
    let (_, _, mut project) = dropped(60.0, 60);
    project.objects[0].bounces = vec![Bounce::after(20)];
    let bytes = project.to_bytes().unwrap();
    let written: Value = serde_json::from_slice(&bytes).unwrap();
    let mark = |before: Value, after: Value| json!({"before": before, "after": after});
    let last = project.clip.frames - 1;
    let many: Vec<Value> = (0..300).map(|_| mark(json!(1), json!(2))).collect();
    for wrong in [
        json!([mark(json!(20), json!(20))]),
        json!([mark(json!(21), json!(20))]),
        json!([mark(json!(last), json!(last + 1))]),
        json!([mark(json!(1), json!(u64::MAX))]),
        json!([mark(json!(u64::MAX), json!(0))]),
        json!([mark(json!(-1), json!(3))]),
        json!([mark(json!(1.5), json!(3))]),
        json!([mark(json!(null), json!(3))]),
        json!([mark(json!(20), json!(23)), mark(json!(22), json!(25))]),
        json!([mark(json!(30), json!(31)), mark(json!(20), json!(21))]),
        json!(many),
        json!("all"),
        json!(null),
    ] {
        let mut changed = written.clone();
        changed["objects"][0]["bounces"] = wrong.clone();
        let read = Project::from_bytes(&serde_json::to_vec(&changed).unwrap());
        assert!(matches!(read, Err(ProjectError::Damaged(_))), "{wrong}");
    }
}

#[test]
fn whoever_gets_the_numbers_is_told_of_the_marks() {
    let (_, _, mut project) = dropped(60.0, 60);
    project.objects[0].bounces = (1..8).map(|k| Bounce::after(6 * k)).collect();
    let analysis = analyse(&project);
    // It is what the user did, and nothing to warn of.
    assert!(!analysis.notes.concat().contains("is marked"));
    let notes = csv(&analysis.table(), Decimal::Point);
    assert!(
        notes.contains("between frames 6 and 7, 12 and 13"),
        "{notes}"
    );
    assert!(notes.contains("and in 2 more places"), "{notes}");
}
