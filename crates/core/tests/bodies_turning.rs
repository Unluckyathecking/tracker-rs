//! Turning about fixed and moving points, with known answers.

use std::f64::consts::TAU;
use tracker_core::bodies::{Body, BodyError, Reference, Turning, turning, turning_followed};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
const WINDOW: usize = 7;
const PIVOT: Point = Point::new(0.7, -0.2);
const RADIUS: f64 = 0.25;

fn film(frames: u32, noise: f64, rng: &mut Noise, place: impl Fn(f64) -> Point) -> Vec<Sample> {
    let sample = |i| {
        let time = f64::from(i) / RATE;
        let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
        Sample {
            time,
            position: place(time) + error,
            // Wrong by a factor of two on purpose.
            cov: Cov2::round(noise.max(1e-7) / 2.0),
        }
    };
    (0..frames).map(sample).collect()
}

/// Angle of a wheel that starts at 2 rad with 3 rad/s and gains `gain` rad/s^2.
fn angle(t: f64, gain: f64) -> f64 {
    2.0 + 3.0 * t + gain * t * t / 2.0
}

fn wheel(t: f64, gain: f64) -> Point {
    PIVOT + Point::new(RADIUS, 0.0).rotated(angle(t, gain))
}

fn ball(mass: f64, track: Vec<Sample>) -> Body {
    Body::new("ball", Measured::new(mass, 0.0), track)
}

fn about_pivot(track: Vec<Sample>) -> Turning {
    turning(&[ball(0.4, track)], 0, Reference::Place(PIVOT), WINDOW, 0.0).unwrap()
}

#[test]
fn many_turns_are_counted_without_a_jump() {
    for gain in [0.0, 5.0, -5.0] {
        let track = film(180, 0.0, &mut Noise::new(1), |t| wheel(t, gain));
        let found = about_pivot(track);
        assert_eq!((found.turns.len(), found.notes.len()), (180, 0));
        for s in &found.turns {
            let rate = 3.0 + gain * s.time;
            assert!((s.angle.value - angle(s.time, gain)).abs() < 1e-9);
            assert!((s.radius.value - RADIUS).abs() < 1e-12);
            assert!((s.angular_velocity.unwrap().value - rate).abs() < 1e-7);
            assert!((s.angular_acceleration.unwrap().value - gain).abs() < 1e-5);
            let l = 0.4 * RADIUS * RADIUS * rate;
            assert!((s.angular_momentum.unwrap().value - l).abs() < 1e-8);
        }
    }
}

#[test]
fn a_thrown_ball_gains_the_angular_momentum_its_weight_gives() {
    const G: f64 = -9.81;
    let track = film(50, 0.0, &mut Noise::new(1), |t| {
        Point::new(1.5 * t, 4.0 * t + G * t * t / 2.0)
    });
    let launch = Reference::Place(Point::default());
    let found = turning(&[ball(0.4, track)], 0, launch, 5, 0.0).unwrap();
    // It starts on the centre itself.
    assert!(found.notes[0].starts_with("1 frame has no angle"));
    for s in &found.turns[2..] {
        // The weight's moment, m g x, added up over time.
        let l = 0.4 * G * 1.5 * s.time * s.time / 2.0;
        let error = s.angular_momentum.unwrap().value / l - 1.0;
        assert!(error.abs() < 0.01, "{error} at {}", s.time);
    }
}

#[test]
fn a_spinning_rod_keeps_its_angular_momentum_about_its_centre() {
    // Two balls on a rod whose centre of mass falls freely.
    let end = |t: f64, along: f64| {
        let centre = Point::new(1.2 * t, 4.0 * t - 4.905 * t * t);
        centre + Point::new(along, 0.0).rotated(-8.0 * t)
    };
    let mut rng = Noise::new(1);
    let pair = [
        ball(0.2, film(50, 0.0, &mut rng, |t| end(t, 0.3))),
        ball(0.6, film(50, 0.0, &mut rng, |t| end(t, -0.1))),
    ];
    for (object, l) in [(0, -8.0 * 0.2 * 0.09), (1, -8.0 * 0.6 * 0.01)] {
        let found = turning(&pair, object, Reference::CentreOfMass, WINDOW, 0.0).unwrap();
        for s in found.turns {
            assert!((s.angular_momentum.unwrap().value - l).abs() < 1e-7);
        }
    }
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    const RUNS: u32 = 300;
    const GAIN: f64 = 4.0;
    let mut rng = Noise::new(7);
    let (mut inside, mut total) = ([0u32; 5], 0);
    for _ in 0..RUNS {
        // One error each for the whole experiment.
        let stretch = 1.0 + 0.01 * rng.gaussian();
        let mass = 0.4 * (1.0 + 0.02 * rng.gaussian());
        let track = film(45, 0.001, &mut rng, |t| wheel(t, GAIN) * stretch);
        let body = Body::new("ball", Measured::new(mass, 0.008), track);
        let pivot = Reference::Place(PIVOT * stretch);
        let found = turning(&[body], 0, pivot, WINDOW, 0.01).unwrap();
        for s in found.turns.iter().step_by(9) {
            let rate = 3.0 + GAIN * s.time;
            let checks = [
                (Some(s.angle), angle(s.time, GAIN)),
                (s.angular_velocity, rate),
                (s.angular_acceleration, GAIN),
                (s.angular_momentum, 0.4 * RADIUS * RADIUS * rate),
                // The scale is reported beside a length, not within it.
                (Some(s.radius), RADIUS * stretch),
            ];
            for (count, (m, truth)) in inside.iter_mut().zip(checks) {
                let m = m.unwrap();
                *count += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
            }
            total += 1;
        }
    }
    let names = ["angle", "rate", "gain", "momentum", "radius"];
    for (count, name) in inside.iter().zip(names) {
        let coverage = f64::from(*count) / f64::from(total);
        println!(
            "PASSMARK coverage of turning {name}: {:.1} %",
            100.0 * coverage
        );
        assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
    }
}

