//! Energies and how sure they are, from plain numbers in kilograms, metres and seconds.
//!
//! The errors that energies share are followed to the end and not added as if they were
//! separate:
//! - The mass is a factor of every energy, so its error moves all of them alike.
//! - The error of the scale moves every length alike. A height goes with it once, and the
//!   square of a speed twice.
//! - A speed is worked out from places near the one that gives the height, and followed
//!   places are off together. How much of the two errors is the same is not known, so they
//!   are added as if each made the other worse. No link between them can do more than that.

use tracker_core::geom::Measured;

/// Usual acceleration of free fall, in metres a second squared.
pub const G: f64 = 9.81;

/// How many standard uncertainties ± stands for.
pub const HALF: f64 = 1.96;

/// What is the same for every point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Given {
    pub mass: Measured,
    /// Taken as exact.
    pub g: f64,
    /// How far out every length may be together, as a fraction. `None` if no one fraction
    /// will do, as with marks along a ruler. Every error then counts as linked.
    pub scale: Option<f64>,
}

/// One point of the motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    /// Along both axes, without the error of the scale.
    pub velocity: [Measured; 2],
    /// Standard uncertainty of the speed, with that of the scale.
    pub speed_sigma: f64,
    /// Above the zero of the axes, with all of its uncertainty.
    pub height: Measured,
}

impl Moving {
    /// Speed squared.
    fn square(&self) -> f64 {
        self.velocity.iter().map(|v| v.value * v.value).sum()
    }

    /// What a slope misses in the square of a speed near zero, where it is flat. Without
    /// it, something at rest would have no energy for certain.
    fn bend(&self) -> f64 {
        let fourth = self.velocity.iter().map(|v| v.sigma.powi(4));
        fourth.sum::<f64>().sqrt()
    }

    /// Standard uncertainty of half the square of the speed, from the errors of places.
    fn own(&self) -> f64 {
        let parts = self.velocity.iter().map(|v| (v.value * v.sigma).powi(2));
        parts.sum::<f64>().sqrt().hypot(self.bend())
    }

    /// The same with the error of the scale.
    fn whole(&self) -> f64 {
        (self.square().sqrt() * self.speed_sigma).hypot(self.bend())
    }
}

/// The part of an uncertainty that is not from the scale.
fn without_scale(length: Measured, scale: f64) -> f64 {
    let shared = length.value * scale;
    (length.sigma.powi(2) - shared * shared).max(0.0).sqrt()
}

impl Given {
    /// An energy from that of one kilogram, or nothing if it cannot be worked out.
    fn times_mass(&self, each: f64, sigma: f64) -> Option<Measured> {
        let Measured { value, sigma: off } = self.mass;
        let energy = Measured::new(value * each, (value * sigma).hypot(each * off));
        (energy.value.is_finite() && energy.sigma.is_finite()).then_some(energy)
    }

    pub fn kinetic(&self, at: &Moving) -> Option<Measured> {
        self.times_mass(at.square() / 2.0, at.whole())
    }

    pub fn potential(&self, at: &Moving) -> Option<Measured> {
        let Measured { value, sigma } = at.height;
        self.times_mass(self.g * value, self.g * sigma)
    }

    pub fn sum(&self, at: &Moving) -> Option<Measured> {
        let each = at.square() / 2.0 + self.g * at.height.value;
        let sigma = match self.scale {
            Some(scale) => {
                let own = at.own() + self.g * without_scale(at.height, scale);
                own.hypot((at.square() + self.g * at.height.value) * scale)
            }
            None => at.whole() + self.g * at.height.sigma,
        };
        self.times_mass(each, sigma)
    }

    /// How much more the sum is at `last` than at `first`. `rise` is the difference in
    /// height, whose uncertainty leaves out what both heights share.
    pub fn change(&self, first: &Moving, last: &Moving, rise: Measured) -> Option<Measured> {
        let squares = last.square() - first.square();
        let each = squares / 2.0 + self.g * rise.value;
        let sigma = match self.scale {
            Some(scale) => {
                let own = first.own() + last.own() + self.g * without_scale(rise, scale);
                own.hypot((squares + self.g * rise.value) * scale)
            }
            None => first.whole() + last.whole() + self.g * rise.sigma,
        };
        self.times_mass(each, sigma)
    }
}

