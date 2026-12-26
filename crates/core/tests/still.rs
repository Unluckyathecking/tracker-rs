//! When it is said that an object hardly moved, and when it is not.

use std::f64::consts::TAU;
use tracker_core::analysis::Analysis;
use tracker_core::fit::{Doubt, Model};
use tracker_core::follow::{Run, Target};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, ClipRange, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::video::{Codec, Video, encode};

const RATE: f64 = 60.0;
const MARKS: usize = 41;
/// Widths of the pictures, all in the shape of a film.
const WIDTHS: [usize; 4] = [640, 1280, 1920, 3840];

/// The error of a click, which is a point on a screen that is 800 across.
fn click(width: usize) -> f64 {
    width as f64 / 800.0
}

/// How places are found: the real scatter, what tracking says it is, and how much of an
/// error the next frame keeps.
#[derive(Clone, Copy)]
struct Finding {
    scatter: f64,
    stated: f64,
    link: f64,
}

const SHARP: Finding = Finding {
    scatter: 0.05,
    stated: 0.02,
    link: 0.0,
};
const LINKED: Finding = Finding {
    link: 0.85,
    ..SHARP
};
/// A faint object, whose errors tracking states three times too small.
const FAINT: Finding = Finding {
    scatter: 0.3,
    stated: 0.1,
    link: 0.0,
};

fn empty(width: usize, frames: usize) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width,
        height: width * 9 / 16,
        frames,
        rate: RATE,
    });
    project.objects.push(TrackedObject::new("Ball"));
    project
}

/// Follow from a click in the first of these frames. `path` is in pixels from the middle of
/// the picture, at a time in seconds from the start of the film.
fn follow(
    project: &mut Project,
    frames: std::ops::Range<usize>,
    path: impl Fn(f64) -> Point,
    finding: Finding,
    rng: &mut Noise,
) {
    let middle = Point::new(project.clip.width as f64, project.clip.height as f64) * 0.5;
    let run = project.objects[0].next_run();
    let start = frames.start;
    let Finding {
        scatter,
        stated,
        link,
    } = finding;
    let mut off = Point::new(0.0, 0.0);
    for frame in frames {
        let is_click = frame == start;
        let new = if is_click {
            1.0
        } else {
            (1.0 - link * link).sqrt()
        };
        off = off * link + Point::new(rng.gaussian(), rng.gaussian()) * (scatter * new);
        let time = frame as f64 / RATE;
        let mark = Mark {
            cov: Cov2::round(if is_click { 0.0 } else { stated }),
            run: Some(run),
            ..Mark::by_hand(time, middle + path(time) + off, 12.0)
        };
        project.put(0, frame, mark);
    }
}

fn followed(width: usize, path: impl Fn(f64) -> Point, finding: Finding, seed: u64) -> Project {
    let mut project = empty(width, MARKS);
    follow(&mut project, 0..MARKS, path, finding, &mut Noise::new(seed));
    project
}

