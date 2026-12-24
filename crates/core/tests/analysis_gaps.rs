//! Where points are missing.

use tracker_core::analysis::Gap;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};

const FRAMES: usize = 60;
const RATE: f64 = 60.0;

/// Thrown upwards, with 100 pixels to the metre.
fn place(frame: usize) -> Point {
    let t = frame as f64 / RATE;
    Point::new(100.0 + 150.0 * t, 300.0 - 100.0 * (5.0 * t - 4.905 * t * t))
}

fn by_hand(frame: usize) -> Mark {
    Mark::by_hand(frame as f64 / RATE, place(frame), 12.0)
}

/// Followed from a click, one for each run.
fn followed(frame: usize, run: u32) -> Mark {
    Mark {
        cov: Cov2::round(0.05),
        run: Some(run),
        ..by_hand(frame)
    }
}

fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: RATE,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

/// Followed from one click, but not in these frames.
fn without(missing: &[usize]) -> Project {
    let there = (0..FRAMES).filter(|frame| !missing.contains(frame));
    project(there.map(|frame| (frame, followed(frame, 0))))
}

fn gaps(project: &Project) -> Vec<Gap> {
    project.analyse(&project.objects[0]).unwrap().gaps
}

fn gap(after: usize, before: usize) -> Gap {
    Gap {
        after,
        before,
        first: after + 1,
        last: before - 1,
        missing: before - after - 1,
    }
}

#[test]
fn every_gap_is_listed_and_the_note_counts_the_same_frames() {
    let project = without(&[10, 11, 12, 20, 59]);
    assert_eq!(gaps(&project), [gap(9, 13), gap(19, 21)]);
    let notes = project.analyse(&project.objects[0]).unwrap().notes;
    let told = "4 frames between the first and last point have no position.";
    assert!(notes.iter().any(|note| note == told), "{notes:?}");
    assert_eq!(gaps(&without(&[])), []);
}

#[test]
fn frames_that_nobody_wanted_are_no_gap() {
    let mut project = without(&[10, 11, 12, 13, 14, 20]);
    project.objects[0].left_out = [10, 12, 14, 20, 30].into();
    let found = Gap {
        first: 11,
        last: 13,
        missing: 2,
        ..gap(9, 15)
    };
    assert_eq!(gaps(&project), [found]);

    let mut project = without(&[10, 11, 12, 13, 21]);
    project.range = Some(ClipRange {
        start: 0,
        end: FRAMES - 1,
        step: 2.try_into().unwrap(),
    });
    let found = Gap {
        first: 10,
        last: 12,
        missing: 2,
        ..gap(8, 14)
    };
    assert_eq!(gaps(&project), [found]);
}

#[test]
fn only_frames_that_were_searched_are_missing_beside_a_point_put_by_hand() {
    let mut project = project([
        (0, by_hand(0)),
        (10, by_hand(10)),
        (20, followed(20, 0)),
        (21, followed(21, 0)),
    ]);
    assert_eq!(gaps(&project), []);
    project.objects[0].missed = [5, 15, 17].into();
    let found = Gap {
        first: 15,
        last: 17,
        missing: 2,
        ..gap(10, 20)
    };
    assert_eq!(gaps(&project), [found]);
}