/// What can be said of a change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// It is within its ±. It may be as large as this, either way.
    CannotTell {
        most: f64,
    },
    Rose,
    Fell,
}

impl Verdict {
    pub fn of(change: Measured) -> Self {
        let half = HALF * change.sigma;
        if change.value.abs() <= half {
            let most = change.value.abs() + half;
            Self::CannotTell { most }
        } else if change.value > 0.0 {
            Self::Rose
        } else {
            Self::Fell
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::synth::Noise;

    const EXACT: Given = Given {
        mass: Measured::new(1.0, 0.0),
        g: G,
        scale: Some(0.0),
    };

    fn moving(vx: Measured, vy: Measured, height: Measured, scale: f64) -> Moving {
        let speed = vx.value.hypot(vy.value);
        let own = (vx.value * vx.sigma).hypot(vy.value * vy.sigma) / speed.max(1e-300);
        Moving {
            velocity: [vx, vy],
            speed_sigma: own.hypot(speed * scale),
            height: Measured::new(height.value, height.sigma.hypot(height.value * scale)),
        }
    }

    fn sure(value: f64) -> Measured {
        Measured::new(value, 0.0)
    }

    fn close(found: f64, expected: f64) {
        let off = (found - expected).abs();
        assert!(
            off <= 1e-9 * expected.abs().max(1.0),
            "{found}, not {expected}"
        );
    }

    #[test]
    fn energies_are_what_a_book_says() {
        let given = Given {
            mass: sure(0.2),
            ..EXACT
        };
        let at = moving(sure(3.0), sure(-4.0), sure(-1.5), 0.0);
        close(given.kinetic(&at).unwrap().value, 2.5);
        close(given.potential(&at).unwrap().value, -2.943);
        close(given.sum(&at).unwrap().value, -0.443);
        assert_eq!(given.sum(&at).unwrap().sigma, 0.0);
    }

    /// Both energies are a percent off together, so their sum is too, and not less as if
    /// one could make up for the other.
    #[test]
    fn the_error_of_the_mass_is_shared() {
        let given = Given {
            mass: Measured::new(2.0, 0.02),
            ..EXACT
        };
        let at = moving(sure(2.0), sure(0.0), sure(1.0), 0.0);
        let [k, u, sum] = [given.kinetic(&at), given.potential(&at), given.sum(&at)];
        let [k, u, sum] = [k, u, sum].map(Option::unwrap);
        close(sum.sigma, k.sigma + u.sigma);
        // Below the zero they do make up for each other.
        let below = moving(sure(2.0), sure(0.0), sure(-2.0 / G), 0.0);
        close(given.sum(&below).unwrap().sigma, 0.0);
    }

    /// Compared with working everything out again with a scale that is off.
    #[test]
    fn the_error_of_the_scale_is_shared() {
        let scale = 0.01;
        let given = Given {
            scale: Some(scale),
            ..EXACT
        };
        for height in [1.3, -0.4] {
            let at = |k: f64| moving(sure(3.0 * k), sure(1.0 * k), sure(height * k), scale);
            let slope = |of: fn(&Given, &Moving) -> Option<Measured>| {
                let value = |k: f64| of(&given, &at(k)).unwrap().value;
                (value(1.0 + 1e-6) - value(1.0 - 1e-6)).abs() / 2e-6
            };
            for of in [Given::kinetic, Given::potential, Given::sum] {
                let found = of(&given, &at(1.0)).unwrap().sigma;
                assert!((found - scale * slope(of)).abs() < 1e-7, "{found}");
            }
        }
    }

    /// How often ± of the sum holds the truth, if the errors of speed and height are linked
    /// this much. Never less than it says, whichever way they go together.
    #[test]
    fn the_sum_is_never_surer_than_it_says() {
        let mut noise = Noise::new(5);
        let (off_v, off_h) = (0.05, 0.02);
        for (vy, height) in [(4.0, 1.0), (-4.0, 1.0), (0.3, 2.0), (0.0, 0.5)] {
            for link in [-1.0, -0.7, 0.0, 0.7, 1.0_f64] {
                let truth = vy * vy / 2.0 + G * height;
                let trials = 4000;
                let held = (0..trials).filter(|_| {
                    let (a, b, c) = (noise.gaussian(), noise.gaussian(), noise.gaussian());
                    let linked = link * a + (1.0 - link * link).sqrt() * b;
                    let found = moving(
                        Measured::new(off_v * c, off_v),
                        Measured::new(vy + off_v * a, off_v),
                        Measured::new(height + off_h * linked, off_h),
                        0.0,
                    );
                    let sum = EXACT.sum(&found).unwrap();
                    (sum.value - truth).abs() <= HALF * sum.sigma
                });
                let part = held.count() as f64 / f64::from(trials);
                assert!(part > 0.94, "{part} at {vy} with a link of {link}");
            }
        }
    }

    /// A square is flat at zero, so its slope alone would say that rest is certain.
    #[test]
    fn something_at_rest_is_not_known_to_have_no_energy() {
        let mut noise = Noise::new(6);
        for speed in [0.0, 0.5, 1.0, 2.0, 3.0, 5.0] {
            let trials = 8000;
            let held = (0..trials).filter(|_| {
                let mut near = |value: f64| Measured::new(value + noise.gaussian(), 1.0);
                let found = moving(near(speed), near(0.0), sure(0.0), 0.0);
                let kinetic = EXACT.kinetic(&found).unwrap();
                (kinetic.value - speed * speed / 2.0).abs() <= HALF * kinetic.sigma
            });
            let part = held.count() as f64 / f64::from(trials);
            assert!(part > 0.93, "{part} at {speed}");
        }
    }

    #[test]
    fn a_change_leaves_out_what_both_ends_share() {
        let scale = 0.01;
        let given = Given {
            mass: Measured::new(0.5, 0.05),
            g: G,
            scale: Some(scale),
        };
        // It falls 1 m and gets as fast as that makes it.
        let fast = (2.0 * G).sqrt();
        let first = moving(sure(0.0), sure(0.0), sure(1.0), scale);
        let last = moving(sure(0.0), sure(-fast), sure(0.0), scale);
        let rise = Measured::new(-1.0, scale);
        let change = given.change(&first, &last, rise).unwrap();
        close(change.value, 0.0);
        // The mass cannot turn no change into one. A wrong length can.
        close(change.sigma, 0.5 * G * scale);
        assert!(matches!(Verdict::of(change), Verdict::CannotTell { .. }));
    }

    #[test]
    fn with_marks_along_a_ruler_everything_counts_as_linked() {
        let line = Given {
            scale: Some(0.01),
            ..EXACT
        };
        let marks = Given {
            scale: None,
            ..EXACT
        };
        let v = Measured::new(3.0, 0.02);
        let at = moving(v, v, Measured::new(1.0, 0.01), 0.01);
        let [a, b] = [line, marks].map(|given| given.sum(&at).unwrap().sigma);
        assert!(b >= a, "{b} is less than {a}");
        let k = marks.kinetic(&at).unwrap().sigma;
        close(b, k + marks.potential(&at).unwrap().sigma);
    }

    #[test]
    fn a_change_is_only_claimed_beyond_its_uncertainty() {
        let verdict = |value| Verdict::of(Measured::new(value, 1.0));
        assert_eq!(verdict(1.0), Verdict::CannotTell { most: 1.0 + HALF });
        assert_eq!(verdict(-1.9), Verdict::CannotTell { most: 1.9 + HALF });
        assert_eq!(
            (verdict(2.0), verdict(-2.0)),
            (Verdict::Rose, Verdict::Fell)
        );
        assert_eq!(Verdict::of(sure(0.0)), Verdict::CannotTell { most: 0.0 });
    }

    #[test]
    fn numbers_that_are_too_large_give_no_energy() {
        let at = moving(sure(1e200), sure(0.0), sure(1.0), 0.0);
        assert_eq!(EXACT.kinetic(&at), None);
        assert_eq!(EXACT.sum(&at), None);
    }
}
