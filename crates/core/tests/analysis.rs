//! From marks to a table, a curve and notes.

use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, ClipRange, FitChoice, Mark, Project, TrackedObject};

/// A mark every thirtieth of a second, 10 pixels further right each time.
fn mark(frame: usize) -> Mark {
    let place = Point::new(10.0 * frame as f64, 100.0);
    Mark::by_hand(frame as f64 / 30.0, place, 14.0)
}

fn tracked(frame: usize, run: u32) -> Mark {
    Mark {
        cov: Cov2::round(0.05),
        run: Some(run),
        ..mark(frame)
    }
}

fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

fn scaled(mut project: Project, pixels: f64) -> Project {
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(pixels, 0.0),
        length: pixels / 100.0,
    });
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn notes(project: &Project) -> String {
    analyse(project).notes.join("\n")
}

const ALONG: FitChoice = FitChoice {
    axis: Axis::X,
    model: Model::Line,
    between: None,
};

#[test]
fn a_table_has_a_line_for_each_mark() {
    let mut project = scaled(project((0..2).map(|k| (k, mark(k)))), 100.0);
    project.calibration.unit = "a,\"b".into();
    let csv = analyse(&project).csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 3);
    let start = "frame,video time (s),t (s),\"x (a,\"\"b)\",\"x 95% incl. scale (a,\"\"b)\",";
    assert!(lines[0].starts_with(start), "{}", lines[0]);
    // Two points give a position but no speed.
    assert!(lines[2].starts_with("1,0.03333333333333333,0.03333333333333333,0.1,"));
    assert!(lines[2].ends_with(",,,,,,,,,,,,,yes"), "{}", lines[2]);
}

#[test]
fn the_error_of_the_scale_is_added_once_at_the_end() {
    let marks = || (0..20).map(|k| (k, tracked(k, 0)));
    let loose = analyse(&scaled(project(marks()), 40.0));
    let exact = Analysis {
        scale_error: 0.0,
        ..loose.clone()
    };
    // Two clicks half a pixel out, over 40 pixels.
    let share = 0.5 * 2f64.sqrt() / 40.0;
    assert!((loose.scale_error - share).abs() < 1e-12);
    let row = &loose.rows[12];
    for q in [Quantity::X, Quantity::Vx, Quantity::Speed] {
        let (with, without) = (loose.value(row, q).unwrap(), exact.value(row, q).unwrap());
        assert_eq!(with.value, without.value);
        let expected = without.sigma.hypot(share * without.value);
        assert!((with.sigma - expected).abs() < 1e-12);
    }
    let (with, without) = (loose.fit(ALONG).unwrap(), exact.fit(ALONG).unwrap());
    let speed = without.parameters[1];
    assert!((speed.value - 3.0).abs() < 1e-6);
    let expected = speed.sigma.hypot(share * speed.value);
    assert!((with.parameters[1].sigma - expected).abs() < 1e-12);
    // In the table too, as half the width of a 95 % interval.
    let csv = loose.csv();
    let half: f64 = csv
        .lines()
        .nth(13)
        .unwrap()
        .split(',')
        .nth(4)
        .unwrap()
        .parse()
        .unwrap();
    assert!((half - 1.96 * loose.value(row, Quantity::X).unwrap().sigma).abs() < 1e-12);
}

#[test]
fn a_period_does_not_depend_on_the_scale() {
    let swing = |k: usize| {
        let t = k as f64 / 30.0;
        let place = Point::new(300.0 + 50.0 * (7.0 * t).sin(), 100.0);
        (
            k,
            Mark {
                pixel: place,
                ..tracked(k, 0)
            },
        )
    };
    let loose = analyse(&scaled(project((0..60).map(swing)), 10.0));
    let exact = Analysis {
        scale_error: 0.0,
        ..loose.clone()
    };
    let choice = FitChoice {
        model: Model::Sine,
        ..ALONG
    };
    let (with, without) = (loose.fit(choice).unwrap(), exact.fit(choice).unwrap());
    // Phase and period.
    assert_eq!(with.parameters[2..], without.parameters[2..]);
    assert!(with.parameters[1].sigma > 2.0 * without.parameters[1].sigma);
}

#[test]
fn the_chosen_part_stays_put_when_the_first_mark_goes() {
    let mut project = project((10..40).map(|k| (k, tracked(k, 0))));
    let choice = FitChoice {
        between: Some((0.49, 0.91)),
        ..ALONG
    };
    let before = analyse(&project);
    assert_eq!(before.rows[0].state.time, 0.0);
    let line = before.fit(choice).unwrap();
    // The curve's `t` is the one in the table.
    assert_eq!(line.start, 0.0);
    assert!((line.at(before.rows[9].state.time) - 90.0).abs() < 1e-6);
    project.objects[0].marks.remove(&10);
    let after = analyse(&project);
    assert_eq!(after.rows.len(), before.rows.len() - 1);
    // Time and place now count from the next mark, a frame and 10 pixels on.
    for (a, b) in after.rows.iter().zip(&before.rows[1..]) {
        assert_eq!((a.frame, a.video_time), (b.frame, b.video_time));
        assert!((b.state.time - a.state.time - 1.0 / 30.0).abs() < 1e-12);
    }
    // The same points are used, so the line is the same but for where it counts from.
    let moved = after.fit(choice).unwrap();
    for t in [0.0, 0.2, 0.7] {
        assert!((moved.at(t) + 10.0 - line.at(t + 1.0 / 30.0)).abs() < 1e-6);
    }
    let (new, old) = (moved.parameters[1], line.parameters[1]);
    assert!((new.value - old.value).abs() < 1e-6);
    assert!((new.sigma - old.sigma).abs() < 1e-9);
}

