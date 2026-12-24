//! Finding collisions in made-up tracks, and measuring them from the suggestion.

use tracker_core::bodies::{Body, BodyError, Contact, Verdict, collide, find_contact};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const MASS: [f64; 2] = [0.4, 0.9];
const BEFORE: [f64; 2] = [0.9, -0.3];
/// For a restitution of 0.6, by hand.
const AFTER: [f64; 2] = [-0.429_230_769_230_769_3, 0.290_769_230_769_230_7];

/// Positions along the track from accelerations worked out in small steps.
struct Run {
    rate: f64,
    noise: f64,
    frames: usize,
}

const FILM: Run = Run {
    rate: 30.0,
    noise: 0.001,
    frames: 40,
};

impl Run {
    fn film(&self, rng: &mut Noise, place: impl Fn(f64) -> [Point; 2]) -> [Body; 2] {
        let mut tracks = [Vec::new(), Vec::new()];
        for i in 0..self.frames {
            let time = i as f64 / self.rate;
            for (track, position) in tracks.iter_mut().zip(place(time)) {
                let error = Point::new(rng.gaussian(), rng.gaussian()) * self.noise;
                track.push(Sample {
                    time,
                    position: position + error,
                    cov: Cov2::round(self.noise),
                });
            }
        }
        let [a, b] = tracks;
        let mass = |k: usize| Measured::new(MASS[k], 0.0);
        [Body::new("A", mass(0), a), Body::new("B", mass(1), b)]
    }
}

/// Trolleys that meet at `contact`, slowed by friction all the while. Their marks
/// are at different heights.
fn trolleys(t: f64, contact: f64, friction: f64) -> [Point; 2] {
    let since = t - contact;
    [0, 1].map(|k| {
        let v = if since < 0.0 { BEFORE[k] } else { AFTER[k] };
        let slowed = v * since - v.signum() * friction * since * since / 2.0;
        Point::new(0.5 + 0.12 * k as f64 + slowed, 0.1 + 0.05 * k as f64)
    })
}

/// Late enough and early enough for both sides to be seen.
fn some_time(rng: &mut Noise, film: &Run) -> f64 {
    (0.3 + 0.4 * rng.uniform()) * film.frames as f64 / film.rate
}

fn check_spans(found: &Contact, from: f64, to: f64) {
    assert!(
        found.before.to < from && found.after.from > to,
        "{found:?} for {from} to {to}"
    );
}

#[test]
fn a_collision_is_found_and_measured_without_help() {
    const RUNS: u32 = 1000;
    let mut rng = Noise::new(3);
    let mut inside = [0u32; 4];
    let (mut skipped, mut late) = (0.0, 0.0f64);
    for _ in 0..RUNS {
        let contact = some_time(&mut rng, &FILM);
        let bodies = FILM.film(&mut rng, |t| trolleys(t, contact, 0.0));
        let found = find_contact(&bodies).unwrap();
        check_spans(&found, contact, contact);
        late = late.max((found.time - contact).abs());
        skipped += (found.after.from - found.before.to) * FILM.rate - 1.0;
        let c = collide(&bodies, "m", found.before, found.after, 0.0).unwrap();
        let e = c.restitution.unwrap().coefficient;
        let checks = [
            (c.before.objects[0].velocity.x, BEFORE[0]),
            (c.after.objects[1].velocity.x, AFTER[1]),
            (c.momentum_change.x, 0.0),
            (e, 0.6),
        ];
        for (count, (m, truth)) in inside.iter_mut().zip(checks) {
            *count += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
        }
    }
    let skipped = skipped / f64::from(RUNS);
    println!("PASSMARK contact time within {late:.4} s, {skipped:.1} frames left out");
    assert!(late < 0.5 / FILM.rate && skipped < 2.5, "{late} {skipped}");
    for (count, name) in inside.iter().zip(["before", "after", "change", "bounce"]) {
        let coverage = f64::from(*count) / f64::from(RUNS);
        println!(
            "PASSMARK coverage from suggested frames, {name}: {:.1} %",
            100.0 * coverage
        );
        assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
    }
}

