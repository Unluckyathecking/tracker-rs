//! A project in metres with evenly timed frames, and short ways to write a model.

use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::motion::{
    Axes, Body, Forces, Law, Moment, Motion, MotionError, MotionModel, Number, Start,
};
use tracker_core::project::{Clip, Project};

pub const RATE: f64 = 60.0;
/// Metres.
pub const PIXEL: f64 = 0.01;

/// Axes in the middle of the picture, and 100 pixels to a metre.
pub fn project() -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 100_000,
        rate: RATE,
    });
    project.calibration.origin = Some(Point::new(320.0, 240.0));
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 400.0),
        b: Point::new(300.0, 400.0),
        length: 200.0 * PIXEL,
    });
    project
}

pub fn times(count: usize) -> Vec<f64> {
    (0..count).map(|k| k as f64 / RATE).collect()
}

pub fn texts([a, b]: [&str; 2]) -> [String; 2] {
    [a.into(), b.into()]
}

pub fn typed(place: [&str; 2], velocity: [&str; 2]) -> Start {
    Start::Typed {
        place: texts(place),
        velocity: texts(velocity),
    }
}

pub fn body(name: &str, formulas: [&str; 2], mass: &str, start: Start) -> Body {
    Body {
        name: name.into(),
        formulas: texts(formulas),
        mass: Some(mass.into()),
        start,
    }
}

pub fn model(motion: Motion, numbers: &[(&str, f64)], last: usize) -> MotionModel {
    let number = |(name, value): &(&str, f64)| Number {
        name: (*name).into(),
        value: *value,
    };
    MotionModel {
        name: "Ball".into(),
        numbers: numbers.iter().map(number).collect(),
        motion,
        first: 0,
        last,
    }
}

/// One body of 0.2 kg under forces along x and y.
pub fn pushed(
    formulas: [&str; 2],
    start: Start,
    numbers: &[(&str, f64)],
    last: usize,
) -> MotionModel {
    let motion = Motion::Forces(Forces {
        axes: Axes::Xy,
        law: Law::Force,
        bodies: vec![body("Ball", formulas, "0.2", start)],
        between: None,
    });
    model(motion, numbers, last)
}

/// The same with formulas for the acceleration, in either kind of axes.
pub fn accelerated(
    axes: Axes,
    formulas: [&str; 2],
    start: Start,
    numbers: &[(&str, f64)],
    last: usize,
) -> MotionModel {
    let motion = Motion::Forces(Forces {
        axes,
        law: Law::Acceleration,
        bodies: vec![Body {
            mass: None,
            ..body("Ball", formulas, "", start)
        }],
        between: None,
    });
    model(motion, numbers, last)
}

pub fn predict(model: &MotionModel) -> Result<Vec<Vec<Moment>>, MotionError> {
    let found = project().predict(model, &times(model.last + 1))?;
    Ok(found.paths.into_iter().map(|path| path.moments).collect())
}

/// The only body's path.
pub fn path(model: &MotionModel) -> Vec<Moment> {
    predict(model).unwrap().remove(0)
}

/// Furthest from the truth, in place and in velocity.
pub fn worst(path: &[Moment], truth: impl Fn(f64) -> (Point, Point)) -> (f64, f64) {
    path.iter().fold((0.0, 0.0), |(place, speed), moment| {
        let (p, v) = truth(moment.time);
        let velocity = moment.velocity.expect("a velocity");
        (
            place.max(moment.position.distance(p)),
            speed.max(velocity.distance(v)),
        )
    })
}

/// Far closer than anyone could see: a millionth of a pixel, and a micrometre a second.
pub fn check(name: &str, path: &[Moment], truth: impl Fn(f64) -> (Point, Point)) {
    let (place, speed) = worst(path, truth);
    println!("PASSMARK {name}: {place:.1e} m, {speed:.1e} m/s");
    assert!(place < 1e-6 * PIXEL, "{name}: {place}");
    assert!(speed < 1e-6, "{name}: {speed}");
}
