//! Lengths that are known, without a window.

use super::model::KEY;
use super::*;
use crate::model::testing::{followed, opened, place, session as empty};
use std::f64::consts::TAU;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Bounce, Mark, TrackedObject};
use tracker_core::synth::Noise;

/// Followed in this many runs, with errors that go along from one picture to the next.
fn track(runs: u32, noise: f64, place: impl Fn(f64) -> Point) -> Session {
    const LINK: f64 = 0.7;
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    let mut rng = Noise::new(7);
    let mut error = Point::default();
    let each = opened.clip.times.len().div_ceil(runs as usize);
    for (frame, time) in opened.clip.times.iter().enumerate() {
        let own = Point::new(rng.gaussian(), rng.gaussian()) * noise;
        error = error * LINK + own * (1.0 - LINK * LINK).sqrt();
        let mark = Mark {
            cov: Cov2::round(noise.max(0.01)),
            run: Some((frame / each) as u32 + 1),
            ..Mark::by_hand(*time, place(*time) + error, 12.0)
        };
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    Session::new(opened)
}

fn circle(t: f64) -> Point {
    Point::new(320.0, 240.0) + Point::new(100.0, 0.0).rotated(1.5 * TAU * t)
}

/// Over the 59 steps of the clip.
const ROUND: f64 = 100.0 * 1.5 * TAU * 59.0 / 60.0;

fn end(session: &Session) -> Measured {
    *Work::of(session).unwrap().rows.last().unwrap()
}

fn holds(found: Measured, truth: f64) -> bool {
    (found.value - truth).abs() <= 1.96 * found.sigma
}

#[test]
fn the_way_round_a_circle_is_its_circumference() {
    let session = track(1, 0.0, circle);
    let work = Work::of(&session).unwrap();
    assert_eq!(work.rows.len(), 60);
    assert_eq!(work.rows[0].value, 0.0);
    assert!(work.rows.is_sorted_by(|a, b| a.value < b.value));
    assert!(
        (end(&session).value - ROUND).abs() < 0.5,
        "{:?}",
        end(&session)
    );
    // The change of place is far less.
    assert!(circle(59.0 / 60.0).distance(circle(0.0)) < 250.0);
}

/// Adding up the steps between the places gives far too much.
#[test]
fn noise_does_not_lengthen_the_path() {
    let slow = |t: f64| Point::new(100.0 + 60.0 * t, 200.0);
    let session = track(1, 1.0, slow);
    let marks = &session.object().marks;
    let steps = marks.values().zip(marks.values().skip(1));
    let added: f64 = steps.map(|(a, b)| a.pixel.distance(b.pixel)).sum();
    assert!(added > 80.0, "{added}");
    assert!(holds(end(&session), 59.0), "{:?}", end(&session));
}

#[test]
fn an_object_at_rest_goes_nowhere_much() {
    let found = end(&track(1, 0.5, |_| Point::new(200.0, 200.0)));
    assert!(found.value < 2.0, "{found:?}");
}

/// The jump at a new click is no way that was gone, and the way through it is not lost.
#[test]
fn clicking_the_object_again_neither_adds_nor_loses() {
    for runs in [2, 6, 30] {
        let session = track(runs, 0.0, circle);
        let work = Work::of(&session).unwrap();
        assert_eq!(work.rows.len(), 60);
        assert!(holds(end(&session), ROUND), "{runs}: {:?}", end(&session));
        assert!(work.rows.is_sorted_by(|a, b| a.value <= b.value));
        assert!(work.notes.iter().any(|note| note.contains("clicked again")));
    }
    // One place clicked over and over.
    let still = end(&track(30, 0.0, |_| Point::new(200.0, 200.0)));
    assert_eq!(still.value, 0.0);
    assert!(still.sigma > 1.0);
}

/// The distance is in the project's unit, and the error of the scale is in its ±.
#[test]
fn a_scale_gives_metres_and_its_own_error() {
    let mut session = track(1, 0.0, circle);
    let pixels = end(&session);
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
    let metres = end(&session);
    assert!((metres.value - pixels.value / 100.0).abs() < 1e-9);
    let scale = session.project().calibration.scale_uncertainty().unwrap();
    assert!(metres.sigma >= scale * metres.value && scale > 0.0);
    assert!(model::reading(&session, metres).ends_with(" m"));
}

#[test]
fn the_column_comes_when_it_is_asked_for_and_can_be_undone() {
    let mut session = followed(0..0);
    let tool = PathTravelled::default();
    assert!(tool.columns(&session).is_empty());
    Settings::set_in_table(&mut session, true).unwrap();
    let columns = tool.columns(&session);
    assert_eq!((columns.len(), columns[0].len()), (1, 60));
    assert_eq!(columns[0].name, NAME);
    let said = format!("{:?}", columns[0]);
    for part in ["counted from the first point", "zigzag", "wander"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    session.undo();
    assert!(tool.columns(&session).is_empty());
    session.redo();
    assert_eq!(tool.columns(&session).len(), 1);
}

/// It goes up and comes down, and both count.
#[test]
fn a_throw_counts_both_ways() {
    let session = followed(0..0);
    let parts = 100_000;
    // Between the frames too, which `place` does not give.
    let at = |k: u32| {
        let t = 59.0 / 60.0 * f64::from(k) / f64::from(parts);
        let height = 5.0 * t - 0.5 * 9.81 * t * t;
        Point::new(150.0 * t, 100.0 * height)
    };
    let truth: f64 = (0..parts).map(|k| at(k).distance(at(k + 1))).sum();
    assert!(place(59).distance(place(0)) < 0.7 * truth);
    assert!((end(&session).value - truth).abs() < 1.0, "{truth}");
}

#[test]
fn a_gap_is_told() {
    let session = followed(20..30);
    let work = Work::of(&session).unwrap();
    assert_eq!(work.rows.len(), session.analysis().rows.len());
    let is_told = work
        .notes
        .iter()
        .any(|note| note.contains("missing 1 time"));
    assert!(is_told, "{:?}", work.notes);
}

#[test]
fn too_few_points_have_no_path() {
    let mut session = empty();
    assert!(Work::of(&session).unwrap_err().ends_with('.'));
    Settings::set_in_table(&mut session, true).unwrap();
    assert!(PathTravelled::default().columns(&session).is_empty());
}

#[test]
fn settings_from_a_later_version_are_left_as_they_are() {
    #[derive(Default, PartialEq, serde::Serialize, serde::Deserialize)]
    struct Later {
        in_table: bool,
        from: usize,
    }
    let mut session = followed(0..0);
    let later = Later {
        in_table: true,
        from: 7,
    };
    session.set_part(KEY, "", &later).unwrap();
    let before = session.project().clone();
    let tool = PathTravelled::default();
    assert!(tool.why_not(&session).is_some() && tool.columns(&session).is_empty());
    assert!(Settings::set_in_table(&mut session, false).is_err());
    assert_eq!(session.project(), &before);
}

/// A ball that is dropped 300 pixels and keeps 0.8 of its speed at the ground, and how far it
/// has gone. It hits the ground this much later than it is let go.
const HIT: f64 = 0.55;
const PULL: f64 = 2.0 * 300.0 / (HIT * HIT);

fn drop(late: f64, t: f64) -> (Point, f64) {
    let hit = HIT + late;
    let speed = PULL * hit;
    if t < hit {
        let gone = PULL * t * t / 2.0;
        return (Point::new(300.0, 50.0 + gone), gone);
    }
    let rise = 0.8 * speed * (t - hit) - PULL * (t - hit).powi(2) / 2.0;
    let fall = speed * hit / 2.0;
    (Point::new(300.0, 50.0 + fall - rise), fall + rise)
}

fn dropped(seed: u64, late: f64) -> Session {
    const LINK: f64 = 0.7;
    const NOISE: f64 = 0.1;
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    let mut rng = Noise::new(seed);
    let mut off = Point::default();
    for (frame, time) in opened.clip.times.iter().enumerate() {
        let own = Point::new(rng.gaussian(), rng.gaussian()) * NOISE;
        off = off * LINK + own * (1.0 - LINK * LINK).sqrt();
        let mark = Mark {
            cov: Cov2::round(0.05),
            run: Some(1),
            ..Mark::by_hand(*time, drop(late, *time).0 + off, 12.0)
        };
        object.marks.insert(frame, mark);
    }
    opened.project.objects.push(object);
    Session::new(opened)
}

/// The corner at the ground is part of the way, though no point shows it.
#[test]
fn the_way_at_a_marked_bounce_is_whole_and_within_its_uncertainty() {
    let clips = 150;
    for in_frame in [false, true] {
        let (mut beside, mut ends) = (0, 0);
        for seed in 0..clips {
            let late = (seed as f64 + 0.5) / clips as f64 / 60.0;
            let mut session = dropped(seed, late);
            // The bounce is in the time of the frame 33 until that of 34.
            let bounce = match in_frame {
                false => Bounce::after(((HIT + late) * 60.0) as usize),
                true => Bounce::during(33 + seed as usize % 2).unwrap(),
            };
            session.mark_bounce(bounce, None).unwrap();
            let work = Work::of(&session).unwrap();
            assert_eq!(work.rows.len(), 60);
            assert!(work.rows.is_sorted_by(|a, b| a.value <= b.value));
            assert!(
                work.notes
                    .iter()
                    .any(|note| note.contains("speed just before"))
            );
            assert!(!work.notes.iter().any(|note| note.contains("clicked again")));
            let rows = &session.analysis().rows;
            let truth = |k: usize| drop(late, rows[k].state.time).1;
            beside += usize::from(holds(work.rows[bounce.after], truth(bounce.after)));
            ends += usize::from(holds(work.rows[59], truth(59)));
        }
        println!("in a frame: {in_frame}, beside {beside}, end {ends} of {clips}");
        let least = clips as usize * 92 / 100;
        assert!(
            beside >= least && ends >= least,
            "{in_frame}: {beside}, {ends}"
        );
    }
}

/// With nothing known of the moment, the way is straight and the notes say what that leaves out.
#[test]
fn a_mark_with_many_points_inside_is_crossed_in_straight_steps() {
    let mut session = dropped(1, 0.0);
    let wide = Bounce {
        before: 30,
        after: 36,
    };
    session.mark_bounce(wide, None).unwrap();
    let work = Work::of(&session).unwrap();
    assert_eq!(work.rows.len(), 60);
    assert!(
        work.notes
            .iter()
            .any(|note| note.contains("taken as straight"))
    );
}

/// The error of the scale stretches the whole way alike, so it is no larger a part of the way
/// past a bounce than of any other.
#[test]
fn the_error_of_the_scale_is_counted_once_at_a_bounce() {
    let mut opened = opened();
    let mut object = TrackedObject::new("Ball");
    for (frame, time) in opened.clip.times.iter().enumerate() {
        let late = frame as f64 - 5.5;
        let pixel = Point::new(300.0, 400.0 - 4.0 * late.abs());
        let mark = Mark {
            cov: Cov2::round(0.001),
            run: Some(1),
            ..Mark::by_hand(*time, pixel, 12.0)
        };
        object.marks.insert(frame, mark);
    }
    // The fewest that show a speed on that side.
    object.marks.retain(|frame, _| *frame >= 3);
    object.bounces = vec![Bounce::after(5)];
    opened.project.objects.push(object);
    opened.project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 100.0),
        b: Point::new(110.0, 100.0),
        length: 0.1,
    });
    let part = opened.project.calibration.scale_uncertainty().unwrap();
    let session = Session::new(opened);
    let way = Work::of(&session).unwrap().rows[3];
    let found = way.sigma / way.value;
    assert!((found / part - 1.0).abs() < 0.01, "{found} {part}");
}
