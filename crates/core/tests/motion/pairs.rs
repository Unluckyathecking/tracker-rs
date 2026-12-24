//! Two bodies with a force between them.

use crate::made::{body, model, predict, typed};
use std::f64::consts::TAU;
use tracker_core::geom::Point;
use tracker_core::motion::{Axes, Body, Forces, Law, Moment, Motion, MotionError, MotionModel};

const NONE: [&str; 2] = ["0", "0"];

fn pair(bodies: Vec<Body>, between: &str, numbers: &[(&str, f64)], last: usize) -> MotionModel {
    let motion = Motion::Forces(Forces {
        axes: Axes::Xy,
        law: Law::Force,
        bodies,
        between: Some(between.into()),
    });
    model(motion, numbers, last)
}

fn centre(a: &Moment, b: &Moment, masses: [f64; 2]) -> Point {
    let sum = a.position * masses[0] + b.position * masses[1];
    sum * (1.0 / (masses[0] + masses[1]))
}

#[test]
fn a_spring_between_two_trolleys() {
    // Let go 0.2 m too far apart while both drift along at 0.3 m/s.
    let bodies = vec![
        body("A", NONE, "1", typed(["-0.6", "0"], ["0.3", "0"])),
        body("B", NONE, "3", typed(["0.6", "0"], ["0.3", "0"])),
    ];
    let model = pair(bodies, "-k*(d - 1)", &[("k", 12.0)], 600);
    let found = predict(&model).unwrap();
    let rate = (12.0 / 0.75f64).sqrt();
    for (a, b) in found[0].iter().zip(&found[1]) {
        let apart = 1.0 + 0.2 * (rate * a.time).cos();
        assert!((b.position.x - a.position.x - apart).abs() < 1e-8);
        let middle = centre(a, b, [1.0, 3.0]).x;
        assert!((middle - 0.3 - 0.3 * a.time).abs() < 1e-8, "{middle}");
        // Equal and opposite.
        let (push, back) = (a.acceleration.unwrap(), b.acceleration.unwrap());
        assert!((push + back * 3.0).length() < 1e-12);
    }
}

#[test]
fn two_stars_around_each_other() {
    // 1.2 m apart, at a rate that keeps them so.
    let (big, small, g) = (2.0, 0.5, 1.7);
    let rate = (g * (big + small) / 1.2f64.powi(3)).sqrt();
    let far = [-1.2 * small / (big + small), 1.2 * big / (big + small)];
    let star = |name: &str, mass: f64, x: f64| {
        let (place, speed) = (x.to_string(), (x * rate).to_string());
        body(
            name,
            NONE,
            &mass.to_string(),
            typed([&place, "0"], ["0", &speed]),
        )
    };
    let bodies = vec![star("Big", big, far[0]), star("Small", small, far[1])];
    let turns = (3.0 * TAU / rate * 60.0) as usize;
    let model = pair(bodies, "-G*m1*m2/d^2", &[("G", g)], turns);
    let found = predict(&model).unwrap();
    for (path, x) in found.iter().zip(far) {
        for moment in path {
            let truth = Point::new(x, 0.0).rotated(rate * moment.time);
            let miss = moment.position.distance(truth);
            assert!(miss < 1e-8, "{miss} at {}", moment.time);
        }
    }
}

/// The names in a force between them, `vd` with the sign that slows them down.
#[test]
fn a_damper_between_them() {
    let bodies = vec![
        body("A", NONE, "1", typed(["-0.5", "0"], ["-1", "0"])),
        body("B", NONE, "1", typed(["0.5", "0"], ["1", "0"])),
    ];
    let found = predict(&pair(bodies, "-b*vd", &[("b", 2.0)], 120)).unwrap();
    for (a, b) in found[0].iter().zip(&found[1]) {
        // Twice the force of one, on half the mass.
        let apart = 1.0 + 2.0 / 4.0 * (1.0 - (-4.0 * a.time).exp());
        assert!((b.position.distance(a.position) - apart).abs() < 1e-8);
    }
}

#[test]
fn what_a_pair_needs() {
    let start = || typed(NONE, NONE);
    let one = pair(vec![body("A", NONE, "1", start())], "1", &[], 5);
    assert_eq!(predict(&one), Err(MotionError::Alone));
    assert_eq!(
        predict(&pair(vec![], "1", &[], 5)),
        Err(MotionError::BadCount)
    );
    // In one place there is no line between them for the force to act along.
    let bodies = || vec![body("A", NONE, "1", start()), body("B", NONE, "2", start())];
    let together = predict(&pair(bodies(), "1", &[], 5));
    assert_eq!(together, Err(MotionError::NoForce(0.0)));
    let mut light = bodies();
    light[1].mass = None;
    let refused = predict(&pair(light, "1", &[], 5)).unwrap_err().to_string();
    assert_eq!(refused, "\"B\" needs a mass, in kilograms.");
    // Which of the two a mistake is in.
    let mut wrong = bodies();
    wrong[1].formulas[0] = "2*".into();
    let refused = predict(&pair(wrong, "1", &[], 5)).unwrap_err().to_string();
    let start = "In the formula for the force along x of \"B\": ";
    assert!(refused.starts_with(start), "{refused}");
}
