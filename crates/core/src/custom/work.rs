//! One fit's curve and points, and a limit on the work it may take.
//!
//! Curves and tables may come from files, which must not hang the program. The
//! limit counts steps of the formula and not seconds, so that a fit gives the
//! same answer on a slow computer as on a fast one.

use super::Curve;
use crate::fit::{Datum, take_means_out};
use nalgebra::{DMatrix, DVector};

/// In steps of a formula at one point. A few seconds at most.
const MOST: u64 = 1_000_000_000;

pub struct Job<'a> {
    pub curve: &'a Curve,
    pub data: &'a [Datum],
    /// The same points in runs. Every one but the first may lie a little off the curve.
    runs: Vec<&'a [Datum]>,
    is_wanted: &'a dyn Fn() -> bool,
    most: u64,
    done: u64,
}

impl<'a> Job<'a> {
    pub fn new(curve: &'a Curve, data: &'a [Datum]) -> Self {
        Self::in_runs(curve, data, vec![data], &|| true)
    }

    /// `runs` are the same points as `data`. Gives up once it is no longer wanted.
    pub fn in_runs(
        curve: &'a Curve,
        data: &'a [Datum],
        runs: Vec<&'a [Datum]>,
        is_wanted: &'a dyn Fn() -> bool,
    ) -> Self {
        Self {
            curve,
            data,
            runs,
            is_wanted,
            most: MOST,
            done: 0,
        }
    }

    /// Work to find the curve's value at every point.
    fn of_values(&self) -> u64 {
        self.data.len() as u64 * self.curve.formula.length() as u64
    }

    /// Work to find its slopes, about three times as much, and to solve for the
    /// next step, which goes with the square of the number of parameters.
    fn of_slopes(&self) -> u64 {
        let count = self.curve.parameters.len() as u64;
        3 * self.of_values() + self.data.len() as u64 * count * count
    }

    /// Whether the limit leaves room for a proper search. Most take tens of
    /// steps.
    pub fn is_reasonable(&self) -> bool {
        const STEPS: u64 = 100;
        self.of_values() + self.of_slopes() <= self.most / STEPS
    }

    pub fn may_go_on(&self) -> bool {
        self.done < self.most && (self.is_wanted)()
    }

    /// The part of the work allowed that is done, from 0 to 1.
    pub fn part_done(&self) -> f64 {
        self.done as f64 / self.most as f64
    }

    /// Point minus curve, in units of each point's uncertainty.
    pub fn misses(&mut self, parameters: &DVector<f64>) -> DVector<f64> {
        self.done += self.of_values();
        let curve = |d: &Datum| self.curve.at(parameters.as_slice(), d.time);
        let miss = |d: &Datum| (d.value - curve(d)) / d.sigma;
        let mut misses = DVector::from_iterator(self.data.len(), self.data.iter().map(miss));
        take_means_out(&self.runs, &mut misses);
        misses
    }

    /// Slopes of the curve along each parameter at each point, in the same units.
    pub fn slopes(&mut self, parameters: &DVector<f64>) -> DMatrix<f64> {
        self.done += self.of_slopes();
        let mut slopes = DMatrix::zeros(self.data.len(), parameters.len());
        for (i, d) in self.data.iter().enumerate() {
            let row = self.curve.slopes(parameters.as_slice(), d.time);
            for (k, slope) in row.into_iter().enumerate() {
                slopes[(i, k)] = slope / d.sigma;
            }
        }
        take_means_out(&self.runs, &mut slopes);
        slopes
    }
}

#[cfg(test)]
mod tests {
    use super::super::search::settle_with_care;
    use super::*;
    use crate::expr::MAX_LENGTH;
    use crate::synth::Noise;

    fn wave(n: usize) -> Vec<Datum> {
        let mut rng = Noise::new(13);
        (0..n)
            .map(|i| {
                let time = i as f64 / 30.0;
                Datum {
                    time,
                    value: (3.0 * time).sin() + 0.1 * rng.gaussian(),
                    sigma: 0.1,
                }
            })
            .collect()
    }

    fn slowest() -> Curve {
        let mut text = String::from("a*t");
        for i in (0..12).cycle() {
            let next = format!("+sin(p{}*t)", i % 11);
            if text.len() + next.len() > MAX_LENGTH {
                break;
            }
            text += &next;
        }
        Curve::parse(&text, "t").unwrap()
    }

    #[test]
    fn the_slowest_formula_still_ends() {
        let (curve, data) = (slowest(), wave(1800));
        for most in [MOST, MOST / 20] {
            let mut job = Job::new(&curve, &data);
            assert!(job.is_reasonable());
            job.most = most;
            let start = DVector::from_element(12, 1.0);
            let settled = settle_with_care(&mut job, &start).is_ok();
            println!("PASSMARK slowest fit: {} steps, {settled}", job.done);
            // The step under way at the limit is finished, and its answer checked.
            let step = job.of_values() + job.of_slopes();
            assert!(job.done <= most + 3 * step, "{} of {most}", job.done);
            // The lower limit is far too low for this, so it must be what stops it.
            assert!(most == MOST || (job.done >= most && !settled));
        }
    }

    #[test]
    fn an_ordinary_fit_is_nowhere_near_the_limit() {
        let curve = Curve::parse("c + A*exp(-k*t)*sin(w*t + p)", "t").unwrap();
        let data = wave(1800);
        let mut job = Job::new(&curve, &data);
        let start = DVector::from_vec(vec![0.1, 0.9, 0.1, 3.02, 0.1]);
        assert!(settle_with_care(&mut job, &start).is_ok());
        println!("PASSMARK damped sine: {} steps", job.done);
        assert!(job.done < MOST / 50, "{}", job.done);
    }
}