#[test]
fn friction_is_followed_back_to_the_contact() {
    const FRICTION: f64 = 0.1;
    let mut rng = Noise::new(5);
    let film = Run {
        frames: 120,
        ..FILM
    };
    let (mut inside, mut square, mut noted, mut differ) = (0, 0.0, 0, 0);
    for _ in 0..500 {
        let contact = some_time(&mut rng, &film);
        // Slow enough for neither trolley to stop.
        let bodies = film.film(&mut rng, |t| trolleys(t, contact, FRICTION));
        let found = find_contact(&bodies).unwrap();
        check_spans(&found, contact, contact);
        let c = collide(&bodies, "m", found.before, found.after, 0.0).unwrap();
        let v = c.before.objects[0].velocity.x;
        inside += u32::from((v.value - BEFORE[0]).abs() < 1.96 * v.sigma);
        square += (v.value - BEFORE[0]).powi(2);
        noted += found.notes.len();
        differ += u32::from(c.momentum == Verdict::Differ);
    }
    let rms = f64::sqrt(square / 500.0);
    println!(
        "PASSMARK speed at contact with friction: rms error {rms:.4} m/s, {inside} of 500 held, {noted} spans cut, {differ} false alarms"
    );
    // One per cent of the speed.
    assert!(rms < 0.009, "{rms}");
    // Even slowing is no reason to use fewer frames.
    assert!(inside >= 460 && noted <= 25, "{inside} {noted}");
    assert!(differ < 40, "{differ}");
}

#[test]
fn trolleys_that_stick_on_a_real_bench_keep_their_momentum() {
    const RUNS: u32 = 300;
    let mut rng = Noise::new(37);
    for friction in [0.0, 0.02, 0.05, 0.1, 0.2] {
        let mut differ = 0;
        for _ in 0..RUNS {
            // 0.5 kg at 0.8 m/s, onto as much at rest.
            let contact = (20.0 + rng.uniform()) / FILM.rate;
            let mut bodies = FILM.film(&mut rng, |t| {
                let since = t - contact;
                let slowed = friction * since * since / 2.0;
                let speeds = if since < 0.0 { [0.8, 0.0] } else { [0.4, 0.4] };
                let place = |k: usize| {
                    let moving = f64::from(u8::from(speeds[k] > 0.0));
                    let x = speeds[k] * since - moving * slowed;
                    Point::new(0.5 + 0.1 * k as f64 + x, 0.1)
                };
                [place(0), place(1)]
            });
            for body in &mut bodies {
                body.mass = Measured::new(0.5, 0.0);
            }
            let found = find_contact(&bodies).unwrap();
            let c = collide(&bodies, "m", found.before, found.after, 0.0).unwrap();
            differ += u32::from(c.momentum == Verdict::Differ);
        }
        println!("PASSMARK false alarms with friction of {friction} m/s2: {differ} of {RUNS}");
        assert!(differ < 25, "{friction} {differ}");
    }
}

#[test]
fn a_trolley_that_stops_does_not_spoil_its_speed() {
    // Friction stops the second trolley part way through what is filmed.
    let mut rng = Noise::new(41);
    let film = Run {
        frames: 120,
        ..FILM
    };
    let (mut inside, mut noted) = (0, 0);
    for _ in 0..200 {
        let contact = 1.0 + 0.2 * rng.uniform();
        let bodies = film.film(&mut rng, |t| {
            // 0.29 m/s is gone after one second.
            let stop = AFTER[1] / 0.3;
            let [a, _] = trolleys(t, contact, 0.0);
            let [_, b] = trolleys(t.min(contact + stop), contact, 0.3);
            [a, b]
        });
        let found = find_contact(&bodies).unwrap();
        let c = collide(&bodies, "m", found.before, found.after, 0.0).unwrap();
        let v = c.after.objects[1].velocity.x;
        inside += u32::from((v.value - AFTER[1]).abs() < 1.96 * v.sigma);
        noted += found.notes.len();
    }
    println!("PASSMARK speed before stopping: {inside} of 200 held, {noted} noted");
    assert!(inside >= 180 && noted >= 195, "{inside} {noted}");
}

