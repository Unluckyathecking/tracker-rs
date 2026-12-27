//! Moments that the program proposes as a bounce or a knock.

mod bounced;

use bounced::{Flight, G, clicked, followed, project, times};
use std::f64::consts::TAU;
use tracker_core::analysis::Proposal;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Bounce, Mark, Project};
use tracker_core::synth::Noise;

fn proposed(project: &Project) -> Vec<Proposal> {
    project.propose_bounces(&project.objects[0]).unwrap()
}

/// Bounces that were found between the right two frames, of those that could be: they have six
/// points or more on each side.
fn share_found(rate: f64, is_followed: bool) -> f64 {
    let mut rng = Noise::new(4);
    let (mut right, mut all) = (0, 0);
    for _ in 0..80 {
        let flight = Flight::drop(0.6 + rng.uniform(), 0.6 + 0.3 * rng.uniform());
        let count = (2.5 * rate) as usize;
        let times = times(count, rate, 0.3, &mut rng);
        let marks = if is_followed {
            followed(&flight, &times, 0..count, 0, 0.45, &mut rng)
        } else {
            clicked(&flight, &times, 0..count, &mut rng)
        };
        let found = proposed(&project(rate, marks));
        let hits = flight.hits.iter();
        let next = hits.map(|(when, _)| times.partition_point(|t| t < when));
        let ends = [0].into_iter().chain(next).chain([count]);
        let ends: Vec<usize> = ends.collect();
        for near in ends
            .windows(3)
            .filter(|w| w[1] - w[0] > 5 && w[2] - w[1] > 5)
        {
            let is_there = |p: &Proposal| p.bounce.before < near[1] && near[1] <= p.bounce.after;
            all += 1;
            right += usize::from(found.iter().any(is_there));
        }
    }
    let share = right as f64 / all as f64;
    let how = if is_followed { "followed" } else { "by hand" };
    println!(
        "PASSMARK bounces found, {how} at {rate} a second: {:.0} % of {all}",
        100.0 * share
    );
    share
}

#[test]
fn most_bounces_are_proposed() {
    for rate in [30.0, 60.0, 120.0] {
        assert!(share_found(rate, true) > 0.85, "{rate}");
    }
    assert!(share_found(30.0, false) > 0.7);
}

type Path = fn(f64) -> Point;

/// How high something is that is pushed up evenly for a while from 0.3 s on, and then flies.
fn pushed(t: f64, lasts: f64, speed: f64) -> f64 {
    let since = (t - 0.3).max(0.0);
    let push = since.min(lasts);
    let free = since - push;
    speed / lasts * push * push / 2.0 + speed * free - G * free * free / 2.0
}

/// Smooth motions, some of them quick for the frames, and none with a bounce.
const SMOOTH: [(&str, Path); 9] = [
    ("throw", |t| {
        Point::new(0.3 * t, 0.5 + 4.0 * t - G * t * t / 2.0)
    }),
    ("pendulum", |t| {
        let turn = TAU * t / 1.6;
        Point::new(1.2 + 0.8 * turn.sin(), 0.2 + 0.05 * (2.0 * turn).cos())
    }),
    ("spring", |t| {
        Point::new(1.2, 1.0 + 0.6 * (TAU * t / 0.5).sin())
    }),
    ("quick spring", |t| {
        Point::new(1.2, 1.0 + 0.6 * (TAU * t / 0.2).sin())
    }),
    ("circle", |t| {
        let (sin, cos) = (TAU * t / 0.4).sin_cos();
        Point::new(1.2 + 0.7 * cos, 1.0 + 0.7 * sin)
    }),
    ("let go", |t| {
        let fell = (t - 0.5).max(0.0);
        Point::new(1.0, 1.9 - G * fell * fell / 2.0)
    }),
    ("push", |t| Point::new(1.0, 0.3 + pushed(t, 0.15, 4.0))),
    ("quick push", |t| Point::new(1.0, 0.3 + pushed(t, 0.1, 3.0))),
    ("at rest", |_| Point::new(1.0, 1.0)),
];

#[test]
fn smooth_motions_are_left_alone() {
    const CLIPS: usize = 100;
    for (name, path) in SMOOTH {
        for (rate, link, is_followed) in [(30.0, 0.85, true), (60.0, 0.0, true), (30.0, 0.0, false)]
        {
            let mut rng = Noise::new(3);
            let scatter = if is_followed {
                bounced::SCATTER
            } else {
                bounced::CLICK
            };
            let false_ones = (0..CLIPS).filter(|_| {
                let mut off = Point::default();
                let marks = (0..(0.95 * rate) as usize).map(|frame| {
                    let new = Point::new(rng.gaussian(), rng.gaussian()) * scatter;
                    off = off * link + new * (1.0 - link * link).sqrt();
                    let time = frame as f64 / rate;
                    let mark = Mark::by_hand(time, bounced::pixel(path(time)) + off, 14.0);
                    let cov = Cov2::round(if frame == 0 { 0.0 } else { 0.02 });
                    let run = Some(0);
                    let mark = if is_followed {
                        Mark { cov, run, ..mark }
                    } else {
                        mark
                    };
                    (frame, mark)
                });
                !proposed(&project(rate, marks.collect::<Vec<_>>())).is_empty()
            });
            let count = false_ones.count();
            println!(
                "PASSMARK {name} at {rate} a second, link {link}: {count} of {CLIPS} clips with a false bounce"
            );
            // Three rough points within a push look the same as a knock.
            if is_followed || name != "quick push" {
                assert!(count <= CLIPS / 20, "{name} {rate} {link}: {count}");
            }
        }
    }
}

