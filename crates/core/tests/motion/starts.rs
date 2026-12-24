//! Models that start from a tracked object.

use crate::made::{PIXEL, RATE, accelerated, project, pushed, times, typed};
use tracker_core::geom::{Measured, Point};
use tracker_core::motion::{Axes, Motion, MotionError, MotionModel, Start};
use tracker_core::project::{Mark, Project, TrackedObject};

const G: f64 = 9.81;

/// Metres from the middle of the picture.
fn thrown(t: f64) -> Point {
    Point::new(-2.0 + 3.0 * t, -1.0 + 5.0 * t - G * t * t / 2.0)
}

fn filmed() -> Project {
    let mut project = project();
    let mut ball = TrackedObject::new("Ball");
    ball.mass = Some(Measured::new(0.2, 0.001));
    project.objects.push(ball);
    for frame in 0..60 {
        let time = frame as f64 / RATE;
        let place = thrown(time);
        let pixel = Point::new(320.0 + place.x / PIXEL, 240.0 - place.y / PIXEL);
        project.put(0, frame, Mark::by_hand(time, pixel, 9.0));
    }
    project
}

fn from(name: &str, first: usize, last: usize) -> MotionModel {
    let start = Start::Object(name.into());
    let mut model = pushed(["0", "-m*g"], start, &[("g", G)], last);
    let Motion::Forces(forces) = &mut model.motion else {
        unreachable!()
    };
    forces.bodies[0].mass = None;
    model.first = first;
    model
}

#[test]
fn it_goes_on_as_the_object_did() {
    let project = filmed();
    let found = project.predict(&from("Ball", 12, 50), &times(60)).unwrap();
    let path = &found.paths[0];
    assert_eq!(path.moments.len(), 39);
    for moment in &path.moments {
        let truth = thrown(moment.time);
        assert!(moment.position.distance(truth) < 1e-8, "{moment:?}");
    }
    let start = path.start.unwrap();
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let row = analysis.rows.iter().find(|row| row.frame == 12).unwrap();
    let measured = row.state.velocity.unwrap();
    assert_eq!(start.velocity.x.value, measured.x.value);
    // With all of its uncertainty, for the window to show.
    assert!(start.velocity.x.sigma >= measured.x.sigma && start.position.x.sigma > 0.0);
    // One that is typed has none to show.
    let typed = pushed(["0", "0"], typed(["0", "0"], ["0", "0"]), &[], 5);
    let found = project.predict(&typed, &times(60)).unwrap();
    assert_eq!(found.paths[0].start, None);
}

#[test]
fn it_needs_a_place_and_a_speed_there() {
    let mut project = filmed();
    let refused =
        |project: &Project, model: &MotionModel| project.predict(model, &times(100)).unwrap_err();
    let name = || "\"Ball\"".to_owned();
    let ball = |frame| from("Ball", frame, frame + 5);
    let no_place = |frame| MotionError::NoPlace {
        name: name(),
        frame,
    };
    assert_eq!(refused(&project, &ball(70)), no_place(70));
    project.objects[0].left_out.insert(20);
    assert_eq!(refused(&project, &ball(20)), no_place(20));
    let other = MotionError::NoObject("\"Bell\"".into());
    assert_eq!(refused(&project, &from("Bell", 5, 9)), other);
    project.objects.push(TrackedObject::new("Ball"));
    assert_eq!(refused(&project, &ball(5)), MotionError::TwoObjects(name()));
    project.objects.pop();
    // Two places are too few for a speed.
    project.objects[0].marks.retain(|frame, _| *frame < 2);
    let no_speed = MotionError::NoSpeed {
        name: name(),
        frame: 0,
    };
    assert_eq!(refused(&project, &ball(0)), no_speed);
}

/// The mass of the object counts only where none is typed.
#[test]
fn the_mass_comes_from_the_object() {
    let mut project = filmed();
    let mut model = from("Ball", 0, 9);
    let push = |project: &Project, model: &MotionModel| {
        let found = project.predict(model, &times(60)).unwrap();
        found.paths[0].moments[0].acceleration.unwrap().x
    };
    let Motion::Forces(forces) = &mut model.motion else {
        unreachable!()
    };
    forces.bodies[0].formulas[0] = "1".into();
    assert!((push(&project, &model) - 5.0).abs() < 1e-12);
    let mut typed = model.clone();
    let Motion::Forces(forces) = &mut typed.motion else {
        unreachable!()
    };
    forces.bodies[0].mass = Some("0.5".into());
    assert!((push(&project, &typed) - 2.0).abs() < 1e-12);
    project.objects[0].mass = None;
    let refused = project.predict(&model, &times(60)).unwrap_err();
    assert_eq!(refused, MotionError::NoMass("\"Ball\"".into()));
}

/// In polar axes too, where the measured velocity is along neither direction.
#[test]
fn it_can_start_into_polar_forces() {
    let project = filmed();
    let start = Start::Object("Ball".into());
    let mut model = accelerated(Axes::Polar, ["0", "0"], start, &[], 40);
    model.first = 10;
    let found = project.predict(&model, &times(60)).unwrap();
    let moments = &found.paths[0].moments;
    let (first, last) = (moments[0], moments[30]);
    let straight = first.position + first.velocity.unwrap() * (last.time - first.time);
    assert!(last.position.distance(straight) < 1e-9);
}