#[test]
fn a_bounce_off_a_wall_is_not_the_collision() {
    let mut rng = Noise::new(9);
    let film = Run { frames: 90, ..FILM };
    for _ in 0..200 {
        let contact = 1.8 + 0.2 * rng.uniform();
        let bounce = 0.9 + 0.2 * rng.uniform();
        let bodies = film.film(&mut rng, |t| {
            let [mut a, b] = trolleys(t, contact, 0.0);
            if t < bounce {
                // Coming from the other way, faster than it leaves.
                a.x = trolleys(bounce, contact, 0.0)[0].x + 1.2 * (bounce - t);
            }
            [a, b]
        });
        let found = find_contact(&bodies).unwrap();
        check_spans(&found, contact, contact);
        assert!(found.before.from > bounce, "{found:?} for {bounce}");
        assert!(found.after.from < contact + 0.15);
    }
}

#[test]
fn a_soft_push_lasting_many_frames_is_left_out() {
    // Magnets that push evenly for a fifth of a second.
    const LASTS: f64 = 0.2;
    let mut rng = Noise::new(15);
    let mut inside = 0;
    let film = Run { frames: 60, ..FILM };
    for _ in 0..200 {
        let start = 0.8 + 0.3 * rng.uniform();
        let bodies = film.film(&mut rng, |t| {
            let during = (t - start).clamp(0.0, LASTS);
            [0, 1].map(|k| {
                let gain = (AFTER[k] - BEFORE[k]) / LASTS;
                let after = (t - start - LASTS).max(0.0);
                let moved = BEFORE[k] * (t - start) + gain * during * (during / 2.0 + after);
                Point::new(0.3 + 0.4 * k as f64 + moved, 0.1)
            })
        });
        let found = find_contact(&bodies).unwrap();
        // The first moments of the push move them by less than the noise.
        check_spans(&found, start + 0.04, start + LASTS - 0.04);
        let c = collide(&bodies, "m", found.before, found.after, 0.0).unwrap();
        let v = c.after.objects[0].velocity.x;
        inside += u32::from((v.value - AFTER[0]).abs() < 1.96 * v.sigma);
    }
    println!("PASSMARK speed after a soft push: {inside} of 200 held");
    assert!(inside >= 180, "{inside}");
}

#[test]
fn a_glancing_collision_of_thrown_discs_is_found() {
    let mut rng = Noise::new(21);
    let film = Run { frames: 80, ..FILM };
    for _ in 0..200 {
        let contact = some_time(&mut rng, &film);
        let normal = Point::new(1.0, 0.0).rotated(0.5);
        let bodies = film.film(&mut rng, |t| {
            let since = t - contact;
            // Equal pushes on the two, along the line of centres.
            let push = normal * (0.25 * since.max(0.0));
            let a = Point::new(0.7, 0.1) * since - push * (1.0 / MASS[0]);
            let b = normal * 0.08 + push * (1.0 / MASS[1]);
            [a, b]
        });
        let found = find_contact(&bodies).unwrap();
        check_spans(&found, contact, contact);
        let c = collide(&bodies, "m", found.before, found.after, 0.0).unwrap();
        assert_ne!(c.energy, Verdict::AgreeLoosely);
        let line = c.restitution.unwrap().line;
        assert!((line + normal).length() < 0.05, "{line:?}");
    }
}

#[test]
fn objects_that_do_not_collide_are_not_said_to() {
    let mut rng = Noise::new(27);
    let mut wrong = [0; 3];
    for run in 0..600 {
        let film = Run {
            frames: 30 + run % 90,
            ..FILM
        };
        let bodies = film.film(&mut rng, |t| match run % 3 {
            0 => [Point::new(0.8 * t, 0.0), Point::new(3.0, 0.2)],
            // One thrown past another.
            1 => {
                let fall = -4.9 * t * t;
                [Point::new(2.0 * t, 4.0 * t + fall), Point::new(4.0, 1.0)]
            }
            _ => [
                Point::new((3.0 * t).sin(), 0.0),
                Point::new(2.0 + (2.0 * t).cos(), 0.0),
            ],
        });
        match find_contact(&bodies) {
            Err(error) => assert_eq!(error, BodyError::NoContact),
            Ok(_) => wrong[run % 3] += 1,
        }
    }
    println!("PASSMARK collisions seen where there were none: {wrong:?} of 200 each");
    assert!(wrong.iter().all(|w| *w <= 2), "{wrong:?}");
}

#[test]
fn a_short_film_is_refused() {
    let film = Run { frames: 8, ..FILM };
    let bodies = film.film(&mut Noise::new(1), |t| trolleys(t, 0.13, 0.0));
    assert_eq!(find_contact(&bodies), Err(BodyError::NoContact));
}
