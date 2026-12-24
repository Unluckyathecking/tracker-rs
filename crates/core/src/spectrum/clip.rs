//! The points of one clip, and the sines that can be fitted to them.
//!
//! Time runs from -1 to 1 over the clip. A frequency is held as its `turn`: the
//! angle in radians it goes through in half the clip.

use super::frames::{frame_spacing, median};
use super::solve::{Solved, solve};
use super::{MIN_POINTS, SpectrumError};
use crate::fit::Datum;
use nalgebra::{DMatrix, DVector};
use std::f64::consts::PI;

/// One whole cycle over the clip.
pub(super) const CYCLE: f64 = PI;
/// Ten steps for each extra cycle in the clip, so no peak falls between them.
pub(super) const STEP: f64 = CYCLE / 10.0;
/// Trying more frequencies than this takes too long.
const MOST_TRIED: usize = 100_000;

pub(super) struct Clip {
    pub start: f64,
    /// Seconds.
    pub length: f64,
    /// Turn of one cycle for each frame.
    pub frame_turn: f64,
    /// Whether frame times wander enough to tell a fast sine from its slow copy.
    pub uneven: bool,
    pub skipped: usize,
    /// First and last turn to try.
    pub range: (f64, f64),
    /// The clip is too long to try every frequency up to half the frame rate.
    pub cut_short: bool,
    times: Vec<f64>,
    weights: Vec<f64>,
    values: DVector<f64>,
    /// A misfit this small is only rounding.
    rounding: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Wave {
    pub turn: f64,
    /// Rate of dying away over half the clip, for a wave that does.
    pub fade: Option<f64>,
}

/// A polynomial background with waves on top.
#[derive(Clone, Debug)]
pub(super) struct Model {
    pub degree: usize,
    pub waves: Vec<Wave>,
}

pub(super) struct Fitted {
    pub model: Model,
    pub solved: Solved,
    /// Points to spare.
    pub freedom: usize,
}

/// The best sine of one frequency.
#[derive(Clone, Copy, Debug)]
pub(super) struct Level {
    pub turn: f64,
    /// How much it lowers the misfit.
    pub gain: f64,
    pub amplitude: f64,
}

impl Model {
    fn shape(&self) -> Vec<f64> {
        self.waves
            .iter()
            .flat_map(|w| std::iter::once(w.turn).chain(w.fade))
            .collect()
    }

    fn with_shape(&self, shape: &[f64]) -> Self {
        let mut numbers = shape.iter().copied();
        let mut next = |old: f64| numbers.next().unwrap_or(old);
        let waves = self.waves.iter().map(|w| Wave {
            turn: next(w.turn),
            fade: w.fade.map(&mut next),
        });
        Self {
            waves: waves.collect(),
            ..*self
        }
    }

    /// Place of a wave's cosine among the amounts, and of its turn after them.
    pub fn places(&self, wave: usize) -> (usize, usize) {
        let before = self.waves[..wave].iter();
        let numbers: usize = before.map(|w| 1 + usize::from(w.fade.is_some())).sum();
        let amounts = self.degree + 1 + 2 * self.waves.len();
        (self.degree + 1 + 2 * wave, amounts + numbers)
    }
}

impl Fitted {
    /// Scatter squared, in units of the stated uncertainties.
    pub fn scatter(&self) -> f64 {
        self.solved.chi2 / self.freedom as f64
    }
}

impl Clip {
    pub fn new(data: &[Datum]) -> Result<Self, SpectrumError> {
        let sound = |d: &&Datum| (d.time + d.value + d.sigma).is_finite();
        let mut points: Vec<Datum> = data.iter().filter(sound).copied().collect();
        if points.len() < MIN_POINTS {
            return Err(SpectrumError::TooFewPoints);
        }
        points.sort_by(|a, b| a.time.total_cmp(&b.time));
        let start = points[0].time;
        let length = points[points.len() - 1].time - start;
        if length <= 0.0 {
            return Err(SpectrumError::NoTime);
        }
        let seconds: Vec<f64> = points.iter().map(|d| d.time - start).collect();
        let (spacing, wander) = frame_spacing(&seconds);
        let frame_turn = CYCLE * length / spacing;
        // Half a cycle short of the limit, where a sine and cosine still differ.
        let most = CYCLE + STEP * MOST_TRIED as f64;
        let half = frame_turn / 2.0 - CYCLE / 2.0;
        let last = half.clamp(CYCLE, most);
        let weights = weights(&points);
        let mean = points.iter().map(|d| d.value).sum::<f64>() / points.len() as f64;
        let values = points
            .iter()
            .zip(&weights)
            .map(|(d, w)| (d.value - mean) * w);
        let values = DVector::from_iterator(points.len(), values);
        let digits = points
            .iter()
            .zip(&weights)
            .map(|(d, w)| (1e-14 * d.value * w).powi(2))
            .sum::<f64>();
        Ok(Self {
            start,
            length,
            frame_turn,
            // Files round times, often to 1 ms. That is not real unevenness, and
            // taking it for such would favour the slow copy.
            uneven: wander > (spacing / 10.0).max(1e-3),
            skipped: data.len() - points.len(),
            range: (CYCLE, last),
            cut_short: half > most,
            times: seconds.iter().map(|t| 2.0 * t / length - 1.0).collect(),
            weights,
            rounding: 1e-18 * values.norm_squared() + digits,
            values,
        })
    }

