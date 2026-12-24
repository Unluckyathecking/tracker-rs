//! Follow bodies under forces from one frame to the next.
//!
//! The method is the pair of orders 5 and 4 by Dormand and Prince (1980). The
//! difference between the two says how good each step is, and steps are made as short
//! as that needs. Small errors can still grow afterwards, so everything is worked out
//! twice, and only what both agree on is given.

use super::MotionError;
use super::forces::{Angles, State, System};
use super::formulas::Work;

/// When each stage is, as a part of the step.
const WHEN: [f64; 7] = [0.0, 0.2, 0.3, 0.8, 8.0 / 9.0, 1.0, 1.0];

/// How each stage follows from those before it. The last is the end of the step.
const STAGES: [[f64; 6]; 7] = [
    [0.0; 6],
    [0.2, 0.0, 0.0, 0.0, 0.0, 0.0],
    [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
    [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
    [
        19372.0 / 6561.0,
        -25360.0 / 2187.0,
        64448.0 / 6561.0,
        -212.0 / 729.0,
        0.0,
        0.0,
    ],
    [
        9017.0 / 3168.0,
        -355.0 / 33.0,
        46732.0 / 5247.0,
        49.0 / 176.0,
        -5103.0 / 18656.0,
        0.0,
    ],
    [
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
    ],
];

/// What to add up for the difference between the two orders.
const DIFFERENCE: [f64; 7] = [
    71.0 / 57600.0,
    0.0,
    -71.0 / 16695.0,
    71.0 / 1920.0,
    -17253.0 / 339_200.0,
    22.0 / 525.0,
    -1.0 / 40.0,
];

/// Steps tried between two frames before giving up. A close pass takes hundreds. A
/// force that jumps back and forth would take millions.
const MOST_TRIES: usize = 10_000;

/// How large the error of one step may be.
struct Care {
    /// In pixels, or in pixels over the whole run for a velocity.
    pixels: f64,
    /// As a part of the distance from the axes, or of the speed.
    part: f64,
    /// Fewest steps from one frame to the next.
    steps: f64,
}

const ROUGH: Care = Care {
    pixels: 1e-7,
    part: 1e-10,
    steps: 4.0,
};
const FINE: Care = Care {
    pixels: 1e-9,
    part: 1e-12,
    steps: 8.0,
};

/// How far apart the two may end up, in pixels and as a part of the way gone. The
/// careful one is much nearer the truth than this.
const AGREE: (f64, f64) = (0.01, 1e-6);

/// The start of a run, and what it is measured by.
pub struct Run<'a> {
    pub system: &'a System,
    pub start: State,
    pub angles: Angles,
    /// Of each frame, in order. The start is at the first.
    pub times: &'a [f64],
    /// The length of one pixel.
    pub pixel: f64,
}

struct Now {
    time: f64,
    state: State,
    rates: State,
    angles: Angles,
}

impl Run<'_> {
    /// The state in each frame, and how fast it changes.
    pub fn solve(&self, work: &mut Work) -> Result<Vec<(State, State)>, MotionError> {
        let rough = self.follow(&ROUGH, work)?;
        let fine = self.follow(&FINE, work)?;
        let mut furthest: f64 = 0.0;
        for (((a, _), (b, _)), time) in rough.iter().zip(&fine).zip(self.times) {
            for k in 0..2 {
                furthest = furthest.max(b[k].place.distance(self.start[k].place));
                let apart = a[k].place.distance(b[k].place);
                if apart > AGREE.0 * self.pixel + AGREE.1 * furthest {
                    return Err(MotionError::Unsure(*time));
                }
            }
        }
        Ok(fine)
    }

    fn follow(&self, care: &Care, work: &mut Work) -> Result<Vec<(State, State)>, MotionError> {
        let Some((first, later)) = self.times.split_first() else {
            return Ok(Vec::new());
        };
        work.spend(self.system.cost())?;
        let rates = self.system.rates(*first, &self.start, &self.angles);
        if !is_finite(&rates) {
            return Err(MotionError::NoForce(*first));
        }
        let mut now = Now {
            time: *first,
            state: self.start,
            rates,
            angles: self.angles,
        };
        let mut states = vec![(self.start, rates)];
        let mut step = f64::INFINITY;
        for end in later {
            (now, step) = self.advance(now, *end, step, care, work)?;
            states.push((now.state, now.rates));
        }
        Ok(states)
    }

    /// Go on to the time of the next frame. Also gives a good length for the step after.
    fn advance(
        &self,
        mut now: Now,
        end: f64,
        mut step: f64,
        care: &Care,
        work: &mut Work,
    ) -> Result<(Now, f64), MotionError> {
        let longest = (end - now.time) / care.steps;
        let mut has_force = true;
        for _ in 0..MOST_TRIES {
            let left = end - now.time;
            let tried = step.min(longest);
            // Not leaving a sliver for the last step.
            let (length, time) = if tried >= 0.99 * left {
                (left, end)
            } else {
                (tried, now.time + tried)
            };
            if time <= now.time {
                break;
            }
            work.spend(6 * self.system.cost())?;
            let (next, difference) = self.attempt(&now, length, time);
            let error = self.error(&now.state, &next.state, &difference, care);
            has_force = error.is_finite() && is_finite(&next.rates);
            if !has_force {
                step = length / 10.0;
                continue;
            }
            step = length * (0.9 * error.powf(-0.2)).clamp(0.2, 5.0);
            if error <= 1.0 {
                now = next;
                if time >= end {
                    return Ok((now, step));
                }
            }
        }
        Err(if has_force {
            MotionError::Lost(now.time)
        } else {
            MotionError::NoForce(now.time)
        })
    }

    /// One step, and the difference between its two orders.
    fn attempt(&self, now: &Now, length: f64, end: f64) -> (Now, State) {
        let mut rates = [now.rates; 7];
        let mut state = now.state;
        for i in 1..7 {
            state = along(&now.state, &STAGES[i], &rates, length);
            let time = if i < 5 {
                now.time + WHEN[i] * length
            } else {
                end
            };
            rates[i] = self.system.rates(time, &state, &now.angles);
        }
        let next = Now {
            time: end,
            state,
            rates: rates[6],
            angles: std::array::from_fn(|k| {
                let angle = state[k].angle(now.angles[k]);
                if angle.is_finite() {
                    angle
                } else {
                    now.angles[k]
                }
            }),
        };
        (next, along(&State::default(), &DIFFERENCE, &rates, length))
    }

    /// The error of a step, where 1 is the most that is allowed.
    fn error(&self, from: &State, to: &State, difference: &State, care: &Care) -> f64 {
        let duration = self.times[self.times.len() - 1] - self.times[0];
        let small = care.pixels * self.pixel;
        let mut worst: f64 = 0.0;
        for k in 0..2 {
            let far = from[k].place.length().max(to[k].place.length());
            let fast = from[k].velocity.length().max(to[k].velocity.length());
            let place = difference[k].place.length() / (small + care.part * far);
            let speed = difference[k].velocity.length() / (small / duration + care.part * fast);
            // `max` would lose what is not a number.
            if !(place + speed).is_finite() {
                return f64::NAN;
            }
            worst = worst.max(place).max(speed);
        }
        worst
    }
}

