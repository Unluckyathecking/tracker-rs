//! Formulas that give the position itself, and how frames and pixels follow.

use crate::made::{PIXEL, check, model, path, project, texts, times};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::motion::{Axes, Motion, MotionError, MotionModel};

fn placed(axes: Axes, formulas: [&str; 2], numbers: &[(&str, f64)], last: usize) -> MotionModel {
    let formulas = texts(formulas);
    model(Motion::Position { axes, formulas }, numbers, last)
}

#[test]
fn x_and_y() {
    let numbers = [("A", 0.4), ("w", 5.0), ("x0", 0.1)];
    let found = path(&placed(Axes::Xy, ["x0 + 2*t", "A*sin(w*t)"], &numbers, 60));
    check("formulas for x and y", &found, |t| {
        let place = Point::new(0.1 + 2.0 * t, 0.4 * (5.0 * t).sin());
        (place, Point::new(2.0, 2.0 * (5.0 * t).cos()))
    });
    for moment in &found {
        // y runs down in the picture.
        let Point { x, y } = moment.position;
        let pixel = Point::new(320.0 + x / PIXEL, 240.0 - y / PIXEL);
        assert!(moment.pixel.unwrap().distance(pixel) < 1e-9);
        assert_eq!(moment.acceleration, None);
    }
}

#[test]
fn r_and_theta() {
    let found = path(&placed(Axes::Polar, ["0.5 + 0.2*t", "3*t"], &[], 60));
    check("spiral", &found, |t| {
        let (r, angle) = (0.5 + 0.2 * t, 3.0 * t);
        let (sin, cos) = angle.sin_cos();
        let velocity = Point::new(0.2 * cos - 3.0 * r * sin, 0.2 * sin + 3.0 * r * cos);
        (Point::new(r * cos, r * sin), velocity)
    });
}

/// `t` is the project's: in real seconds, from its zero.
#[test]
fn time_is_the_time_of_the_graphs() {
    let mut project = project();
    project.filmed_at = Some(240.0);
    project.time_origin = Some(0.5);
    // Uneven, as phones record it.
    let times: Vec<f64> = (0..100)
        .map(|k| (k as f64 + 0.3 * f64::from(k % 3)) / 60.0)
        .collect();
    let mut model = placed(Axes::Xy, ["t", "0"], &[], 80);
    model.first = 20;
    let found = project.predict(&model, &times).unwrap();
    let moments = &found.paths[0].moments;
    assert_eq!((moments.len(), found.unit.as_str()), (61, "m"));
    for (moment, frame) in moments.iter().zip(20..) {
        assert_eq!((moment.frame, moment.video_time), (frame, times[frame]));
        let real = (times[frame] - 0.5) / 4.0;
        assert!((moment.time - real).abs() < 1e-12);
        assert_eq!(moment.position.x, moment.time);
    }
}

#[test]
fn frames_have_to_be_there_and_in_order() {
    let model = placed(Axes::Xy, ["t", "0"], &[], 30);
    let run = |model: &MotionModel, times: &[f64]| project().predict(model, times).map(|_| ());
    assert_eq!(run(&model, &times(31)), Ok(()));
    assert_eq!(run(&model, &times(30)), Err(MotionError::NoFrames));
    let mut stuck = times(31);
    stuck[7] = stuck[6];
    assert_eq!(run(&model, &stuck), Err(MotionError::NoFrames));
    for (first, last) in [(5, 4), (6, 4), (0, usize::MAX), (usize::MAX, usize::MAX)] {
        let model = MotionModel {
            first,
            last,
            ..model.clone()
        };
        assert_eq!(run(&model, &times(31)), Err(MotionError::NoFrames));
    }
}

#[test]
fn a_formula_without_a_value_says_where() {
    let model = placed(Axes::Xy, ["t", "sqrt(0.25 - t)"], &[], 60);
    let refused = project().predict(&model, &times(61)).unwrap_err();
    let MotionError::NoValue { what, time } = &refused else {
        panic!("{refused}");
    };
    assert_eq!(what, "y");
    assert!((time - 16.0 / 60.0).abs() < 1e-12);
}

/// A floor seen at an angle, whose far edge is a horizon.
#[test]
fn what_the_camera_cannot_see_has_no_pixel() {
    let mut project = project();
    let corners = [
        (120.0, 460.0),
        (520.0, 460.0),
        (420.0, 260.0),
        (220.0, 260.0),
    ];
    project.calibration.scale = Some(Scale::Rectangle {
        corners: corners.map(|(x, y)| Point::new(x, y)),
        width: 2.0,
        height: 4.0,
    });
    project.calibration.origin = Some(Point::new(120.0, 460.0));
    // From far ahead to behind the camera.
    let model = placed(Axes::Xy, ["1", "50 - t"], &[], 6000);
    let found = project.predict(&model, &times(6001)).unwrap();
    let mapping = project.mapping().unwrap();
    let mut heights = Vec::new();
    for moment in &found.paths[0].moments {
        if let Some(pixel) = moment.pixel {
            assert!(mapping.to_world(pixel).distance(moment.position) < 1e-6);
            heights.push(pixel.y);
        } else {
            // It is seen all the way to beneath the picture.
            assert!(moment.position.y < -2.0, "{moment:?}");
        }
    }
    // Nearer is always lower, and never back above the horizon.
    assert!(heights.len() > 3000 && heights.len() < 6000);
    assert!(heights.windows(2).all(|w| w[0] < w[1]));
}
