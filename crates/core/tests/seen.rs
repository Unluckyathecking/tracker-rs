//! The places that a collision is worked out from.

use std::num::NonZeroUsize;
use tracker_core::analysis::Seen;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};

/// 100 pixels to the metre, and an object seen in frames 0 to 19.
fn project() -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    });
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(200.0, 0.0),
        length: 2.0,
    });
    project.objects.push(TrackedObject::new("Trolley"));
    for frame in 0..20 {
        let place = Point::new(50.0 + 10.0 * frame as f64, 100.0);
        // Nothing is known about the error in the frame that was clicked.
        let error = if frame == 0 { 0.0 } else { 0.05 };
        let mark = Mark {
            cov: Cov2::round(error),
            run: Some(3),
            ..Mark::by_hand(frame as f64 / 30.0, place, 14.0)
        };
        project.put(0, frame, mark);
    }
    project
}

fn seen(project: &Project) -> Vec<Seen> {
    project.seen(&project.objects[0]).unwrap()
}

#[test]
fn places_are_in_real_units_with_their_own_errors() {
    let seen = seen(&project());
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

#[test]
fn they_are_the_ones_that_the_table_uses() {
    let mut project = project();
    project.objects[0].left_out.insert(5);
    project.range = Some(ClipRange {
        start: 2,
        end: 15,
        step: NonZeroUsize::MIN,
    });
    // Slow motion, filmed at four times the speed.
    project.filmed_at = Some(120.0);
    let seen = seen(&project);
    let frames: Vec<usize> = seen.iter().map(|one| one.frame).collect();
    let expected: Vec<usize> = (2..=15).filter(|frame| *frame != 5).collect();
    assert_eq!(frames, expected);
    assert!((seen[1].sample.time - 1.0 / 120.0).abs() < 1e-9);
    let rows = project.analyse(&project.objects[0]).unwrap().rows;
    assert_eq!(rows.len(), seen.len());
    for (row, one) in rows.iter().zip(&seen) {
        assert_eq!(row.frame, one.frame);
        assert_eq!(row.state.time, one.sample.time);
        assert_eq!(row.state.position.x.value, one.sample.position.x);
    }
}