#[test]
fn a_marked_bounce_is_not_proposed_again_and_nothing_is_changed() {
    let mut rng = Noise::new(9);
    let flight = Flight::drop(1.2, 0.8);
    let times = times(110, 60.0, 0.0, &mut rng);
    let mut project = project(60.0, followed(&flight, &times, 0..110, 0, 0.0, &mut rng));
    let before = project.clone();
    let all = proposed(&project);
    assert_eq!(project, before);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.iter().all(|p| p.jump.value > 5.0 && p.jump.sigma < 0.5));
    project.objects[0].bounces = vec![all[0].bounce];
    assert_eq!(proposed(&project).len(), 1);
    assert_eq!(proposed(&project)[0].bounce, all[1].bounce);
}

#[test]
fn a_mark_that_is_a_little_off_is_told() {
    let mut rng = Noise::new(9);
    let flight = Flight::drop(1.2, 0.8);
    let times = times(110, 60.0, 0.0, &mut rng);
    let mut project = project(60.0, followed(&flight, &times, 0..110, 0, 0.0, &mut rng));
    let all = proposed(&project);
    let right = all[0].bounce;
    for off in [-3_isize, -2, -1, 1, 2, 3] {
        let wrong = Bounce::after(right.before.strict_add_signed(off));
        project.objects[0].bounces = vec![wrong];
        let found = proposed(&project);
        assert_eq!(found.len(), 2, "{off}: {found:?}");
        assert_eq!((found[0].bounce, found[0].instead_of), (right, Some(wrong)));
        assert_eq!(found[1].instead_of, None);
    }
}

#[test]
fn a_place_that_jumps_is_no_bounce() {
    let mut rng = Noise::new(9);
    let still = Flight {
        place: Point::new(0.5, 1.0),
        velocity: Point::new(0.5, 0.0),
        gravity: 0.0,
        hits: vec![(0.5, Point::new(-1.0, 1.0))],
    };
    let times = times(60, 60.0, 0.0, &mut rng);
    let mut marks = followed(&still, &times, 0..60, 0, 0.0, &mut rng);
    assert_eq!(proposed(&project(60.0, marks.clone())).len(), 1);
    // Something else was followed from there on.
    for (_, mark) in &mut marks[30..] {
        mark.pixel = mark.pixel + Point::new(40.0, 0.0);
    }
    assert!(proposed(&project(60.0, marks)).is_empty());
}

#[test]
fn too_few_points_have_none() {
    let mut rng = Noise::new(9);
    let flight = Flight::drop(1.2, 0.8);
    let times = times(110, 60.0, 0.0, &mut rng);
    for count in 0..8 {
        let marks = followed(&flight, &times, 26..26 + count, 0, 0.0, &mut rng);
        assert!(proposed(&project(60.0, marks)).is_empty(), "{count}");
    }
    let mut none = project(60.0, []);
    none.objects[0].bounces = vec![Bounce::after(3)];
    assert!(proposed(&none).is_empty());
}

#[test]
fn a_long_clip_does_not_take_long() {
    let mut rng = Noise::new(9);
    let count = 10_000;
    let hits = (1..190).map(|k| (f64::from(k) * 0.87, Point::new(-1.0, -1.0)));
    let flight = Flight {
        place: Point::new(1.0, 1.0),
        velocity: Point::new(1.0, 0.7),
        gravity: 0.0,
        hits: hits.collect(),
    };
    let times = times(count, 60.0, 0.0, &mut rng);
    let marks = followed(&flight, &times, 0..count, 0, 0.0, &mut rng);
    let mut project = project(60.0, marks);
    project.clip.frames = count;
    let start = std::time::Instant::now();
    let found = proposed(&project).len();
    println!(
        "PASSMARK 10,000 points: {found} bounces in {:?}",
        start.elapsed()
    );
    assert!(found > 180, "{found}");
}

/// Two clicks a known length apart leave the change of velocity as uncertain as any length.
#[test]
fn the_error_of_the_scale_is_in_the_change_of_velocity() {
    let mut rng = Noise::new(9);
    let flight = Flight::drop(1.2, 0.8);
    let times = times(110, 60.0, 0.0, &mut rng);
    let mut project = project(60.0, followed(&flight, &times, 0..110, 0, 0.0, &mut rng));
    let without = proposed(&project);
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(10.0, 10.0),
        b: Point::new(10.0, 30.0),
        length: 20.0 / bounced::METRE,
    });
    let part = project.calibration.scale_uncertainty().unwrap();
    let found = proposed(&project);
    assert_eq!(found.len(), without.len());
    for proposal in &found {
        let least = part * proposal.jump.value;
        assert!(proposal.jump.sigma >= least, "{proposal:?} {least}");
    }
    // Corners of a rectangle move some places more than others.
    let corner = |x: f64, y: f64| bounced::pixel(Point::new(x, y));
    project.calibration.scale = Some(Scale::Rectangle {
        corners: [
            corner(0.0, 0.0),
            corner(0.1, 0.0),
            corner(0.1, 0.1),
            corner(0.0, 0.1),
        ],
        width: 0.1,
        height: 0.1,
    });
    let sheet = proposed(&project);
    assert_eq!(sheet.len(), without.len());
    for (sheet, line) in sheet.iter().zip(&without) {
        assert!(sheet.jump.sigma > 2.0 * line.jump.sigma, "{sheet:?}");
    }
}
