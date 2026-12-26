//! How often the ± in the window holds what really happened, counted on made-up collisions.

use super::super::model::Frames;
use super::*;
use tracker_core::bodies::{Body, collide, find_contact};
use tracker_core::geom::small_sample_widening;
use tracker_core::kinematics::Sample;

/// Two objects on a line that meet about half way through the clip.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub masses: [f64; 2],
    /// Speeds in m/s right before and right after they meet.
    pub speeds: [[f64; 2]; 2],
    /// How fast whatever moves slows down, in m/s^2.
    pub friction: f64,
    /// For how many frames they push on each other, with a steady force.
    pub lasts: f64,
    /// Frames with points on each side.
    pub each: usize,
    /// For followed objects, how much of its error a place keeps from the one before it.
    /// `None` for places put by hand.
    pub followed: Option<f64>,
    /// Pixels between their middles as they touch.
    pub apart: f64,
    /// 1 for all the errors that are allowed for, and 0 for none at all.
    pub errors: f64,
}

/// Standard error of each followed place, in pixels.
const ERROR: f64 = 0.2;

pub const BOUNCE: Case = Case {
    masses: MASSES,
    speeds: [BEFORE, AFTER],
    friction: 0.0,
    lasts: 0.0,
    each: 15,
    followed: None,
    apart: 0.0,
    errors: 1.0,
};

impl Case {
    /// Metres from where the lines before and after cross, this long after that.
    fn moved(&self, which: usize, time: f64) -> f64 {
        let [before, after] = self.speeds.map(|speeds| speeds[which]);
        let speed = if time < 0.0 { before } else { after };
        let half = self.lasts / RATE / 2.0;
        let bend = if time.abs() < half {
            (after - before) * (half - time.abs()).powi(2) / (4.0 * half)
        } else {
            0.0
        };
        let stops = if self.friction > 0.0 {
            speed.abs() / self.friction
        } else {
            f64::INFINITY
        };
        let time = time.min(stops);
        bend + speed * time - speed.signum() * self.friction * time * time / 2.0
    }

    /// Momentum and kinetic energy before, then after.
    pub fn real(&self) -> [f64; 4] {
        let sum = |speeds: [f64; 2], of: fn(f64, f64) -> f64| {
            of(self.masses[0], speeds[0]) + of(self.masses[1], speeds[1])
        };
        let energy = |mass, speed: f64| mass * speed * speed / 2.0;
        let [before, after] = self.speeds;
        [
            sum(before, |mass, speed| mass * speed),
            sum(before, energy),
            sum(after, |mass, speed| mass * speed),
            sum(after, energy),
        ]
    }

    /// Of the total momentum from these frames: the least there can be, with friction
    /// known to be nothing, and the most that allowing for some may make of it.
    ///
    /// Each velocity is the slope of a line, carried on to the contact with a bend that is
    /// half the deceleration. The frames show that bend with the variance `seen`. The core
    /// says that it allows for about 0.15 m/s^2, so before any frame the bend has the
    /// variance `usual`. Both together leave less than either. How much the noise is has to
    /// be judged from the spare points, which are three fewer than the frames.
    fn variances(&self, frames: Frames, contact: f64) -> [f64; 2] {
        let count = (frames.to - frames.from + 1) as f64;
        let middle = (frames.from + frames.to) as f64 / 2.0;
        let squares = (frames.from..=frames.to).map(|f| ((f as f64 - middle) / RATE).powi(2));
        let mean = squares.clone().sum::<f64>() / count;
        let curve: f64 = squares.map(|square| (square - mean).powi(2)).sum();

        let calibration = metre().calibration;
        let place = (calibration.click_error() / PIXELS_PER_METRE).powi(2);
        let slope = place / (count * mean);
        let (seen, usual) = (place / curve, (0.15f64 / 2.0).powi(2));
        let climb = 2.0 * (contact - middle / RATE);
        let friction = climb * climb * seen * usual / (seen + usual);

        let masses: f64 = self.masses.iter().map(|mass| mass * mass).sum();
        let scale = (self.real()[0] * calibration.scale_uncertainty().unwrap()).powi(2);
        let widening = small_sample_widening(frames.to - frames.from - 2);
        [
            masses * slope + scale,
            masses * (slope + friction) * widening.powi(2) + scale,
        ]
    }

    pub fn session(&self, noise: &mut Noise) -> Session {
        let mut project = metre();
        let contact = 29.5 + 0.98 * (noise.uniform() - 0.5);
        let click = self.errors * project.calibration.click_error();
        let link = self.followed.unwrap_or_default();
        let size = if self.followed.is_some() {
            self.errors * ERROR
        } else {
            click
        };
        for (which, object) in project.objects.iter_mut().enumerate() {
            object.marks.clear();
            let mut any = || Point::new(noise.gaussian(), noise.gaussian());
            // The click that an object is followed from moves all of its places alike.
            let start = any() * if self.followed.is_some() { click } else { 0.0 };
            let mut error = any();
            for frame in 30 - self.each..30 + self.each {
                error = error * link + any() * (1.0 - link.powi(2)).sqrt();
                let moved = self.moved(which, (frame as f64 - contact) / RATE);
                let x = 350.0 + self.apart * which as f64 + PIXELS_PER_METRE * moved;
                let place = Point::new(x, 260.0) + start;
                let is_click = self.followed.is_some() && frame == 30 - self.each;
                let off = error * if is_click { 0.0 } else { size };
                let mark = Mark {
                    cov: Cov2::round(if is_click { 0.0 } else { size }),
                    run: self.followed.map(|_| which as u32),
                    ..Mark::by_hand(frame as f64 / RATE, place + off, 14.0)
                };
                object.marks.insert(frame, mark);
            }
        }
        // Its ends are off by as much as is allowed for.
        if let Some(Scale::Line { a, b, .. }) = &mut project.calibration.scale {
            a.x += click * noise.gaussian();
            b.x += click * noise.gaussian();
        }
        let mut session = open(project);
        for (place, mass) in self.masses.into_iter().enumerate() {
            weigh(&mut session, place, Measured::new(mass, 0.0));
        }
        session
    }