    pub fn hertz(&self, turn: f64) -> f64 {
        turn / (CYCLE * self.length)
    }

    fn columns(&self, model: &Model) -> DMatrix<f64> {
        let first = model.degree + 1;
        let count = first + 2 * model.waves.len();
        DMatrix::from_fn(self.times.len(), count, |i, k| {
            let (t, w) = (self.times[i], self.weights[i]);
            if k < first {
                return w * t.powi(k as i32);
            }
            let wave = model.waves[(k - first) / 2];
            let size = w * wave.fade.map_or(1.0, |fade| (-fade * t).exp());
            if (k - first).is_multiple_of(2) {
                size * (wave.turn * t).cos()
            } else {
                size * (wave.turn * t).sin()
            }
        })
    }

    /// Refine every frequency together. `None` if too few points are left over.
    pub fn fit(&self, model: &Model) -> Option<Fitted> {
        const LEAST_SPARE: usize = 3;
        let shape = model.shape();
        let used = model.degree + 1 + 2 * model.waves.len() + shape.len();
        let freedom = self.times.len().checked_sub(used)?;
        if freedom < LEAST_SPARE {
            return None;
        }
        let shapes = |shape: &[f64]| self.columns(&model.with_shape(shape));
        let solved = solve(&self.values, shapes, shape)?;
        Some(Fitted {
            model: model.with_shape(&solved.shape),
            solved,
            freedom,
        })
    }

    /// What one wave of a fit adds to each point, over its uncertainty.
    pub fn part(&self, fitted: &Fitted, wave: usize) -> DVector<f64> {
        let (place, _) = fitted.model.places(wave);
        let columns = self.columns(&fitted.model);
        let amounts = &fitted.solved.amounts;
        columns.column(place) * amounts[place] + columns.column(place + 1) * amounts[place + 1]
    }

    /// Whether the change from one fit to a fuller one is more than luck. A new
    /// wave needs odds of a hundred to one, allowing for every frequency tried
    /// (Baluev 2008). A drift or a fade needs a thousand to one, because one
    /// that is not there spoils the frequencies beside it in a short clip.
    pub fn is_real(&self, before: &Fitted, after: &Fitted) -> bool {
        if before.solved.chi2 <= self.rounding {
            return false;
        }
        let ratio = (after.solved.chi2 / before.solved.chi2).min(1.0);
        let n = after.freedom as f64;
        let once = ratio.powf(n / 2.0);
        let new_wave = after.model.waves.len() > before.model.waves.len();
        let tried = if new_wave {
            let width = (self.range.1 - self.range.0) * (self.spread() / PI).sqrt();
            width * ratio.powf((n - 1.0) / 2.0) * (n * (1.0 - ratio) / 2.0).sqrt()
        } else {
            0.0
        };
        let luck = if new_wave { 0.01 } else { 0.001 };
        1.0 - (1.0 - once) * (-tried).exp() < luck
    }

    /// Weighted variance of the times.
    fn spread(&self) -> f64 {
        let mean = |f: &dyn Fn(f64) -> f64| {
            let pairs = self.times.iter().zip(&self.weights);
            let total: f64 = self.weights.iter().map(|w| w * w).sum();
            pairs.map(|(t, w)| f(*t) * w * w).sum::<f64>() / total
        };
        mean(&|t| t * t) - mean(&|t| t).powi(2)
    }

    /// The best sine at each frequency in range, with a background fitted beside
    /// it (Zechmeister and Kuerster 2009).
    pub fn scan(&self, left: &DVector<f64>, degree: usize) -> Vec<Level> {
        let (first, last) = self.range;
        let count = 1 + ((last - first) / STEP) as usize;
        self.scan_from(left, degree, first, count)
    }

