//! Works out a motion from its accelerations, in steps as small as they need to be.
//!
//! The steps are those of Dormand and Prince (1980), of the fifth order, with their
//! estimate of the error of each. All of it is done twice. The second time the error
//! allowed is 32 times smaller and the steps are at most half as long, so the first time
//! is out by about as much as the two differ, and the second time by far less.

use super::{Case, Law, MOST_WORK, Model, Moment, Motion, Stopped, is_sane};
use crate::geom::Point;

/// Place and velocity.
type State = [f64; 4];

/// Places in the row of a step, and the time of each as a part of it.
const TIMES: [f64; 7] = [0.0, 1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
const ROWS: [&[f64]; 7] = [
    &[],
    &[1.0 / 5.0],
    &[3.0 / 40.0, 9.0 / 40.0],
    &[44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0],
    &[
        19372.0 / 6561.0,
        -25360.0 / 2187.0,
        64448.0 / 6561.0,
        -212.0 / 729.0,
    ],
    &[
        9017.0 / 3168.0,
        -355.0 / 33.0,
        46732.0 / 5247.0,
        49.0 / 176.0,
        -5103.0 / 18656.0,
    ],
    // The step itself.
    &[
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
    ],
];
/// The step less one of the fourth order.
const ERROR: [f64; 7] = [
    71.0 / 57600.0,
    0.0,
    -71.0 / 16695.0,
    71.0 / 1920.0,
    -17253.0 / 339200.0,
    22.0 / 525.0,
    -1.0 / 40.0,
];

/// A part of its own size that no number can be known better than, after many steps.
const ROUNDING: f64 = 1e-12;

struct Walk<'a> {
    model: &'a Model,
    /// The names of the model, of which the first six change.
    values: Vec<f64>,
    /// What turns the value of a formula into an acceleration.
    per: f64,
    /// Seconds from the start to the last moment.
    span: f64,
    work: usize,
}

pub fn run(model: &Model, case: &Case, times: &[f64]) -> Motion {
    let rough = Walk::new(model, case, times).go(case, times, case.precision, 1);
    let fine = Walk::new(model, case, times).go(case, times, case.precision / 32.0, 2);
    let pairs = rough.moments.iter().zip(&fine.moments);
    let error = pairs.map(|(a, b)| a.place.distance(b.place));
    Motion {
        error: Some(error.fold(0.0, f64::max)),
        work: rough.work + fine.work,
        ..fine
    }
}

impl<'a> Walk<'a> {
    fn new(model: &'a Model, case: &Case, times: &[f64]) -> Self {
        let per = match model.law {
            Law::Force => {
                let mass = Some(case.numbers[0]).filter(|mass| *mass > 0.0);
                1.0 / (mass.unwrap_or(f64::NAN) * case.metres)
            }
            _ => 1.0,
        };
        Self {
            model,
            values: model.fixed(case),
            per,
            span: times.last().map_or(0.0, |last| last - case.start.time),
            work: 0,
        }
    }

    /// Stop at each of the times. `parts` is the fewest steps from one to the next.
    fn go(mut self, case: &Case, times: &[f64], precision: f64, parts: usize) -> Motion {
        let start = case.start;
        let mut state = [
            start.place.x,
            start.place.y,
            start.velocity.x,
            start.velocity.y,
        ];
        let mut now = start.time;
        // The step that would do if there were no moment to stop at.
        let mut suits = self.span / 100.0;
        let mut moments = Vec::with_capacity(times.len());
        for &time in times {
            let longest = (time - now) / parts as f64;
            while now < time {
                let left = time - now;
                // Or a crumb would be left over from rounding.
                let is_last = left <= suits.min(longest) * (1.0 + 1e-9);
                let step = if is_last {
                    left
                } else {
                    suits.min(longest).min(left)
                };
                if self.work > MOST_WORK / 2 {
                    return self.stopped(moments, Stopped::TooQuick(now));
                }
                let least = (1e-12 * self.span).max(4.0 * f64::EPSILON * now.abs());
                let tried = self.step(now, state, step, precision);
                match tried {
                    Some((next, error)) if error <= 1.0 => {
                        state = next;
                        now = if is_last { time } else { now + step };
                        let grown = step * (0.9 * error.max(1e-10).powf(-0.2)).min(5.0);
                        // A short step to a moment says nothing against longer ones.
                        suits = if step < suits {
                            suits.max(grown)
                        } else {
                            grown
                        };
                    }
                    _ if step <= least => {
                        let why = match tried {
                            None => Stopped::NoValue(now),
                            Some(_) => Stopped::TooQuick(now),
                        };
                        return self.stopped(moments, why);
                    }
                    Some((_, error)) => {
                        suits = step * (0.9 * error.powf(-0.2)).clamp(0.1, 0.9);
                    }
                    None => suits = 0.25 * step,
                }
            }
            let place = Point::new(state[0], state[1]);
            let Some(slope) = self.slope(now, state).filter(|_| is_sane(place)) else {
                return self.stopped(moments, Stopped::NoValue(now));
            };
            moments.push(Moment {
                time,
                place,
                velocity: Some(Point::new(state[2], state[3])),
                acceleration: Some(Point::new(slope[2], slope[3])),
            });
        }
        Motion {
            moments,
            error: None,
            stopped: None,
            work: self.work,
        }
    }

    fn stopped(&self, moments: Vec<Moment>, why: Stopped) -> Motion {
        Motion {
            moments,
            error: None,
            stopped: Some(why),
            work: self.work,
        }
    }

    fn slope(&mut self, time: f64, [x, y, vx, vy]: State) -> Option<State> {
        self.values[..6].copy_from_slice(&[time, x, y, vx, vy, vx.hypot(vy)]);
        self.work += self.model.length();
        let [ax, ay] = [0, 1].map(|k| self.model.formulas[k].eval(&self.values) * self.per);
        let is_there = ax.is_finite() && ay.is_finite();
        is_there.then_some([vx, vy, ax, ay])
    }

    /// Where it is after a step, and its error over the one allowed. Nothing if the
    /// formulas have no value on the way.
    fn step(&mut self, time: f64, from: State, step: f64, precision: f64) -> Option<(State, f64)> {
        let mut slopes = [[0.0; 4]; 7];
        let mut state = from;
        for (k, row) in ROWS.iter().enumerate() {
            for (i, now) in state.iter_mut().enumerate() {
                let sum: f64 = row.iter().zip(&slopes).map(|(part, s)| part * s[i]).sum();
                *now = from[i] + step * sum;
            }
            slopes[k] = self.slope(time + TIMES[k] * step, state)?;
        }
        let error = |i: usize| {
            let sum: f64 = ERROR.iter().zip(&slopes).map(|(part, s)| part * s[i]).sum();
            // What an error of the speed grows to by the end counts as one of the place.
            let by = if i < 2 { 1.0 } else { self.span };
            let size = from[i].abs().max(state[i].abs());
            step * sum.abs() * by / (precision + ROUNDING * size * by + f64::MIN_POSITIVE)
        };
        let error = (0..4).map(error).fold(0.0, f64::max);
        // Not a number where sizes are too large to count with.
        (error.is_finite()).then_some((state, error))
    }
}