    /// In how many per cent of the collisions with a result ± holds each real value, and
    /// in how many there is none.
    fn count(&self, runs: u32, seed: u64) -> ([f64; 4], f64) {
        let mut noise = Noise::new(seed);
        let (mut held, mut found) = ([0u32; 4], 0u32);
        for _ in 0..runs {
            let Some(Ok(one)) = reading(&self.session(&mut noise)).collision else {
                continue;
            };
            found += 1;
            let totals = [one.before.total, one.after.total];
            let shown = totals.map(|total| [total.momentum.x, total.kinetic_energy]);
            for ((held, shown), real) in held.iter_mut().zip(shown.concat()).zip(self.real()) {
                *held += u32::from((shown.value - real).abs() <= 1.96 * shown.sigma);
            }
        }
        let part = |count: u32, of: u32| 100.0 * f64::from(count) / f64::from(of.max(1));
        (held.map(|held| part(held, found)), part(runs - found, runs))
    }
}

#[test]
fn the_uncertainties_hold_what_really_happened() {
    let counted = [0.0, 0.1].map(|friction| {
        let case = Case { friction, ..BOUNCE };
        let (held, without) = case.count(400, 20_261_224);
        println!("PASSMARK window, friction {friction}: held {held:.1?} %, none {without:.1} %");
        (friction, held, without)
    });
    for (friction, held, without) in counted {
        assert!(without < 2.0, "{without}");
        // That it is not too wide is for the next test, as 100 % would not show by how much.
        for held in held {
            assert!(held >= 90.0, "{friction} {held}");
        }
    }
}

/// Few frames cannot show whether there is friction, so the core allows for some, and on
/// an air track the ± is wider than it has to be. This is by how much it may be.
#[test]
fn the_uncertainty_is_no_wider_than_allowing_for_friction_must_make_it() {
    for (friction, each) in [(0.0, 15), (0.0, 29), (0.1, 15), (0.1, 29)] {
        let case = Case {
            friction,
            each,
            ..BOUNCE
        };
        let mut noise = Noise::new(5_000 + each as u64);
        let mut sums = [0.0; 3];
        for _ in 0..200 {
            let found = reading(&case.session(&mut noise));
            let (Ok(sides), Some(Ok(one))) = (found.sides, found.collision) else {
                continue;
            };
            for (frames, steady) in [(sides.before, &one.before), (sides.after, &one.after)] {
                let [ideal, most] = case.variances(frames, one.time.value);
                let shown = steady.total.momentum.x.sigma.powi(2);
                for (sum, more) in sums.iter_mut().zip([ideal, most, shown]) {
                    *sum += more;
                }
            }
        }
        let [ideal, most, shown] = sums.map(f64::sqrt);
        let (may, is) = (most / ideal, shown / ideal);
        println!("WIDTH friction {friction}, {each} frames: {is:.2} times the least, may {may:.2}");
        // The rest is for chance, and for the moment of contact not being known exactly.
        assert!(is <= 1.05 * may, "{friction} {each}: {is} {may}");
    }
}

/// The window only passes on what the core says about the same places.
#[test]
fn the_window_has_the_numbers_of_the_core() {
    let session = BOUNCE.session(&mut Noise::new(31));
    let calibration = &session.project().calibration;
    let Some(Scale::Line { a, b, .. }) = calibration.scale else {
        panic!("a known length");
    };
    let metres = 1.0 / a.distance(b);
    let bodies = [0, 1].map(|which| {
        let marks = session.project().objects[which].marks.values();
        let samples = marks.map(|mark| Sample {
            time: mark.time,
            position: mark.pixel * metres,
            cov: Cov2::round(calibration.click_error() * metres),
        });
        let mass = Measured::new(BOUNCE.masses[which], 0.0);
        Body::new("", mass, samples.collect())
    });
    let contact = find_contact(&bodies).unwrap();
    let scale = calibration.scale_uncertainty().unwrap();
    let core = collide(&bodies, "m", contact.before, contact.after, scale).unwrap();
    let window = collision(&session);
    for (one, other) in [(&core.before, &window.before), (&core.after, &window.after)] {
        assert_eq!(one.frames, other.frames);
        let (one, other) = (one.total, other.total);
        for (one, other) in [
            (one.momentum.x, other.momentum.x),
            (one.kinetic_energy, other.kinetic_energy),
        ] {
            let close = |a: f64, b: f64| (a - b).abs() < 1e-6 * a.abs();
            assert!(close(one.value, other.value), "{one:?} {other:?}");
            assert!(close(one.sigma, other.sigma), "{one:?} {other:?}");
        }
    }
}