    /// The best sine within one cycle of `turn`.
    pub fn near(&self, left: &DVector<f64>, degree: usize, turn: f64) -> Option<Level> {
        self.scan_from(left, degree, turn - 10.0 * STEP, 21)
            .into_iter()
            .filter(|level| level.turn >= CYCLE)
            .max_by(|a, b| a.gain.total_cmp(&b.gain))
    }

    fn scan_from(
        &self,
        left: &DVector<f64>,
        degree: usize,
        first: f64,
        count: usize,
    ) -> Vec<Level> {
        let background = Model {
            degree,
            waves: Vec::new(),
        };
        let background = self.columns(&background).qr().q();
        let left = left - &background * background.tr_mul(left);
        // Turning each point on by a fixed angle is far quicker than a new sine.
        let mut waves: Vec<Turning> = self
            .times
            .iter()
            .zip(&self.weights)
            .map(|(t, w)| Turning::new(first * t, STEP * t, *w))
            .collect();
        (0..count)
            .map(|k| {
                let turn = first + k as f64 * STEP;
                let level = best_sine(turn, &waves, &left, &background);
                waves.iter_mut().for_each(Turning::step);
                level
            })
            .collect()
    }

    /// Frequencies that look the same as this one at an even frame rate.
    pub fn copies(&self, turn: f64) -> Vec<f64> {
        let frame = self.frame_turn;
        let slow = (turn - (turn / frame).round() * frame).abs();
        [slow, frame - slow, frame + slow]
            .into_iter()
            .filter(|copy| (copy - turn).abs() > CYCLE && *copy >= CYCLE)
            .collect()
    }
}

/// A cosine and sine at one point, moving up through the frequencies.
struct Turning {
    cos: f64,
    sin: f64,
    step_cos: f64,
    step_sin: f64,
}

impl Turning {
    fn new(angle: f64, step: f64, weight: f64) -> Self {
        Self {
            cos: weight * angle.cos(),
            sin: weight * angle.sin(),
            step_cos: step.cos(),
            step_sin: step.sin(),
        }
    }

    fn step(&mut self) {
        (self.cos, self.sin) = (
            self.cos * self.step_cos - self.sin * self.step_sin,
            self.sin * self.step_cos + self.cos * self.step_sin,
        );
    }
}

fn best_sine(
    turn: f64,
    waves: &[Turning],
    left: &DVector<f64>,
    background: &DMatrix<f64>,
) -> Level {
    let (mut cc, mut cs, mut ss, mut cl, mut sl) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (w, l) in waves.iter().zip(left.iter()) {
        cc += w.cos * w.cos;
        cs += w.cos * w.sin;
        ss += w.sin * w.sin;
        cl += w.cos * l;
        sl += w.sin * l;
    }
    // Take out the part of each that the background could copy.
    for column in background.column_iter() {
        let (mut c, mut s) = (0.0, 0.0);
        for (w, b) in waves.iter().zip(column.iter()) {
            c += w.cos * b;
            s += w.sin * b;
        }
        cc -= c * c;
        cs -= c * s;
        ss -= s * s;
    }
    let area = cc * ss - cs * cs;
    if area <= 1e-9 * cc * ss {
        return Level {
            turn,
            gain: 0.0,
            amplitude: 0.0,
        };
    }
    let (a, b) = ((cl * ss - sl * cs) / area, (sl * cc - cl * cs) / area);
    Level {
        turn,
        gain: a * cl + b * sl,
        amplitude: a.hypot(b),
    }
}

/// One over each uncertainty, or equal weights if none are stated.
fn weights(points: &[Datum]) -> Vec<f64> {
    let typical = median(points.iter().map(|d| d.sigma).collect());
    points
        .iter()
        .map(|d| {
            if typical > 0.0 {
                // One point claiming perfection must not outweigh the rest.
                1.0 / d.sigma.max(typical / 100.0)
            } else {
                1.0
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_fold_about_the_frame_rate() {
        let data: Vec<Datum> = (0..=300)
            .map(|i| Datum {
                time: f64::from(i) / 30.0,
                value: f64::from(i % 7),
                sigma: 0.0,
            })
            .collect();
        let clip = Clip::new(&data).unwrap();
        let hertz = |f: f64| -> Vec<f64> {
            let turn = CYCLE * f * clip.length;
            clip.copies(turn).iter().map(|c| clip.hertz(*c)).collect()
        };
        for (f, others) in [
            (8.0, [22.0, 38.0]),
            (22.0, [8.0, 38.0]),
            (38.0, [8.0, 22.0]),
        ] {
            let found = hertz(f);
            assert_eq!(found.len(), 2);
            assert!(found.iter().zip(others).all(|(a, b)| (a - b).abs() < 1e-9));
        }
        assert!(!clip.uneven);
    }
}
