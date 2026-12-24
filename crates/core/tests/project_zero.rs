//! Where time and height count from, whatever order the marks were made in.

use tracker_core::analysis::Analysis;
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::follow::Step;
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{Axis, Clip, ClipRange, FitChoice, Mark, Project, TrackedObject};

const RATE: f64 = 25.0;
const G: f64 = 9.81;
/// The frame in which it is let go.
const START: usize = 5;

/// Dropped from rest at 100 pixels a metre.
fn falling(frame: usize) -> Mark {
    let t = (frame as f64 - START as f64) / RATE;
    let place = Point::new(200.0, 50.0 + 100.0 * G * t * t / 2.0);
    Mark::by_hand(frame as f64 / RATE, place, 9.0)
}

fn empty() -> Project {
    let mut project = Project::new(Clip {
        name: "drop.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: RATE,
    });
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(200.0, 0.0),
        length: 2.0,
    });
    project.objects = vec![TrackedObject::new("Ball"), TrackedObject::new("Trolley")];
    project
}

fn marked(frames: impl IntoIterator<Item = usize>) -> Project {
    let mut project = empty();
    for frame in frames {
        project.put(0, frame, falling(frame));
    }
    project
}

fn table(project: &Project, object: usize) -> Analysis {
    project.analyse(&project.objects[object]).unwrap()
}

/// That zero is at `frame`, for a ball let go in frame `START`.
fn counts_from(project: &Project, frame: usize) {
    let height = |frame: usize| -falling(frame).pixel.y / 100.0;
    let rows = table(project, 0).rows;
    assert_eq!(rows.len(), project.objects[0].marks.len());
    for row in rows {
        let time = (row.frame as f64 - frame as f64) / RATE;
        let up = height(row.frame) - height(frame);
        assert!((row.state.time - time).abs() < 1e-9, "{row:?}");
        assert!((row.state.position.y.value - up).abs() < 1e-9, "{row:?}");
        assert!(row.state.position.x.value.abs() < 1e-9, "{row:?}");
    }
}

#[test]
fn a_first_mark_made_again_is_still_the_first() {
    let mut project = marked(START..START + 10);
    let before = table(&project, 0);
    counts_from(&project, START);
    project.objects[0].marks.remove(&START);
    counts_from(&project, START + 1);
    project.put(0, START, falling(START));
    counts_from(&project, START);
    assert_eq!(table(&project, 0), before);
    // It starts from rest, and falls as things do.
    let start = &before.rows[0].state;
    assert_eq!(start.time, 0.0);
    assert!(start.velocity.unwrap().y.value.abs() < 1e-6);
    let curve = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    };
    let found = table(&project, 0).fit(curve).unwrap();
    for (p, truth) in found.parameters.iter().zip([0.0, 0.0, -G]) {
        assert!((p.value - truth).abs() < 1e-6, "{p:?} is not {truth}");
    }
}

#[test]
fn a_mark_before_the_first_takes_its_place() {
    let mut project = marked(START + 3..START + 10);
    counts_from(&project, START + 3);
    project.put(0, START, falling(START));
    counts_from(&project, START);
}

#[test]
fn the_order_of_marking_does_not_matter() {
    let forwards = marked(START..START + 10);
    let backwards = marked((START..START + 10).rev());
    assert_eq!(table(&forwards, 0), table(&backwards, 0));
}

#[test]
fn starting_again_starts_from_the_new_marks() {
    let mut project = marked(START..START + 10);
    project.objects[0].marks.clear();
    assert!(table(&project, 0).rows.is_empty());
    for frame in [START + 8, START + 6, START + 7] {
        project.put(0, frame, falling(frame));
    }
    counts_from(&project, START + 6);
}

#[test]
fn every_object_counts_from_the_earliest_mark_of_any() {
    let mut project = marked(START + 2..START + 10);
    project.put(1, START, falling(START));
    counts_from(&project, START);
    assert_eq!(table(&project, 1).rows[0].state.time, 0.0);
    project.objects.remove(1);
    counts_from(&project, START + 2);
}

#[test]
fn leaving_out_the_first_mark_changes_no_other_number_of_time_or_place() {
    let mut project = marked(START..START + 10);
    let before = table(&project, 0).rows;
    project.objects[0].left_out = [START].into();
    let after = table(&project, 0).rows;
    assert_eq!(after.len(), before.len() - 1);
    for (a, b) in after.iter().zip(&before[1..]) {
        assert_eq!((a.frame, a.state.time), (b.frame, b.state.time));
        assert_eq!(a.state.position.y.value, b.state.position.y.value);
    }
    // So the first line left is not at zero.
    assert!((after[0].state.time - 1.0 / RATE).abs() < 1e-9);
}

