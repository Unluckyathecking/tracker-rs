//! Which doubts a fit to marks made by hand comes with.

use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 30.0;
const CLICK: f64 = 0.5;

/// Marks on a thrown ball, the ones that `is_tracked` picks as if followed from a click.
fn thrown(count: usize, is_tracked: fn(usize) -> bool) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 100,
        rate: RATE,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    let mut rng = Noise::new(8);
    for frame in 0..count {
        let t = frame as f64 / RATE;
        let place = Point::new(80.0 + 200.0 * t, 400.0 - 600.0 * t + 1000.0 * t * t);
        let error = Point::new(rng.gaussian(), rng.gaussian()) * CLICK;
        let by_hand = Mark::by_hand(t, place + error, 14.0);
        let mark = if is_tracked(frame) {
            Mark {
                cov: Cov2::round(CLICK),
                run: Some(0),
                ..by_hand
            }
        } else {
            by_hand
        };
        project.put(0, frame, mark);
    }
    project
}

fn doubts(project: &Project, model: Model) -> Vec<Doubt> {
    let choice = FitChoice {
        axis: Axis::Y,
        model,
        between: None,
    };
    let analysis = project.analyse(&project.objects[0]).unwrap();
    analysis.fit(choice).unwrap().doubts
}

#[test]
fn few_marks_by_hand_raise_no_doubt() {
    for count in [6, 10, 15, 25] {
        let found = doubts(&thrown(count, |_| false), Model::Parabola);
        assert_eq!(found, [], "{count} marks");
    }
}

#[test]
fn the_same_points_raise_one_if_any_was_tracked() {
    for count in [6, 10, 15, 25] {
        let kinds: [fn(usize) -> bool; 3] = [|_| true, |frame| frame >= 3, |frame| frame == 2];
        for is_tracked in kinds {
            let found = doubts(&thrown(count, is_tracked), Model::Parabola);
            assert_eq!(found, [Doubt::TooShort], "{count} marks");
        }
    }
}

#[test]
fn marks_by_hand_still_show_that_the_curve_is_wrong() {
    let found = doubts(&thrown(25, |_| false), Model::Line);
    assert_eq!(found, [Doubt::Misses]);
}
