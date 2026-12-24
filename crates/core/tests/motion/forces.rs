//! One body under forces whose motion is known exactly.

use crate::made::{accelerated, check, path, pushed, typed};
use tracker_core::geom::Point;
use tracker_core::motion::Axes;

const G: f64 = 9.81;
const REST: [&str; 2] = ["0", "0"];

fn at(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

#[test]
fn a_throw() {
    let start = typed(["-1", "0.5"], ["v0*cos(a)", "v0*sin(a)"]);
    let numbers = [("g", G), ("v0", 6.0), ("a", 1.0)];
    let found = path(&pushed(["0", "-m*g"], start, &numbers, 90));
    assert_eq!(found.len(), 91);
    let (vx, vy) = (6.0 * 1f64.cos(), 6.0 * 1f64.sin());
    check("throw", &found, |t| {
        let place = at(-1.0 + vx * t, 0.5 + vy * t - G * t * t / 2.0);
        (place, at(vx, vy - G * t))
    });
    for moment in &found {
        let a = moment.acceleration.unwrap();
        assert!(a.distance(at(0.0, -G)) < 1e-12, "{a:?}");
    }
}

#[test]
fn a_spring_over_many_swings() {
    let numbers = [("k", 20.0)];
    let start = typed(["0.3", "0"], REST);
    let found = path(&pushed(["-k*x", "0"], start, &numbers, 1800));
    // 0.2 kg, for 48 swings.
    let w = 10.0;
    check("spring", &found, |t| {
        let (sin, cos) = (w * t).sin_cos();
        (at(0.3 * cos, 0.0), at(-0.3 * w * sin, 0.0))
    });
}

#[test]
fn drag_in_proportion_to_speed() {
    let numbers = [("b", 0.5), ("g", G)];
    let found = path(&pushed(
        ["-b*vx", "-m*g - b*vy"],
        typed(["0", "2"], ["3", "0"]),
        &numbers,
        300,
    ));
    let (tau, terminal) = (0.2 / 0.5, 0.2 * G / 0.5);
    check("linear drag", &found, |t| {
        let left = (-t / tau).exp();
        let y = 2.0 - terminal * (t - tau * (1.0 - left));
        let velocity = at(3.0 * left, -terminal * (1.0 - left));
        (at(3.0 * tau * (1.0 - left), y), velocity)
    });
    let last = found.last().unwrap().velocity.unwrap();
    assert!((last.y + terminal).abs() < 1e-4 * terminal, "{last:?}");
}

#[test]
fn drag_in_proportion_to_the_square_of_speed() {
    let numbers = [("c", 0.05), ("g", G)];
    let start = typed(["0", "2"], REST);
    let found = path(&pushed(["-c*v*vx", "-m*g - c*v*vy"], start, &numbers, 300));
    let terminal = (0.2 * G / 0.05f64).sqrt();
    check("quadratic drag", &found, |t| {
        let s = G * t / terminal;
        let y = 2.0 - terminal * terminal / G * s.cosh().ln();
        (at(0.0, y), at(0.0, -terminal * s.tanh()))
    });
}

const PULL: f64 = 4.0;
const FLATTENED: f64 = 0.6;

/// Kepler's orbit around the crossing of the axes, from its nearest point 0.4 m away.
fn orbit(t: f64) -> (Point, Point) {
    let e = FLATTENED;
    let rate = PULL.sqrt();
    let mean = rate * t;
    let mut angle = mean;
    for _ in 0..100 {
        angle -= (angle - e * angle.sin() - mean) / (1.0 - e * angle.cos());
    }
    let (sin, cos) = angle.sin_cos();
    let across = (1.0 - e * e).sqrt();
    let turning = rate / (1.0 - e * cos);
    let place = at(cos - e, across * sin);
    (place, at(-sin * turning, across * cos * turning))
}

#[test]
fn an_orbit_far_from_round() {
    // Not `e`, which is 2.718 in a formula.
    let numbers = [("k", PULL), ("q", FLATTENED)];
    let pull = ["-k*x/(x^2 + y^2)^1.5", "-k*y/(x^2 + y^2)^1.5"];
    let start = typed(["1 - q", "0"], ["0", "sqrt(k*(1 + q)/(1 - q))"]);
    // Three times round.
    let flat = accelerated(Axes::Xy, pull, start, &numbers, 565);
    check("orbit", &path(&flat), orbit);
    let start = typed(["1 - q", "0"], ["0", "sqrt(k*(1 + q)/(1 - q))/(1 - q)"]);
    let polar = accelerated(Axes::Polar, ["-k/r^2", "0"], start, &numbers, 565);
    check("polar orbit", &path(&polar), orbit);
}

/// A twisted wire, from more than a whole turn. The angle must not jump back by one.
#[test]
fn an_angle_is_counted_past_whole_turns() {
    let start = typed(["1", "7"], REST);
    let formulas = ["-r*omega^2", "-c*theta*r"];
    let model = accelerated(Axes::Polar, formulas, start, &[("c", 4.0)], 300);
    check("twisted wire", &path(&model), |t| {
        let (sin, cos) = (2.0 * t).sin_cos();
        let (angle, rate) = (7.0 * cos, -14.0 * sin);
        let place = at(angle.cos(), angle.sin());
        (place, at(-place.y * rate, place.x * rate))
    });
}

#[test]
fn polar_forces_from_where_the_axes_cross() {
    // It leaves along x, and slows down.
    let start = typed(["0", "0"], ["2", "0"]);
    let model = accelerated(Axes::Polar, ["-1.5*vr", "0"], start, &[], 60);
    check("polar start", &path(&model), |t| {
        let left = (-1.5 * t).exp();
        (at(2.0 / 1.5 * (1.0 - left), 0.0), at(2.0 * left, 0.0))
    });
}

#[test]
fn something_that_comes_to_rest_stays_there() {
    // Hung on a spring in thick oil, it ends where its weight is held.
    let numbers = [("k", 20.0), ("b", 1.5), ("g", G)];
    let formulas = ["0", "-k*y - b*vy - m*g"];
    let hung = path(&pushed(formulas, typed(REST, REST), &numbers, 3000));
    let low = -0.2 * G / 20.0;
    assert!((hung.last().unwrap().position.y - low).abs() < 1e-10);
    // Put there to begin with, it does not move.
    let there = typed(["0", "-0.2*g/k"], REST);
    let still = path(&pushed(formulas, there, &numbers, 3000));
    assert!(still.iter().all(|m| (m.position.y - low).abs() < 1e-12));
    // Friction with a force that stops when it does.
    let slides = pushed(
        ["if(vx > 0, -mu*m*g, 0)", "0"],
        typed(["-1", "0"], ["1.5", "0"]),
        &[("mu", 0.3), ("g", G)],
        120,
    );
    let slid = path(&slides).last().unwrap().position.x;
    let distance = 1.5 * 1.5 / (2.0 * 0.3 * G);
    assert!((slid + 1.0 - distance).abs() < 1e-7, "{slid}");
}

#[test]
fn a_number_can_be_changed() {
    let start = typed(REST, ["2", "0"]);
    let mut model = pushed(["-b*vx", "0"], start, &[("b", 0.5)], 60);
    for b in [0.5, 0.1, 2.0] {
        model.numbers[0].value = b;
        let tau = 0.2 / b;
        check("slider", &path(&model), |t| {
            let left = (-t / tau).exp();
            (at(2.0 * tau * (1.0 - left), 0.0), at(2.0 * left, 0.0))
        });
    }
}