#[test]
fn a_part_of_the_video_counts_from_its_own_first_mark() {
    let mut project = marked(START..START + 20);
    project.put(1, START, falling(START));
    let part = |start: usize, step: usize| ClipRange {
        start,
        end: START + 19,
        step: step.try_into().unwrap(),
    };
    // The first frame used by the last has no mark, so the next one that has counts.
    for (range, first) in [
        (part(START + 10, 1), START + 10),
        (part(START + 3, 4), START + 3),
        (part(START - 4, 3), START + 2),
    ] {
        project.range = Some(range);
        let rows = table(&project, 0).rows;
        assert_eq!(rows[0].frame, first);
        for row in rows {
            let time = (row.frame - first) as f64 / RATE;
            let up = (falling(first).pixel.y - falling(row.frame).pixel.y) / 100.0;
            assert!((row.state.time - time).abs() < 1e-9, "{row:?}");
            assert!((row.state.position.y.value - up).abs() < 1e-9, "{row:?}");
        }
    }
    project.range = None;
    counts_from(&project, START);
}

/// A run followed from a click in its first frame.
fn follow(project: &mut Project, frames: std::ops::Range<usize>, run: u32) {
    for frame in frames.clone() {
        let cov = Cov2::round(if frame == frames.start { 0.0 } else { 0.05 });
        let mark = Mark {
            cov,
            run: Some(run),
            ..falling(frame)
        };
        project.record(
            0,
            &Step {
                frame,
                found: Ok(mark),
                end: frames.end - 1,
                picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
            },
        );
    }
}

#[test]
fn a_run_followed_later_leaves_zero_where_it_was() {
    let mut project = marked([START]);
    follow(&mut project, START + 4..START + 10, 0);
    counts_from(&project, START);
    // A run before all the others, and then the first of all clicked again.
    let mut project = empty();
    follow(&mut project, START + 4..START + 10, 0);
    counts_from(&project, START + 4);
    follow(&mut project, START + 1..START + 4, 1);
    counts_from(&project, START + 1);
    follow(&mut project, START + 1..START + 9, 2);
    counts_from(&project, START + 1);
}

#[test]
fn zeros_placed_by_the_student_never_move() {
    let place = |project: &mut Project| {
        project.time_origin = Some(falling(START + 2).time);
        project.calibration.origin = Some(falling(START + 2).pixel);
    };
    let mut project = empty();
    place(&mut project);
    for frame in START + 1..START + 10 {
        project.put(0, frame, falling(frame));
        counts_from(&project, START + 2);
    }
    project.objects[0].marks.remove(&(START + 1));
    counts_from(&project, START + 2);
    project.objects[0].marks.remove(&(START + 2));
    counts_from(&project, START + 2);
    project.put(1, START, falling(START));
    project.put(0, START, falling(START));
    counts_from(&project, START + 2);
    follow(&mut project, START + 4..START + 9, 0);
    counts_from(&project, START + 2);
    project.objects[0].marks.clear();
    project.put(0, START + 7, falling(START + 7));
    counts_from(&project, START + 2);
    // Either can be placed without the other.
    project.time_origin = None;
    let state = table(&project, 0).rows[0].state;
    assert!((state.time - 7.0 / RATE).abs() < 1e-9);
    assert!((state.position.y.value + G * (49.0 - 4.0) / RATE.powi(2) / 2.0).abs() < 1e-9);
}

#[test]
fn a_saved_project_gives_the_same_table() {
    let mut project = marked(START..START + 10);
    project.objects[0].marks.remove(&START);
    project.put(1, START + 3, falling(START + 3));
    for placed in [false, true] {
        if placed {
            project.time_origin = Some(0.1);
            project.calibration.origin = Some(Point::new(7.0, 8.0));
        }
        let mut again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(again, project);
        // And goes on as the first would have.
        for project in [&mut project, &mut again] {
            project.put(0, START, falling(START));
        }
        for object in 0..2 {
            assert_eq!(table(&again, object), table(&project, object));
        }
    }
}

#[test]
fn a_file_that_holds_numbers_for_both_zeros_keeps_them() {
    let bytes = marked(START..START + 10).to_bytes().unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    value["time_origin"] = falling(START + 1).time.into();
    let place = falling(START + 1).pixel;
    value["calibration"]["origin"] = serde_json::json!({"x": place.x, "y": place.y});
    let mut project = Project::from_bytes(value.to_string().as_bytes()).unwrap();
    counts_from(&project, START + 1);
    project.objects[0].marks.remove(&START);
    counts_from(&project, START + 1);
}
