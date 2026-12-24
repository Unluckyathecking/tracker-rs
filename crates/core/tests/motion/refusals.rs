//! What cannot be worked out is refused, and never given wrong.

use crate::made::{accelerated, body, model, predict, project, pushed, texts, times, typed};
use std::f64::consts::PI;
use tracker_core::motion::{Axes, Forces, Law, Motion, MotionError, MotionModel, Number};

const REST: [&str; 2] = ["0", "0"];

fn lost(model: &MotionModel) -> f64 {
    match predict(model) {
        Err(MotionError::Lost(time) | MotionError::NoForce(time)) => time,
        other => panic!("{other:?}"),
    }
}

#[test]
fn falling_into_a_centre_of_force() {
    let bodies = vec![
        body("A", REST, "1", typed(["-0.5", "0"], REST)),
        body("B", REST, "1", typed(["0.5", "0"], REST)),
    ];
    let motion = Motion::Forces(Forces {
        axes: Axes::Xy,
        law: Law::Force,
        bodies,
        between: Some("-1/d^2".into()),
    });
    // They meet after this long, from Kepler's third law for an orbit of no width.
    let meet = PI / 4.0;
    let time = lost(&model(motion.clone(), &[], 120));
    assert!((time - meet).abs() < 1e-3, "{time} for {meet}");
    // Until just before then it is fine.
    let before = (meet * 60.0) as usize;
    assert!(predict(&model(motion, &[], before)).is_ok());
}

#[test]
fn growing_without_limit() {
    // x = 1 / (1 - t)^2.
    let start = typed(["1", "0"], ["2", "0"]);
    let time = lost(&accelerated(Axes::Xy, ["6*x^2", "0"], start, &[], 120));
    assert!((time - 1.0).abs() < 1e-3, "{time}");
}

/// The usual way to write friction, which jumps back and forth once it has stopped.
#[test]
fn friction_that_does_not_stop() {
    let start = typed(["-1", "0"], ["1.5", "0"]);
    let time = lost(&pushed(["-0.6*vx/abs(vx)", "0"], start, &[], 120));
    assert!((time - 0.5).abs() < 1e-3, "{time}");
}

#[test]
fn a_force_that_ceases_to_have_a_value() {
    let start = typed(["1", "0"], ["-1", "0"]);
    let time = lost(&accelerated(Axes::Xy, ["0*sqrt(x)", "0"], start, &[], 120));
    assert!((time - 1.0).abs() < 1e-3, "{time}");
}

/// Balanced on a point: exactly right it falls towards the middle, and with the least
/// error away from it.
#[test]
fn tiny_errors_that_grow() {
    let start = typed(["1", "0"], ["-10", "0"]);
    let model = |last| accelerated(Axes::Xy, ["100*x", "0"], start.clone(), &[], last);
    let refused = predict(&model(600));
    assert!(
        matches!(refused, Err(MotionError::Unsure(_))),
        "{refused:?}"
    );
    let short = predict(&model(30)).unwrap().remove(0);
    let last = short.last().unwrap();
    assert!((last.position.x - (-5f64).exp()).abs() < 1e-6);
}

#[test]
fn numbers_are_asked_for_by_name() {
    let start = typed(["x0", "0"], ["0", "vy0"]);
    let model = pushed(["-k*x - 6*pi*eta*r*vx", "-m*g"], start, &[("k", 2.0)], 5);
    let missing = ["eta", "r", "g", "x0", "vy0"];
    assert_eq!(model.missing().unwrap(), missing);
    let refused = predict(&model).unwrap_err().to_string();
    assert_eq!(refused, "Give a value for eta and r and g and x0 and vy0.");
}

#[test]
fn numbers_need_a_name_of_their_own() {
    let start = || typed(REST, REST);
    let named = |name: &str| pushed(["-k*x", "0"], start(), &[("k", 2.0), (name, 1.0)], 5);
    assert!(predict(&named("spare")).is_ok());
    for name in [
        "x", "t", "vx", "m", "pi", "e", "sin", "k", "", "a b", "2", "k*", "at",
    ] {
        let refused = predict(&named(name)).unwrap_err();
        assert!(
            matches!(refused, MotionError::BadName(_)),
            "{name}: {refused}"
        );
    }
    for value in [f64::NAN, f64::INFINITY] {
        let mut model = named("spare");
        model.numbers[1].value = value;
        assert_eq!(predict(&model), Err(MotionError::BadNumber("spare".into())));
    }
    let mut many = named("spare");
    many.numbers.extend((0..40).map(|k| Number {
        name: format!("n{k}"),
        value: 1.0,
    }));
    assert_eq!(predict(&many), Err(MotionError::TooManyNumbers));
}

#[test]
fn starts_and_masses_have_to_make_sense() {
    let start = typed(["1/0", "0"], REST);
    let refused = predict(&pushed(REST, start, &[], 5)).unwrap_err();
    assert_eq!(refused, MotionError::NoStart("the starting x".into()));
    // A start is a number, so it cannot depend on where the body is.
    let start = typed(["t", "0"], REST);
    let refused = predict(&pushed(REST, start, &[], 5)).unwrap_err();
    assert_eq!(refused, MotionError::Missing(vec!["t".into()]));
    for mass in ["0", "-1"] {
        let mut model = pushed(REST, typed(REST, REST), &[], 5);
        let Motion::Forces(forces) = &mut model.motion else {
            unreachable!()
        };
        forces.bodies[0].mass = Some(mass.into());
        assert_eq!(
            predict(&model),
            Err(MotionError::BadMass("\"Ball\"".into()))
        );
    }
    // An acceleration needs no mass, until a formula uses it.
    let of = |x| accelerated(Axes::Xy, [x, "0"], typed(REST, REST), &[], 5);
    assert!(predict(&of("1")).is_ok());
    assert_eq!(
        predict(&of("1/m")),
        Err(MotionError::NoMass("\"Ball\"".into()))
    );
}

/// A project from somebody else must not hang the program.
#[test]
fn the_longest_formulas_still_end() {
    let mut long = String::from("0*x");
    while long.len() < 990 {
        long += "+sin(x)";
    }
    let start = typed(["1", "0"], REST);
    let slow = accelerated(Axes::Xy, [&long, &long], start, &[], 99_999);
    let clock = std::time::Instant::now();
    let refused = project().predict(&slow, &times(100_000));
    println!("PASSMARK most work: {:.2?}", clock.elapsed());
    assert_eq!(refused, Err(MotionError::TooMuchWork));
    let formulas = texts([&long.replace('x', "t"), "0"]);
    let axes = Axes::Xy;
    let placed = model(Motion::Position { axes, formulas }, &[], 99_999);
    let clock = std::time::Instant::now();
    let given = project().predict(&placed, &times(100_000));
    println!(
        "PASSMARK long position: {:.2?}, {}",
        clock.elapsed(),
        given.is_ok()
    );
}
