//! A note when a video seems to repeat pictures, though its times look right.

use std::f64::consts::TAU;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const FRAMES: usize = 150;
/// A place for each time, for a motion that also has a size.
type Motion = fn(f64, f64) -> Point;
/// How well an object is followed, in pixels.
const FOLLOWED: f64 = 0.05;

/// The motion as it was found. `shows` is the moment that each picture is of, in frames.
struct Clicks<'a> {
    place: &'a dyn Fn(f64) -> Point,
    shows: &'a dyn Fn(usize) -> f64,
    time: &'a dyn Fn(usize) -> f64,
    by_hand: bool,
}

impl Clicks<'_> {
    fn note(&self, rng: &mut Noise) -> Option<String> {
        let clip = Clip {
            name: "a.mp4".into(),
            width: 1280,
            height: 720,
            frames: FRAMES,
            rate: 30.0,
        };
        let mut project = Project::new(clip);
        project.objects.push(TrackedObject::new("Ball"));
        let error = if self.by_hand { 0.5 } else { FOLLOWED };
        for frame in 0..FRAMES {
            let shaken = Point::new(rng.gaussian(), rng.gaussian()) * error;
            let place = (self.place)((self.shows)(frame) / 30.0) + shaken;
            let mark = Mark::by_hand((self.time)(frame), place, 9.0);
            let followed = Mark {
                cov: Cov2::round(FOLLOWED),
                run: Some(0),
                ..mark
            };
            project.put(0, frame, if self.by_hand { mark } else { followed });
        }
        let notes = project.analyse(&project.objects[0]).unwrap().notes;
        notes.into_iter().find(|n| n.contains("repeats pictures"))
    }
}

fn swing(time: f64) -> Point {
    Point::new(640.0 + 200.0 * (TAU * time / 1.7).sin(), 300.0)
}

fn even(frame: usize) -> f64 {
    frame as f64 / 30.0
}

/// Each picture shows its own moment, except that these show the one before.
fn repeating(frames: &[usize]) -> impl Fn(usize) -> f64 {
    move |frame| (frame - usize::from(frames.contains(&frame))) as f64
}

#[test]
fn a_series_of_repeated_pictures_is_pointed_out() {
    let mut rng = Noise::new(1);
    // The second has one by itself long before the others.
    for (frames, start) in [
        (
            &[24, 28, 50, 52, 54, 75, 78][..],
            "7 times. Several of these come close together from frame 24.",
        ),
        (
            &[24, 75, 78, 81],
            "4 times. Several of these come close together from frame 75.",
        ),
    ] {
        for by_hand in [false, true] {
            let clicks = Clicks {
                place: &swing,
                shows: &repeating(frames),
                time: &even,
                by_hand,
            };
            let note = clicks.note(&mut rng).unwrap();
            assert!(note.contains(start), "{note}");
            assert!(note.contains("one frame out") && note.contains("period"));
        }
    }
}

/// These mostly keep time, and an object can really stop for a moment.
#[test]
fn a_few_far_apart_are_not() {
    let mut rng = Noise::new(2);
    for frames in [&[24][..], &[24, 28], &[24, 52, 78, 103, 129]] {
        let clicks = Clicks {
            place: &swing,
            shows: &repeating(frames),
            time: &even,
            by_hand: false,
        };
        assert_eq!(clicks.note(&mut rng), None, "{frames:?}");
    }
}

/// Some phones write pictures at uneven times. A short step is then no sign of anything.
#[test]
fn uneven_times_are_not_repeats() {
    let mut rng = Noise::new(3);
    let moment = |frame: usize| frame as f64 - 0.9 * f64::from(u8::from(frame % 4 == 1));
    let time = |frame: usize| moment(frame) / 30.0;
    let clicks = |time| Clicks {
        place: &swing,
        shows: &moment,
        time,
        by_hand: false,
    };
    assert_eq!(clicks(&time).note(&mut rng), None);
    assert!(clicks(&even).note(&mut rng).is_some());
}

#[test]
fn an_object_that_moves_as_it_likes_is_not_blamed_on_the_video() {
    let motions: [(&str, Motion); 6] = [
        ("swing", |t, a| {
            Point::new(640.0 + 500.0 * a * (TAU * t / (0.5 + 2.0 * a)).sin(), 300.0)
        }),
        ("small swing", |t, a| {
            Point::new(640.0 + 20.0 * a * (TAU * t / 0.9).sin(), 300.0)
        }),
        ("bounces off walls", |t, a| {
            let way = (t * 900.0 * a) % 800.0;
            Point::new(200.0 + way.min(800.0 - way), 300.0)
        }),
        ("bounces on the floor", |t, a| {
            let t = t % (0.6 + a);
            Point::new(300.0, 100.0 + 900.0 * t * (0.6 + a - t))
        }),
        ("circle", |t, a| {
            let turn = 8.0 * a * t;
            Point::new(640.0 + 150.0 * turn.cos(), 360.0 + 150.0 * turn.sin())
        }),
        ("rest", |_, _| Point::new(300.0, 300.0)),
    ];
    let mut rng = Noise::new(4);
    for (name, motion) in motions {
        for by_hand in [false, true] {
            let blamed = (0..300).filter(|_| {
                let a = rng.uniform();
                let clicks = Clicks {
                    place: &|time| motion(time, a),
                    shows: &|frame| frame as f64,
                    time: &even,
                    by_hand,
                };
                clicks.note(&mut rng).is_some()
            });
            let blamed = blamed.count();
            println!("{name}, by hand {by_hand}: {blamed} of 300");
            assert_eq!(blamed, 0, "{name}");
        }
    }
}
