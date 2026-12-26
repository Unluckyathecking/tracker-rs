//! The places that a collision is worked out from.

use super::super::seen::{Seen, seen as places};
use super::*;
use std::num::NonZeroUsize;
use tracker_core::project::ClipRange;

/// 100 pixels to the metre, and an object seen in frames 0 to 19.
fn trolley() -> Project {
    let mut project = opened().project;
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(200.0, 0.0),
        length: 2.0,
    });
    project.calibration.unit = "m".into();
    let mut object = TrackedObject::new("Trolley");
    for frame in 0..20 {
        let place = Point::new(50.0 + 10.0 * frame as f64, 100.0);
        // Nothing is known about the error in the frame that was clicked.
        let error = if frame == 0 { 0.0 } else { 0.05 };
        let mark = Mark {
            cov: Cov2::round(error),
            run: Some(3),
            ..Mark::by_hand(frame as f64 / 30.0, place, 14.0)
        };
        object.marks.insert(frame, mark);
    }
    project.objects.push(object);
    project
}

fn seen(session: &Session) -> Vec<Seen> {
    places(session, &session.objects()[0]).unwrap()
}

#[test]
fn places_are_in_real_units_with_their_own_errors() {
    let seen = seen(&open(trolley()));
    assert_eq!(seen.len(), 20);
    for (frame, one) in seen.iter().enumerate() {
        let sample = one.sample;
        assert_eq!((one.frame, one.run), (frame, Some(3)));
        assert!((sample.time - frame as f64 / 30.0).abs() < 1e-9);
        assert!((sample.position.x - 0.1 * frame as f64).abs() < 1e-9);
        let error = sample.cov.sigma_x();
        assert!((error - 0.0005).abs() < 1e-5, "{error} in frame {frame}");
    }
}

/// A place put by hand is as uncertain as a click. So is the only one of its run, which
/// has its own error too.
#[test]
fn a_place_that_shares_no_click_has_the_error_of_one() {
    let mut project = trolley();
    let marks = &mut project.objects[0].marks;
    marks.get_mut(&5).unwrap().run = None;
    marks.get_mut(&7).unwrap().run = Some(4);
    let click = project.calibration.click_error() / 100.0;
    let seen = seen(&open(project));
    let error = |frame: usize| seen[frame].sample.cov.sigma_x();
    assert!((error(5) / click - 1.0).abs() < 1e-3, "{}", error(5));
    let both = click.hypot(0.0005);
    assert!((error(7) / both - 1.0).abs() < 1e-3, "{}", error(7));
    assert_eq!((seen[5].run, seen[7].run), (None, None));
}

#[test]
fn they_are_the_ones_that_the_table_uses() {
    let mut project = trolley();
    project.objects[0].left_out.insert(5);
    project.range = Some(ClipRange {
        start: 2,
        end: 15,
        step: NonZeroUsize::MIN,
    });
    // Slow motion, filmed at four times the speed.
    project.filmed_at = Some(4.0 * project.clip.rate);
    let session = open(project);
    let seen = seen(&session);
    let frames: Vec<usize> = seen.iter().map(|one| one.frame).collect();
    let expected: Vec<usize> = (2..=15).filter(|frame| *frame != 5).collect();
    assert_eq!(frames, expected);
    assert!((seen[1].sample.time - 1.0 / 120.0).abs() < 1e-9);
    let rows = &session.analysis().rows;
    assert_eq!(rows.len(), seen.len());
    for (row, one) in rows.iter().zip(&seen) {
        assert_eq!(row.frame, one.frame);
        assert_eq!(row.state.time, one.sample.time);
        assert_eq!(row.state.position.x.value, one.sample.position.x);
    }
}
