//! Momentum and energy of objects whose steady motion is known.

use tracker_core::bodies::{Body, BodyError, Moving, Span, steady};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const RATE: f64 = 30.0;
const ALL: Span = Span {
    from: 0.0,
    to: 100.0,
};

/// Late in a video, where times are large.
fn track(frames: i32, noise: f64, rng: &mut Noise, place: impl Fn(f64) -> Point) -> Vec<Sample> {
    let sample = |i| {
        let t = f64::from(i) / RATE;
        let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
        Sample {
            time: 20.0 + t,
            position: place(t) + error,
            // Wrong by a factor of two on purpose.
            cov: Cov2::round(noise.max(1e-6) / 2.0),
        }
    };
    (0..frames).map(sample).collect()
}

fn exact(value: f64) -> Measured {
    Measured::new(value, 0.0)
}

const MASS: [f64; 3] = [0.5, 0.2, 1.1];
const SPEED: [Point; 3] = [
    Point::new(0.8, 0.0),
    Point::new(-0.3, 0.6),
    Point::new(0.0, 0.0),
];

fn momentum() -> Point {
    (0..3).fold(Point::default(), |sum, k| sum + SPEED[k] * MASS[k])
}

fn energy() -> f64 {
    let one = |k: usize| MASS[k] * SPEED[k].length().powi(2) / 2.0;
    (0..3).map(one).sum()
}

#[test]
fn several_objects_add_up() {
    let mut rng = Noise::new(1);
    let bodies = [0, 1, 2].map(|k| {
        let line = track(9, 0.0, &mut rng, |t| Point::new(0.3, 0.1) + SPEED[k] * t);
        Body::new("ball", exact(MASS[k]), line)
    });
    let found = steady(&bodies, ALL, 0.0).unwrap();
    assert_eq!((found.frames, found.notes.len()), (9, 0));
    let close = |m: Measured, truth: f64| assert!((m.value - truth).abs() < 1e-9, "{m:?}");
    close(found.total.momentum.x, momentum().x);
    close(found.total.momentum.y, momentum().y);
    close(found.total.kinetic_energy, energy());
    close(found.total.velocity.x, momentum().x / 1.8);
    close(found.objects[1].velocity.y, 0.6);
    close(found.objects[1].momentum.y, 0.12);
    close(found.objects[0].kinetic_energy, 0.16);
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    const RUNS: u32 = 1500;
    for frames in [5, 8, 20] {
        let mut rng = Noise::new(7);
        let mut inside = [0u32; 5];
        for _ in 0..RUNS {
            // One error each for the whole experiment.
            let stretch = 1.0 + 0.005 * rng.gaussian();
            let bodies = [0, 1, 2].map(|k| {
                let mass = MASS[k] * (1.0 + 0.01 * rng.gaussian());
                let line = track(frames, 0.001, &mut rng, |t| SPEED[k] * (t * stretch));
                Body::new("ball", Measured::new(mass, 0.01 * MASS[k]), line)
            });
            let found = steady(&bodies, ALL, 0.005).unwrap();
            let Moving {
                velocity,
                momentum: p,
                kinetic_energy,
            } = found.total;
            let checks = [
                (found.objects[0].velocity.x, SPEED[0].x),
                (velocity.x, momentum().x / 1.8),
                (p.x, momentum().x),
                (p.y, momentum().y),
                (kinetic_energy, energy()),
            ];
            for (count, (m, truth)) in inside.iter_mut().zip(checks) {
                *count += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
            }
        }
        let names = [
            "speed",
            "mean velocity",
            "momentum x",
            "momentum y",
            "energy",
        ];
        for (count, name) in inside.iter().zip(names) {
            let coverage = f64::from(*count) / f64::from(RUNS);
            println!(
                "PASSMARK coverage of {name} over {frames} frames: {:.1} %",
                100.0 * coverage
            );
            assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
        }
    }
}

