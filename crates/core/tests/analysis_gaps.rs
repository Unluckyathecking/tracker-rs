//! Where points are missing, and estimates of where the object was.

use tracker_core::analysis::{Analysis, Estimates, Gap, Quantity};
use tracker_core::calibration::{CLICK_SIGMA, Scale};
use tracker_core::follow::Step;
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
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

fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

/// What the first gap comes to.
fn estimate(project: &Project) -> (Analysis, Result<Estimates, String>) {
    let object = &project.objects[0];
    let analysis = project.analyse(object).unwrap();
    let estimates = analysis.estimate(project, object, &analysis.gaps[0], time);
    (analysis, estimates)
}

/// In metres, with a scale that is not certain.
fn scaled(mut project: Project) -> Project {
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(100.0, 0.0),
        length: 1.0,
    });
    project
}

#[test]
fn a_short_gap_is_estimated_close_to_where_the_object_was() {
    let project = scaled(without(&[20, 21, 22]));
    let (analysis, estimates) = estimate(&project);
    let estimates = estimates.unwrap();
    let frames: Vec<usize> = estimates.points.iter().map(|p| p.frame).collect();
    assert_eq!(frames, [20, 21, 22]);
    let first = place(0);
    for point in &estimates.points {
        assert!((point.pixel - place(point.frame)).length() < 0.05);
        assert_eq!(point.time(), time(point.frame));
        let truth = (place(point.frame) - first) * 0.01;
        for (quantity, truth) in [(Quantity::X, truth.x), (Quantity::Y, -truth.y)] {
            let value = analysis.estimated(point, quantity).unwrap();
            assert!(
                (value.value - truth).abs() < 1.96 * value.sigma,
                "{value:?}"
            );
        }
        for quantity in [Quantity::Vx, Quantity::Speed, Quantity::Ay] {
            assert_eq!(analysis.estimated(point, quantity), None);
        }
    }
    assert!(
        estimates
            .warning
            .starts_with("These are estimates, not measurements.")
    );
}

/// All of the error that the points beside it have, and more.
#[test]
fn an_estimate_is_no_more_certain_than_the_points_beside_it() {
    let mut project = scaled(without(&[20, 21, 22]));
    // So that no point is the zero, and each has the error of its click.
    project.calibration.origin = Some(Point::new(0.0, 0.0));
    let (analysis, estimates) = estimate(&project);
    let middle = estimates.unwrap().points[1];
    for quantity in [Quantity::X, Quantity::Y] {
        let sigma = |row: usize| analysis.value(&analysis.rows[row], quantity).unwrap().sigma;
        let estimated = analysis.estimated(&middle, quantity).unwrap().sigma;
        assert!(
            estimated > 0.95 * sigma(19),
            "{estimated} and {}",
            sigma(19)
        );
        let click = CLICK_SIGMA * 0.01;
        assert!(estimated > click, "{estimated}");
    }
}

/// A frame that was left out was left out for a reason.
#[test]
fn only_the_missing_frames_are_estimated() {
    let mut project = without(&[20, 22]);
    project.objects[0].left_out = [21].into();
    let points = estimate(&project).1.unwrap().points;
    let frames: Vec<usize> = points.iter().map(|p| p.frame).collect();
    assert_eq!(frames, [20, 22]);
}

#[test]
fn a_gap_that_cannot_be_estimated_says_what_to_do() {
    let bounced = |frame: usize| {
        let mut mark = followed(frame, 0);
        // Turned back somewhere in the gap.
        let turn = place(22).x;
        mark.pixel.x = if frame > 21 {
            2.0 * turn - mark.pixel.x
        } else {
            mark.pixel.x
        };
        (frame, mark)
    };
    let kept = |frame: &usize| !(20..23).contains(frame);
    let from_two = |frame: usize| (frame, followed(frame, u32::from(frame > 21)));
    for (project, why) in [
        (without(&[2, 3]), "Filling a gap needs at least 6"),
        (
            project((0..FRAMES).filter(kept).map(bounced)),
            "There may have been a bounce",
        ),
        (
            project((0..FRAMES).filter(kept).map(from_two)),
            "come from different clicks",
        ),
        (
            project([(0, followed(0, 0)), (55, followed(55, 0))]),
            "This gap is too long",
        ),
    ] {
        let refused = estimate(&project).1.unwrap_err();
        assert!(refused.contains(why), "{refused}");
        assert!(refused.contains("by hand"), "{refused}");
    }
}

/// The numbers come from a file.
#[test]
fn times_that_make_no_sense_are_refused() {
    let project = without(&[20, 21, 22]);
    let object = &project.objects[0];
    let analysis = project.analyse(object).unwrap();
    for wrong in [0.0, f64::NAN, 1e300] {
        let estimates = analysis.estimate(&project, object, &analysis.gaps[0], |_| wrong);
        assert!(estimates.is_err(), "{wrong}");
    }
}

/// Those around a miss, where following may have gone wrong.
#[test]
fn no_gap_is_estimated_from_places_that_nobody_has_checked() {
    let mut project = without(&[20, 21]);
    for (frames, why) in [
        (&[19][..], "The place in frame 19 may be wrong"),
        (&[17, 18, 19, 22], "Some places from frame 17 to 22 may be"),
    ] {
        project.objects[0].to_check = frames.iter().copied().collect();
        let refused = estimate(&project).1.unwrap_err();
        assert!(refused.contains(why), "{refused}");
        project.confirm(0, frames);
        assert!(estimate(&project).1.is_ok());
    }
    // A missing frame is no place to check, and following marks it too.
    project.objects[0].to_check = [20, 21].into();
    assert!(estimate(&project).1.is_ok());
}

/// Its error is not one fraction of every length, so it could not be told.
#[test]
fn no_gap_is_estimated_with_a_scale_from_marks_along_a_ruler() {
    let mut project = without(&[20, 21]);
    let marks: Vec<Point> = (0..7)
        .map(|n| Point::new(320.0, 440.0 - 66.0 * f64::from(n)))
        .collect();
    let marked = project.calibration.with_marks(&marks, 0.1).unwrap();
    project.calibration = marked.calibration;
    assert!(!project.calibration.marks_between.is_empty());
    let refused = estimate(&project).1.unwrap_err();
    assert!(refused.contains("marks along a ruler"), "{refused}");
}

/// Even if the new run misses the same frames, nobody has seen how that gap looks now.
#[test]
fn a_gap_that_is_followed_again_is_no_longer_to_be_filled() {
    let whole = without(&[20, 21, 40, 41]);
    for (click, end, left) in [
        (30, FRAMES - 1, vec![(19, 22)]),
        (10, 30, vec![(39, 42)]),
        (20, FRAMES - 1, vec![]),
        (50, FRAMES - 1, vec![(19, 22), (39, 42)]),
    ] {
        let mut project = whole.clone();
        project.objects[0].filled = [(19, 22), (39, 42)].into();
        let clicked = Mark {
            cov: Cov2::default(),
            ..followed(click, 1)
        };
        let step = Step {
            frame: click,
            found: Ok(clicked),
            end,
            picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
        };
        project.record(0, &step);
        let kept: Vec<(usize, usize)> = project.objects[0].filled.clone().into_iter().collect();
        assert_eq!(kept, left, "clicked in frame {click}");
    }
}