fn is_finite(state: &State) -> bool {
    state.iter().all(|body| body.is_finite())
}

/// Where these rates lead, each counted by its weight.
fn along(from: &State, weights: &[f64], rates: &[State], length: f64) -> State {
    std::array::from_fn(|k| {
        let pairs = weights.iter().zip(rates).filter(|(w, _)| **w != 0.0);
        pairs.fold(from[k], |sum, (w, rate)| sum.plus(rate[k], w * length))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The conditions for order 5 that a mistake in one number would break: each stage
    /// is where it says, and powers of time up to the fourth add up exactly.
    #[test]
    fn the_method_has_its_order() {
        for (stage, when) in STAGES.iter().zip(WHEN) {
            assert!((stage.iter().sum::<f64>() - when).abs() < 1e-14, "{when}");
        }
        let end = &STAGES[6];
        for power in 0..5 {
            let sum: f64 = end.iter().zip(WHEN).map(|(w, c)| w * c.powi(power)).sum();
            assert!((sum - 1.0 / f64::from(power + 1)).abs() < 1e-14, "{power}");
        }
        for power in 0..4 {
            let terms = DIFFERENCE.iter().zip(WHEN);
            let sum: f64 = terms.map(|(w, c)| w * c.powi(power)).sum();
            assert!(sum.abs() < 1e-14, "{power}: {sum}");
        }
    }
}
