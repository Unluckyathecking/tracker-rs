//! Sums and components of vectors with known answers.

use std::f64::consts::TAU;
use tracker_core::bodies::{Body, BodyError, Quantity, vectors};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const G: f64 = -9.81;
const RATE: f64 = 60.0;
const WINDOW: usize = 7;
const X_AXIS: Measured = Measured::new(0.0, 0.0);

fn film(frames: u32, noise: f64, rng: &mut Noise, place: impl Fn(f64) -> Point) -> Vec<Sample> {
    let sample = |i| {
        let time = f64::from(i) / RATE;
        let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
        Sample {
            time,
            position: place(time) + error,
            cov: Cov2::round(noise.max(1e-7)),
        }
    };
    (0..frames).map(sample).collect()
}

fn ball(mass: f64, track: Vec<Sample>) -> Body {
    Body::new("ball", Measured::new(mass, 0.0), track)
}

#[test]
fn going_round_needs_a_force_towards_the_centre() {
    let (radius, rate) = (0.25, TAU);
    let place = |t: f64| Point::new(radius, 0.0).rotated(rate * t);
    let bodies = [ball(0.4, film(60, 0.0, &mut Noise::new(1), place))];
    // Seven frames cover a tenth of a turn, over which a parabola strays a little.
    let force = 0.4 * rate * rate * radius;
    for v in vectors(&bodies, Quantity::NetForce, X_AXIS, 5, 0.0).unwrap() {
        if !(0.05..0.93).contains(&v.time) {
            continue;
        }
        let inwards = place(v.time) * (-force / radius);
        let found = Point::new(v.sum.vector.x.value, v.sum.vector.y.value);
        assert!(found.distance(inwards) < 0.01 * force, "at {}", v.time);
        assert!((v.sum.size.value / force - 1.0).abs() < 0.01);
    }
}

#[test]
fn forces_between_objects_cancel_in_the_sum() {
    // Two balls on a spinning rod, thrown. The rod pulls each one inwards.
    let end = |t: f64, along: f64| {
        Point::new(1.2 * t, 4.0 * t + G * t * t / 2.0) + Point::new(along, 0.0).rotated(5.0 * t)
    };
    let mut rng = Noise::new(1);
    let pair = [
        ball(0.2, film(50, 0.0, &mut rng, |t| end(t, 0.3))),
        ball(0.6, film(50, 0.0, &mut rng, |t| end(t, -0.1))),
    ];
    for v in vectors(&pair, Quantity::NetForce, X_AXIS, WINDOW, 0.0).unwrap() {
        assert!((v.sum.vector.y.value - 0.8 * G).abs() < 1e-5);
        assert!(v.sum.vector.x.value.abs() < 1e-5);
        assert!(v.objects[0].vector.x.value.abs() + v.objects[0].vector.y.value.abs() > 0.1);
    }
}

#[test]
fn an_object_nearer_the_camera_is_scaled_back() {
    let mut body = ball(
        1.0,
        film(20, 0.0, &mut Noise::new(1), |t| Point::new(t, 0.0)),
    );
    body.nearer = Measured::new(0.2, 0.01);
    let found = vectors(&[body], Quantity::Velocity, X_AXIS, WINDOW, 0.0).unwrap();
    assert!((found[9].sum.along.value - 0.8).abs() < 1e-9);
    assert!((found[9].sum.along.sigma - 0.01).abs() < 1e-5);
}

#[test]
fn objects_in_one_plane_share_the_error_of_their_distance() {
    let pair = [1, 2].map(|seed| {
        let track = film(20, 0.0, &mut Noise::new(seed), |t| Point::new(t, 0.0));
        let mut body = ball(1.0, track);
        body.nearer = Measured::new(0.2, 0.01);
        body
    });
    let found = vectors(&pair, Quantity::Velocity, X_AXIS, WINDOW, 0.0).unwrap();
    assert!((found[9].sum.along.value - 1.6).abs() < 1e-9);
    // Twice 0.01, not the root of two times it.
    assert!((found[9].sum.along.sigma - 0.02).abs() < 1e-5);
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    // A trolley let go on a slope, seen with every kind of error at once.
    const RUNS: u32 = 500;
    const SLOPE: f64 = 0.3;
    let pull = -G * SLOPE.sin();
    let mut rng = Noise::new(21);
    let (mut inside, mut total) = ([0u32; 4], 0);
    for _ in 0..RUNS {
        let stretch = 1.0 + 0.02 * rng.gaussian();
        let mass = 0.5 * (1.0 + 0.02 * rng.gaussian());
        let slope = Measured::new(SLOPE + 0.02 * rng.gaussian(), 0.02);
        let place = |t: f64| Point::new(pull * t * t / 2.0 * stretch, 0.0).rotated(SLOPE);
        let track = film(40, 0.0005, &mut rng, place);
        let body = [Body::new("trolley", Measured::new(mass, 0.01), track)];
        let speeds = vectors(&body, Quantity::Velocity, slope, 15, 0.02).unwrap();
        let forces = vectors(&body, Quantity::NetForce, slope, 15, 0.02).unwrap();
        for k in [12, 20, 28] {
            let (v, f) = (&speeds[k], &forces[k]);
            let checks = [
                (v.sum.along, pull * v.time),
                (v.sum.across, 0.0),
                (f.sum.along, 0.5 * pull),
                (f.sum.size, 0.5 * pull),
            ];
            for (count, (m, truth)) in inside.iter_mut().zip(checks) {
                *count += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
            }
            total += 1;
        }
    }
    let names = ["speed along", "speed across", "force along", "force size"];
    for (count, name) in inside.iter().zip(names) {
        let coverage = f64::from(*count) / f64::from(total);
        println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * coverage);
        assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
    }
}

#[test]
fn a_direction_that_is_no_angle_is_refused() {
    let body = [ball(
        1.0,
        film(20, 0.0, &mut Noise::new(1), |t| Point::new(t, 0.0)),
    )];
    let wrong = Measured::new(f64::NAN, 0.0);
    let found = vectors(&body, Quantity::Velocity, wrong, WINDOW, 0.0);
    assert_eq!(found, Err(BodyError::BadDirection));
}