#[test]
fn an_object_barely_moving_has_an_honest_kinetic_energy() {
    // Its velocity is uncertain by about 0.005 here.
    for speed in [0.0, 0.005, 0.01, 0.02] {
        let mut rng = Noise::new(13);
        let (mut inside, mut stated, mut real) = (0, 0.0, 0.0);
        for _ in 0..1000 {
            let line = track(12, 0.002, &mut rng, |t| Point::new(speed * t, 0.0));
            let found = steady(&[Body::new("ball", exact(2.0), line)], ALL, 0.0).unwrap();
            let energy = found.total.kinetic_energy;
            let error = energy.value - speed * speed;
            inside += u32::from(error.abs() < 1.96 * energy.sigma);
            stated += energy.sigma.powi(2);
            real += error.powi(2);
        }
        println!("PASSMARK coverage of energy at {speed} m/s: {inside} of 1000");
        // An energy cannot be read as less than nothing, so at rest the interval
        // holds the truth too often. It must still not be needlessly wide.
        assert!(inside >= 900, "{inside} at {speed}");
        let ratio = f64::sqrt(stated / real);
        assert!((1.0..2.5).contains(&ratio), "{ratio} at {speed}");
    }
}

#[test]
fn an_object_nearer_the_camera_is_put_right() {
    // Seen from 2 m, an object 0.1 m nearer than the scale reads 2 / 1.9 large.
    let line = track(12, 0.0, &mut Noise::new(1), |t| {
        Point::new(0.8, 0.4) * (t * 2.0 / 1.9)
    });
    let mut body = Body::new("ball", exact(1.0), line);
    body.nearer = Measured::new(0.1 / 2.0, 0.01);
    let found = steady(&[body], ALL, 0.0).unwrap().total;
    assert!((found.velocity.x.value - 0.8).abs() < 1e-9);
    // 0.01 in 0.95, by hand.
    assert!((found.velocity.x.sigma - 0.8 * 0.01 / 0.95).abs() < 1e-5);
}

#[test]
fn uneven_motion_and_missing_frames_are_pointed_out() {
    let mut rng = Noise::new(1);
    let steady_one = track(15, 0.0, &mut rng, |t| Point::new(t, 0.0));
    let mut slowing = track(15, 0.0, &mut rng, |t| Point::new(t - 0.2 * t * t, 0.0));
    slowing.remove(3);
    let bodies = [
        Body::new("Trolley A", exact(1.0), steady_one),
        Body::new("Trolley B", exact(1.0), slowing),
    ];
    let found = steady(&bodies, ALL, 0.0).unwrap();
    assert_eq!((found.frames, found.notes.len()), (14, 2));
    assert!(found.notes[0].starts_with("1 point of Trolley A between 0.000 s and 100.000 s"));
    assert!(found.notes[1].starts_with("Trolley B did not keep a steady velocity"));
}

#[test]
fn unusable_input_is_refused_with_a_reason() {
    let line = track(4, 0.0, &mut Noise::new(1), |t| Point::new(t, 0.0));
    let bodies = [Body::new("ball", exact(1.0), line)];
    let error = steady(&bodies, ALL, 0.0).unwrap_err();
    assert!(matches!(error, BodyError::TooFewFrames { found: 4, .. }));
    assert_eq!(steady(&[], ALL, 0.0), Err(BodyError::NoObjects));
    assert_eq!(steady(&bodies, ALL, f64::NAN), Err(BodyError::BadScale));
}

#[test]
fn objects_in_one_plane_share_the_error_of_their_distance() {
    const RUNS: u32 = 1000;
    let mut rng = Noise::new(41);
    let mut inside = [0, 0];
    for _ in 0..RUNS {
        // One track for all of them, not quite where it was measured to be.
        let distance = 0.05 + 0.02 * rng.gaussian();
        let bodies = [0, 1, 2].map(|k| {
            let place = |t| SPEED[k] * (t / (1.0 - distance));
            let line = track(12, 0.0005, &mut rng, place);
            let mut body = Body::new("ball", exact(MASS[k]), line);
            body.nearer = Measured::new(0.05, 0.02);
            body
        });
        let total = steady(&bodies, ALL, 0.0).unwrap().total;
        let checks = [
            (total.kinetic_energy, energy()),
            (total.momentum.x, momentum().x),
        ];
        for (count, (m, truth)) in inside.iter_mut().zip(checks) {
            *count += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
        }
    }
    println!("PASSMARK shared distance: energy and momentum {inside:?} of {RUNS}");
    assert!(inside.iter().all(|n| (930..=970).contains(n)), "{inside:?}");
}