fn at_rest(_: f64) -> Point {
    Point::new(0.0, 0.0)
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

/// Whether it is said. A curve must say the same, and first.
fn is_still(project: &Project) -> bool {
    let analysis = analyse(project);
    let is_still = analysis.doubts.contains(&Doubt::HardlyMoved);
    assert_eq!(analysis.table().doubts(), analysis.doubts);
    let choice = FitChoice {
        axis: Axis::Y,
        model: Model::Line,
        between: None,
    };
    let fit = analysis.fit(choice).unwrap();
    assert_eq!(fit.doubts.first() == Some(&Doubt::HardlyMoved), is_still);
    is_still
}

#[test]
fn something_at_rest_is_told_however_long_it_was_followed() {
    for count in [5, MARKS, 1000] {
        for (width, seed) in WIDTHS.iter().flat_map(|w| (0..20).map(move |s| (*w, s))) {
            for finding in [SHARP, LINKED] {
                let mut project = empty(width, count);
                let mut rng = Noise::new(seed);
                follow(&mut project, 0..count, at_rest, finding, &mut rng);
                assert!(is_still(&project), "{count} marks, {width} wide, {seed}");
            }
        }
    }
}

/// How far each motion goes in the time of 41 frames, and how often it is told.
#[test]
fn how_often_made_up_motions_are_told() {
    const SEEDS: u64 = 20;
    let length = (MARKS - 1) as f64 / RATE;
    // From one corner of the way to the other, in errors of a click.
    let ways = [0.0, 0.25, 0.5, 0.75, 1.0, 1.1, 1.25, 1.5, 2.0, 5.0, 100.0];
    for (name, path) in [
        (
            "steady",
            (|s: f64| Point::new(0.8 * s, 0.6 * s)) as fn(f64) -> Point,
        ),
        ("falling", |s| Point::new(0.0, s * s)),
        ("thrown up and back", |s| {
            Point::new(0.0, 4.0 * s * (s - 1.0))
        }),
        ("swinging twice", |s| {
            Point::new(0.5 * (2.0 * TAU * s).cos(), 0.0)
        }),
        ("at rest, then moving", |s| {
            Point::new((5.0 * s - 4.0).max(0.0), 0.0)
        }),
        ("coming to rest", |s| {
            Point::new(1.0 - (1.0 - s).powi(4), 0.0)
        }),
    ] {
        for way in ways {
            let mut told = 0;
            for (width, seed) in WIDTHS.iter().flat_map(|w| (0..SEEDS).map(move |s| (*w, s))) {
                let path = |t: f64| path(t / length) * (way * click(width));
                let finding = if seed % 2 == 0 { SHARP } else { LINKED };
                told += u64::from(is_still(&followed(width, path, finding, seed)));
            }
            let all = SEEDS * WIDTHS.len() as u64;
            println!("PASSMARK hardly moved, {name}, {way} errors of a click: {told} of {all}");
            if way == 0.0 {
                assert_eq!(told, all, "{name}");
            }
            // The places scatter as well, by a tenth of that error in the smallest picture.
            if way >= 1.25 {
                assert_eq!(told, 0, "{name}, {way}");
            }
        }
    }
}

/// The errors of a faint object can hide more than a click does, and then that counts.
#[test]
fn motion_that_cannot_be_told_from_errors_is_told() {
    let way = |far: f64| move |t: f64| Point::new(far * t * RATE / (MARKS - 1) as f64, 0.0);
    // The limit is 2.4 pixels here, and a click is only out by 0.8. Worked out from the
    // scatter alone, 99.1 % at rest are below it, and none that go 5 pixels.
    for (far, most, least) in [(0.0, 200, 190), (5.0, 0, 0)] {
        let is_told = |seed: &u64| is_still(&followed(640, way(far), FAINT, *seed));
        let told = (0..200).filter(is_told).count();
        println!("PASSMARK hardly moved, faint, {far} px: {told} of 200");
        assert!((least..=most).contains(&told), "{far} px: {told}");
    }
}

#[test]
fn an_object_that_rests_and_then_moves_is_not_told() {
    let from = 38.5 / RATE;
    let path = |t: f64| Point::new(600.0 * (t - from).max(0.0), 0.0);
    let mut project = followed(1920, path, SHARP, 1);
    assert!(!is_still(&project), "in its last two frames");

    // The user looks only at the part where it rests.
    project.range = Some(ClipRange {
        start: 0,
        end: 30,
        step: std::num::NonZeroUsize::MIN,
    });
    assert!(!is_still(&project));
    project.range = None;
    project.objects[0].left_out = (39..MARKS).collect();
    assert!(!is_still(&project));

    // It is clicked again when it moves, or marked by hand.
    let mut rng = Noise::new(2);
    let mut again = empty(1920, MARKS);
    follow(&mut again, 0..36, at_rest, SHARP, &mut rng);
    assert!(is_still(&again));
    let mut by_hand = again.clone();
    let fast = |t: f64| Point::new(600.0 * (t - 36.0 / RATE), 0.0);
    follow(&mut again, 36..MARKS, fast, SHARP, &mut rng);
    assert!(!is_still(&again));
    for frame in 36..MARKS {
        let time = frame as f64 / RATE;
        let place = Point::new(960.0, 540.0) + fast(time);
        by_hand.put(0, frame, Mark::by_hand(time, place, 12.0));
    }
    assert!(!is_still(&by_hand));
}

#[test]
fn motion_across_the_curve_counts_too() {
    // `is_still` fits the height, which stays the same.
    let level = followed(640, |t| Point::new(100.0 * t, 0.0), SHARP, 3);
    assert!(!is_still(&level));
}

/// Clicking a fast ball again and again can take hold of what is behind it each time.
#[test]
fn clicks_that_each_take_hold_of_something_at_rest_are_told() {
    let mut rng = Noise::new(4);
    let mut project = empty(1920, 60);
    for (k, start) in [0, 20, 40].into_iter().enumerate() {
        let place = Point::new(0.0, 90.0 * k as f64);
        follow(&mut project, start..start + 20, |_| place, SHARP, &mut rng);
    }
    assert!(is_still(&project));
}

/// Whoever clicks a fast ball twice for one place each, and then gets the wall behind it, has
/// the wall in the curve.
#[test]
fn clicks_before_something_at_rest_do_not_show_that_it_moved() {
    let fast = |t: f64| Point::new(20.0 * t * RATE - 400.0, 0.0);
    for alone in [[0, 1], [10, 11], [10, 21]] {
        let mut rng = Noise::new(7);
        let mut project = empty(1920, MARKS);
        let mut wall = 0;
        for frame in alone {
            follow(&mut project, wall..frame, at_rest, SHARP, &mut rng);
            follow(&mut project, frame..frame + 1, fast, SHARP, &mut rng);
            wall = frame + 1;
        }
        follow(&mut project, wall..MARKS, at_rest, SHARP, &mut rng);
        assert_eq!(project.objects[0].marks.len(), MARKS);
        assert!(is_still(&project), "{alone:?}");
    }

    // One of them, and a place put by hand.
    let mut rng = Noise::new(8);
    let mut project = empty(1920, MARKS);
    follow(&mut project, 0..1, fast, SHARP, &mut rng);
    project.put(
        0,
        1,
        Mark::by_hand(1.0 / RATE, Point::new(960.0, 540.0), 12.0),
    );
    follow(&mut project, 2..MARKS, at_rest, SHARP, &mut rng);
    assert!(is_still(&project));
}

/// The wall was followed first, and it is still in the curve.
#[test]
fn clicks_after_the_wall_was_followed_do_not_show_that_it_moved() {
    let mut rng = Noise::new(9);
    let mut project = empty(1920, MARKS);
    follow(&mut project, 0..MARKS - 2, at_rest, SHARP, &mut rng);
    let ball = |t: f64| Point::new(20.0 * t * RATE - 400.0, 0.0);
    for frame in [MARKS - 2, MARKS - 1] {
        follow(&mut project, frame..frame + 1, ball, SHARP, &mut rng);
    }
    assert!(is_still(&project));
}

/// A ball rests, is struck and lost, and is then found in one frame for each click.
#[test]
fn clicks_on_a_ball_that_was_struck_or_let_go_show_that_it_moved() {
    // How far it goes in some frames after the last one at rest, in pixels.
    let motions = [
        (
            "struck",
            (|k| Point::new(36.0 * k, 0.0)) as fn(f64) -> Point,
        ),
        ("struck and slowed", |k| {
            Point::new(60.0 * k - 0.5 * k * k, 0.0)
        }),
        ("thrown", |k| Point::new(30.0 * k, 1.5 * k * k - 30.0 * k)),
        ("falling", |k| Point::new(0.0, 5.0 * k * k)),
    ];
    for (name, way) in motions {
        let mut told = [0; 2];
        for seed in 0..50 {
            let mut rng = Noise::new(seed);
            // It goes at some moment before the next picture, and is clicked soon after.
            let gone = 10.0 + rng.uniform();
            let first = 12 + (4.0 * rng.uniform()) as usize;
            let mut project = empty(1920, MARKS);
            follow(&mut project, 0..11, at_rest, SHARP, &mut rng);
            let mut unmoved = project.clone();
            let clicked = Finding {
                scatter: click(1920) / 2.0_f64.sqrt(),
                ..SHARP
            };
            for frame in first..first + 3 {
                let path = |t: f64| way((t * RATE - gone).max(0.0));
                follow(&mut project, frame..frame + 1, path, clicked, &mut rng);
                follow(&mut unmoved, frame..frame + 1, at_rest, SHARP, &mut rng);
            }
            told[0] += u32::from(is_still(&project));
            told[1] += u32::from(is_still(&unmoved));
        }
        let [moved, unmoved] = told;
        println!("PASSMARK hardly moved, {name}, then clicked: {moved} of 50; at rest: {unmoved}");
        assert_eq!(told, [0, 50], "{name}");
    }
}

/// The wall was followed, and then a ball was clicked that had long gone past.
#[test]
fn clicks_on_a_ball_far_from_the_wall_that_was_followed_are_told() {
    let mut told = 0;
    for seed in 0..200 {
        let mut rng = Noise::new(seed);
        let mut within = |a: f64, b: f64| a + (b - a) * rng.uniform();
        let (speed, turn) = (within(10.0, 60.0), within(0.0, TAU));
        // The first click took hold of what was behind the ball, so it began there.
        let end = within(6.0, 30.0) as usize;
        let first = end + within(0.0, 5.0) as usize;
        let mut project = empty(1920, MARKS);
        follow(&mut project, 0..end, at_rest, SHARP, &mut rng);
        let ball = |t: f64| Point::new(speed * t * RATE, 0.0).rotated(turn);
        for frame in first..first + 3 {
            follow(&mut project, frame..frame + 1, ball, SHARP, &mut rng);
        }
        told += u32::from(is_still(&project));
    }
    println!("PASSMARK hardly moved, wall, then a ball: {told} of 200 told");
    assert_eq!(told, 200);
}

#[test]
fn nothing_is_said_of_few_marks_or_of_places_put_by_hand() {
    let mut rng = Noise::new(5);
    let mut short = empty(1920, MARKS);
    follow(&mut short, 0..4, at_rest, SHARP, &mut rng);
    assert!(!is_still(&short));
    let mut by_hand = empty(1920, MARKS);
    for frame in 0..MARKS {
        let mark = Mark::by_hand(frame as f64 / RATE, Point::new(960.0, 540.0), 12.0);
        by_hand.put(0, frame, mark);
    }
    assert!(!is_still(&by_hand));
}

/// A ball that falls past a pattern on the wall, filmed with noise and compressed.
#[test]
fn a_click_on_the_wall_behind_a_falling_ball_is_told() {
    const BALL: f64 = 250.0;
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let centre = |k: u64| {
        let t = k as f64 / RATE;
        Point::new(BALL, 30.0 + 0.5 * 1800.0 * t * t)
    };
    let path = std::env::temp_dir().join(format!("tracker-still-{}.mp4", std::process::id()));
    let pictures = (0..MARKS as u64).map(|k| {
        let pose = Pose {
            centre: centre(k),
            angle: 0.0,
        };
        scene.render(pose, k)
    });
    encode(&path, RATE, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    let video = Video::open(&path).unwrap();
    let [wall, ball] = [
        // The ball passes beside this part of the wall.
        (Point::new(BALL + 70.0, 200.0), 40.0),
        (centre(0), scene.radius),
    ]
    .map(|(at, radius)| {
        let mut project = Project::new(Clip::of(&video));
        project.objects.push(TrackedObject::new("Ball"));
        let target = Target {
            at,
            radius: Some(radius),
        };
        for step in Run::start(&video, 0, usize::MAX, target, 0).unwrap() {
            project.record(0, &step.unwrap());
        }
        let marks = &project.objects[0].marks;
        let far = |k: fn(Point) -> f64| {
            let places = || marks.values().map(|mark| k(mark.pixel));
            places().fold(f64::MIN, f64::max) - places().fold(f64::MAX, f64::min)
        };
        let (across, down) = (far(|p| p.x), far(|p| p.y));
        println!(
            "PASSMARK {} marks, {across:.3} by {down:.3} px",
            marks.len()
        );
        assert!(marks.len() > MARKS / 2, "{}", marks.len());
        project
    });
    std::fs::remove_file(&path).unwrap();
    assert!(is_still(&wall));
    assert!(!is_still(&ball));
}

/// A ball is struck, and its picture is smeared so far that each click finds it only once.
#[test]
fn a_ball_that_was_struck_and_smeared_is_not_told() {
    const REST: usize = 12;
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let centre = |k: f64| Point::new(60.0 + 60.0 * (k - 11.4).max(0.0), 240.0);
    let path = std::env::temp_dir().join(format!("tracker-struck-{}.mkv", std::process::id()));
    let pictures = (0..20).map(|k| {
        let open = (0..16).map(|part| k as f64 + (f64::from(part) - 7.5) / 16.0);
        let poses = open.map(|k| Pose {
            centre: centre(k),
            angle: 0.0,
        });
        scene.render_blurred(&poses.collect::<Vec<_>>(), k)
    });
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    let video = Video::open(&path).unwrap();
    let mut project = Project::new(Clip::of(&video));
    project.objects.push(TrackedObject::new("Ball"));
    for (run, frame) in [0, REST, REST + 1, REST + 2].into_iter().enumerate() {
        let target = Target {
            at: centre(frame as f64),
            radius: Some(scene.radius),
        };
        for step in Run::start(&video, frame, usize::MAX, target, run as u32).unwrap() {
            project.record(0, &step.unwrap());
        }
        if run == 0 {
            assert!(is_still(&project), "it only rested so far");
        }
    }
    std::fs::remove_file(&path).unwrap();
    let marks = &project.objects[0].marks;
    assert_eq!(marks.len(), REST + 3, "one place for each click");
    assert!(!is_still(&project));
}
