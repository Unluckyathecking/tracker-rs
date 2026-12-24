//! Centres of mass and relative motion with known answers.

use std::f64::consts::TAU;
use tracker_core::bodies::{Body, BodyError, Reference, centre_of_mass, relative};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const G: f64 = -9.81;
const WINDOW: usize = 7;
const MASS: [f64; 2] = [0.2, 0.6];

/// Two balls joined by a rod, thrown spinning. Their centre of mass moves as one
/// thrown ball would.
fn centre(t: f64) -> Point {
    Point::new(1.2 * t, 0.5 + 4.0 * t + G * t * t / 2.0)
}

fn ends(t: f64) -> [Point; 2] {
    let rod = Point::new(0.4, 0.0).rotated(TAU * 0.5 * t);
    // The heavy end is three times closer to the centre.
    [centre(t) + rod * 0.75, centre(t) - rod * 0.25]
}

fn film(frames: u32, noise: f64, rng: &mut Noise) -> [Vec<Sample>; 2] {
    let mut tracks = [Vec::new(), Vec::new()];
    for i in 0..frames {
        let time = f64::from(i) / 60.0;
        for (track, place) in tracks.iter_mut().zip(ends(time)) {
            let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
            track.push(Sample {
                time,
                position: place + error,
                cov: Cov2::round(noise.max(1e-6)),
            });
        }
    }
    tracks
}

fn bodies(tracks: [Vec<Sample>; 2], sigma: f64) -> [Body; 2] {
    let [a, b] = tracks;
    let mass = |k: usize| Measured::new(MASS[k], sigma * MASS[k]);
    [
        Body::new("light end", mass(0), a),
        Body::new("heavy end", mass(1), b),
    ]
}

#[test]
fn a_spinning_rod_falls_as_one_ball() {
    let pair = bodies(film(50, 0.0, &mut Noise::new(1)), 0.0);
    let found = centre_of_mass(&pair, WINDOW).unwrap();
    assert!(found.notes.is_empty());
    assert_eq!(found.states.len(), 50);
    for s in found.states {
        let (t, a) = (s.time, s.acceleration.unwrap());
        assert!((s.position.y.value - centre(t).y).abs() < 1e-12);
        assert!((s.velocity.unwrap().y.value - 4.0 - G * t).abs() < 1e-8);
        assert!((a.y.value - G).abs() < 1e-6 && a.x.value.abs() < 1e-6);
    }
}

#[test]
fn from_the_centre_of_mass_the_ends_go_round_in_circles() {
    let pair = bodies(film(50, 0.0, &mut Noise::new(1)), 0.0);
    let seen = |k| relative(&pair, k, Reference::CentreOfMass, WINDOW).unwrap();
    let (light, heavy) = (seen(0), seen(1));
    let apart = relative(&pair, 0, Reference::Object(1), WINDOW).unwrap();
    for k in 0..50 {
        let at = |m: &tracker_core::bodies::Motion| {
            let p = m.states[k].position;
            Point::new(p.x.value, p.y.value)
        };
        assert!((at(&light).length() - 0.3).abs() < 1e-12);
        // Momenta about the centre of mass cancel.
        assert!((at(&light) * MASS[0] + at(&heavy) * MASS[1]).length() < 1e-12);
        assert!((at(&apart).length() - 0.4).abs() < 1e-12);
    }
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    const RUNS: u32 = 400;
    let mut rng = Noise::new(7);
    let mut inside = [0u32; 5];
    let mut total = 0;
    for _ in 0..RUNS {
        let mut pair = bodies(film(30, 0.001, &mut rng), 0.02);
        for body in &mut pair {
            // One error for the whole experiment.
            body.mass.value += body.mass.sigma * rng.gaussian();
        }
        let whole = centre_of_mass(&pair, WINDOW).unwrap().states;
        let apart = relative(&pair, 0, Reference::CentreOfMass, WINDOW).unwrap();
        // Ends of the track aside, where a wide window lags the turning rod.
        for k in [8, 15, 22] {
            let (s, r) = (whole[k], apart.states[k]);
            let t = s.time;
            let checks = [
                (s.position.x, centre(t).x),
                (s.position.y, centre(t).y),
                (s.velocity.unwrap().y, 4.0 + G * t),
                (s.acceleration.unwrap().y, G),
                (r.position.x, 0.75 * (ends(t)[0].x - ends(t)[1].x)),
            ];
            for (count, (m, truth)) in inside.iter_mut().zip(checks) {
                *count += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
            }
            total += 1;
        }
    }
    let names = ["x", "y", "speed", "acceleration", "relative x"];
    for (count, name) in inside.iter().zip(names) {
        let coverage = f64::from(*count) / f64::from(total);
        println!(
            "PASSMARK coverage of centre of mass {name}: {:.1} %",
            100.0 * coverage
        );
        assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
    }
}

#[test]
fn an_object_within_the_centre_of_mass_is_not_counted_twice() {
    // A lone object is its own centre of mass, however noisy.
    let [track, _] = film(20, 0.01, &mut Noise::new(3));
    let alone = [Body::new("ball", Measured::new(1.0, 0.1), track)];
    let found = relative(&alone, 0, Reference::CentreOfMass, WINDOW).unwrap();
    assert!((found.states.iter()).all(|s| s.position.x.value == 0.0 && s.position.x.sigma < 1e-9));
}

#[test]
fn frames_that_only_one_object_reaches_are_counted() {
    let [mut a, mut b] = film(30, 0.0, &mut Noise::new(1));
    a.truncate(20);
    b.drain(..10);
    let found = centre_of_mass(&bodies([a, b], 0.0), WINDOW).unwrap();
    assert_eq!(found.states.len(), 10);
    assert!(
        found.notes[0].starts_with("20 frames have no value"),
        "{:?}",
        found.notes
    );
}

#[test]
fn no_value_is_given_where_an_object_is_missing() {
    let mut tracks = film(40, 0.0, &mut Noise::new(1));
    tracks[0].drain(10..15);
    tracks[1][30].position.x = f64::NAN;
    let pair = bodies(tracks, 0.01);
    let found = centre_of_mass(&pair, WINDOW).unwrap();
    assert_eq!(found.states.len(), 34);
    assert!(found.notes[0].starts_with("6 frames have no value"));
    for s in &found.states {
        assert!((s.position.x.value - centre(s.time).x).abs() < 1e-12);
    }
    // The one that is there can still be measured from a fixed place.
    let place = Reference::Place(Point::new(0.1, 0.2));
    let lone = relative(&pair, 0, place, WINDOW).unwrap();
    assert_eq!((lone.states.len(), lone.notes.len()), (35, 0));
    assert!((lone.states[0].position.x.value - 0.2).abs() < 1e-12);
}

#[test]
fn objects_that_cannot_be_combined_are_refused() {
    let [a, b] = film(20, 0.0, &mut Noise::new(1));
    let mut pair = bodies([a[..10].to_vec(), b[10..].to_vec()], 0.0);
    let never = centre_of_mass(&pair, WINDOW);
    assert_eq!(never, Err(BodyError::NeverTogether));
    pair[0].nearer.value = 0.1;
    let depths = centre_of_mass(&pair, WINDOW);
    assert_eq!(depths, Err(BodyError::DifferentDistances));
    let nobody = relative(&pair, 2, Reference::CentreOfMass, WINDOW);
    assert_eq!(nobody, Err(BodyError::NoObjects));
}