#[test]
fn a_gap_of_several_turns_is_bridged_when_the_rate_is_steady() {
    let mut track = film(300, 0.0, &mut Noise::new(1), |t| wheel(t, 0.0));
    // Over one and a half turns unseen.
    track.drain(80..280);
    let found = about_pivot(track);
    assert!(found.notes.is_empty() && found.is_counted);
    let last = found.turns.last().unwrap();
    assert!((last.angle.value - angle(last.time, 0.0)).abs() < 1e-9);
}

#[test]
fn a_gap_that_hides_the_count_is_admitted() {
    // Turned back unseen, half a turn from where steady turning would lead.
    let place = |t: f64| {
        let turned = if t < 1.0 { 3.0 * t } else { 3.0 * t - 3.0 };
        PIVOT + Point::new(RADIUS, 0.0).rotated(turned)
    };
    let mut track = film(120, 0.0, &mut Noise::new(1), place);
    track.drain(50..70);
    let found = about_pivot(track);
    assert!(found.notes[0].contains("whole turns"), "{:?}", found.notes);
    assert!(!found.is_counted);
    // The rates either side are sound whatever the count.
    for s in &found.turns {
        assert!((s.angular_velocity.unwrap().value - 3.0).abs() < 1e-7);
    }
}

#[test]
fn a_wrong_count_after_a_noisy_gap_is_never_silent() {
    const RUNS: u32 = 1000;
    let mut rng = Noise::new(31);
    let (mut noted, mut wrong) = (0, 0);
    for _ in 0..RUNS {
        let gain = rng.uniform() - 0.5;
        let missing = 5 + (rng.uniform() * 245.0) as usize;
        let mut track = film(300, 0.002, &mut rng, |t| wheel(t, gain));
        track.drain(25..25 + missing);
        let found = about_pivot(track);
        let last = found.turns.last().unwrap();
        let is_wrong = (last.angle.value - angle(last.time, gain)).abs() > 1.0;
        assert!(!is_wrong || !found.notes.is_empty(), "missing {missing}");
        noted += found.notes.len();
        wrong += u32::from(is_wrong);
    }
    println!("PASSMARK turns after a gap: {wrong} of {RUNS} wrong, {noted} noted");
}

#[test]
fn turning_too_fast_for_the_camera_is_pointed_out() {
    let place = |t: f64| PIVOT + Point::new(RADIUS, 0.0).rotated(TAU * 0.45 * RATE * t);
    let found = about_pivot(film(30, 0.0, &mut Noise::new(1), place));
    assert!(found.notes[0].contains("which way it turns is not certain"));
    assert!(!found.is_counted);
}

#[test]
fn an_object_on_the_centre_has_no_angle() {
    let mut track = film(30, 0.001, &mut Noise::new(1), |_| PIVOT);
    for s in &mut track {
        s.cov = Cov2::round(0.001);
    }
    let found = turning(&[ball(1.0, track)], 0, Reference::Place(PIVOT), WINDOW, 0.0);
    assert_eq!(found, Err(BodyError::AtCentre("ball".into())));
}

/// Followed places are off together with their neighbours.
#[test]
fn followed_places_do_not_make_an_angle_surer_than_it_is() {
    const LINK: f64 = 0.85;
    const NOISE: f64 = 0.001;
    let mut rng = Noise::new(5);
    let (mut held, mut plain, mut all) = ([0_u32; 3], 0, 0_u32);
    for _ in 0..100 {
        let mut error = Point::new(rng.gaussian(), rng.gaussian());
        let sample = |i| {
            let time = f64::from(i) / RATE;
            let own = Point::new(rng.gaussian(), rng.gaussian());
            error = error * LINK + own * (1.0 - LINK * LINK).sqrt();
            Sample {
                time,
                position: wheel(time, 4.0) + error * NOISE,
                cov: Cov2::round(NOISE),
            }
        };
        let bodies = [ball(0.4, (0..60).map(sample).collect())];
        let about = Reference::Place(PIVOT);
        let found = turning_followed(&bodies, 0, about, WINDOW, 0.0).unwrap();
        let other = turning(&bodies, 0, about, WINDOW, 0.0).unwrap();
        assert!(found.is_counted);
        for (turn, other) in found.turns.iter().zip(&other.turns).step_by(7) {
            let t = turn.time;
            let is_held = |m: Measured, truth: f64| (m.value - truth).abs() <= 1.96 * m.sigma;
            all += 1;
            held[0] += u32::from(is_held(turn.angle, angle(t, 4.0)));
            held[1] += u32::from(is_held(turn.angular_velocity.unwrap(), 3.0 + 4.0 * t));
            held[2] += u32::from(is_held(turn.angular_acceleration.unwrap(), 4.0));
            plain += u32::from(is_held(other.angle, angle(t, 4.0)));
        }
    }
    let part = |count: u32| f64::from(count) / f64::from(all);
    for count in held {
        assert!((0.90..=0.99).contains(&part(count)), "{}", part(count));
    }
    assert!(part(plain) < 0.7, "{}", part(plain));
}