#[test]
fn slow_motion_is_put_back_to_life_speed() {
    let mut project = project((0..20).map(|k| (k, tracked(k, 0))));
    let speed = |p: &Project| analyse(p).rows[10].state.velocity.unwrap().x.value;
    assert!((speed(&project) - 300.0).abs() < 1e-6);
    project.filmed_at = Some(120.0);
    assert!((speed(&project) - 1200.0).abs() < 1e-6);
    project.clip.rate = 0.0;
    assert!((speed(&project) - 300.0).abs() < 1e-6);
    assert!(notes(&project).contains("does not say how fast it plays"));
}

#[test]
fn left_out_points_and_a_range_are_respected() {
    let mut project = project((0..30).map(|k| (k, tracked(k, 0))));
    project.objects[0].left_out = [5, 8, 50].into();
    project.range = Some(ClipRange {
        start: 2,
        end: 20,
        step: 3.try_into().unwrap(),
    });
    let analysis = analyse(&project);
    let frames: Vec<usize> = analysis.rows.iter().map(|r| r.frame).collect();
    assert_eq!(frames, [2, 11, 14, 17, 20]);
    let notes = analysis.notes.join("\n");
    assert!(notes.contains("left out 2 points"), "{notes}");
    assert!(!notes.contains("between the first"), "{notes}");
}

#[test]
fn notes_warn_about_scale_gaps_and_growth() {
    let marks = [0, 1, 2, 5, 6].map(|k| {
        let grown = Mark {
            radius: 14.0 + k as f64,
            ..tracked(k, 0)
        };
        (k, grown)
    });
    let text = notes(&project(marks));
    for part in ["in pixels", "2 frames between", "43 %"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(notes(&project([])), "");
    let short = scaled(project((0..9).map(|k| (k, tracked(k, 0)))), 20.0);
    assert!(notes(&short).contains("6.9 %"), "{}", notes(&short));
    let good = scaled(project((0..9).map(|k| (k, tracked(k, 0)))), 300.0);
    assert_eq!(notes(&good), "");
}

#[test]
fn losing_the_object_at_the_end_is_noted_however_soon_the_video_ends() {
    let mut project = project((0..9).map(|k| (k, tracked(k, 0))));
    project.objects[0].missed = [9].into();
    let text = notes(&project);
    assert!(
        text.contains("the last 1 frame searched, after frame 8"),
        "{text}"
    );
    project.objects[0].missed = (9..14).collect();
    assert!(notes(&project).contains("the last 5 frames searched"));
    // Found again later, so it is a gap and not the end.
    project.put(0, 14, tracked(14, 1));
    let text = notes(&project);
    assert!(!text.contains("searched"), "{text}");
    assert!(text.contains("5 frames between"), "{text}");
}

#[test]
fn frames_passed_over_between_places_put_by_hand_are_not_gaps() {
    let every_other = (20..40).step_by(2).map(|k| (k, mark(k)));
    let mut project = project((0..15).map(|k| (k, tracked(k, 0))).chain(every_other));
    // It was lost from 15 on, and only looked for by eye from 20 on.
    project.objects[0].missed = (15..25).collect();
    let text = notes(&project);
    assert!(text.contains("5 frames between"), "{text}");
    // One more passed over.
    project.objects[0].marks.retain(|k, _| *k >= 20);
    project.objects[0].marks.remove(&30);
    let text = notes(&project);
    assert!(!text.contains("between"), "{text}");
}

#[test]
fn clicking_again_is_noted() {
    let marks = (0..9).map(|k| (k, tracked(k, 0)));
    let more = (9..15).map(|k| (k, tracked(k, 4)));
    let text = notes(&project(marks.chain(more)));
    assert!(text.contains("clicked again 1 time"), "{text}");
}

#[test]
fn marks_that_cannot_be_used_do_not_shift_the_rest() {
    let mut project = project((0..12).map(|k| (k, tracked(k, 0))));
    let marks = &mut project.objects[0].marks;
    let spoil = |mark: &mut Mark, cov: Cov2| mark.cov = cov;
    let huge = Cov2 {
        xx: 1e308,
        xy: 1e308,
        yy: 1e308,
    };
    spoil(marks.get_mut(&3).unwrap(), huge);
    spoil(marks.get_mut(&5).unwrap(), Cov2::round(f64::NAN));
    marks.get_mut(&7).unwrap().time = f64::NAN;
    // Back in time.
    marks.get_mut(&9).unwrap().time = 0.0;
    let analysis = analyse(&project);
    for row in &analysis.rows {
        assert_eq!(row.state.position.x.value, 10.0 * row.frame as f64);
    }
    assert_eq!(analysis.rows.len(), 8);
    assert!(
        analysis
            .notes
            .join(" ")
            .contains("4 points could not be placed")
    );
    // Frame numbers as large as they come.
    let object = &mut project.objects[0];
    object.missed = [usize::MAX].into();
    object.marks.insert(usize::MAX, tracked(40, 0));
    assert_eq!(analyse(&project).rows.len(), 9);
}

#[test]
fn a_curve_is_named_for_its_axis() {
    let up = FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    };
    assert!(up.equation().starts_with("y"), "{}", up.equation());
    assert!(!up.equation().contains('x'), "{}", up.equation());
    assert_eq!(up.parameters()[0].0, "y0");
    assert_eq!(ALONG.parameters()[0].0, "x0");
}

#[test]
fn units_are_written_from_their_powers() {
    assert_eq!(Quantity::Ay.unit("m"), "m/s^2");
}
