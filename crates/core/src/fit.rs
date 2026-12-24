//! Fit standard curves to a position against time.

mod guess;
mod origin;

use crate::geom::{Measured, small_sample_widening};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model {
    Line,
    Parabola,
    Sine,
    DampedSine,
    Exponential,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Datum {
    pub time: f64,
    pub value: f64,
    pub sigma: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fit {
    pub model: Model,
    /// Where the curve's `t` counts from: the first point, unless asked otherwise.
    pub start: f64,
    /// In the order of [`Model::parameters`]. Uncertainties include the scatter
    /// of the points about the curve.
    pub parameters: Vec<Measured>,
    /// Typical distance of a point from the curve.
    pub rms: f64,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum FitError {
    #[error("This curve needs at least {0} points.")]
    TooFewPoints(usize),
    #[error("The points do not pin this curve down. Try a simpler one or more points.")]
    Undetermined,
}

impl Model {
    pub const ALL: [Self; 5] = [
        Self::Line,
        Self::Parabola,
        Self::Sine,
        Self::DampedSine,
        Self::Exponential,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Parabola => "Parabola",
            Self::Sine => "Sine",
            Self::DampedSine => "Damped sine",
            Self::Exponential => "Exponential",
        }
    }

    pub fn equation(self) -> &'static str {
        match self {
            Self::Line => "x0 + v t",
            Self::Parabola => "x0 + v0 t + a t^2 / 2",
            Self::Sine => "c + A sin(2 pi t / T + p)",
            Self::DampedSine => "c + A exp(-t / tau) sin(2 pi t / T + p)",
            Self::Exponential => "c + A exp(-k t)",
        }
    }

    /// Name and power of length and time in each parameter's unit.
    pub fn parameters(self) -> &'static [(&'static str, i32, i32)] {
        match self {
            Self::Line => &[("x0", 1, 0), ("v", 1, -1)],
            Self::Parabola => &[("x0", 1, 0), ("v0", 1, -1), ("a", 1, -2)],
            Self::Sine => &[("c", 1, 0), ("A", 1, 0), ("p", 0, 0), ("T", 0, 1)],
            Self::DampedSine => &[
                ("c", 1, 0),
                ("A", 1, 0),
                ("p", 0, 0),
                ("T", 0, 1),
                ("tau", 0, 1),
            ],
            Self::Exponential => &[("c", 1, 0), ("A", 1, 0), ("k", 0, -1)],
        }
    }

    /// Value of the curve for the parameters used inside the solver, which
    /// replace the period by angular frequency and the decay time by its rate.
    fn inner(self, p: &[f64], t: f64) -> f64 {
        match self {
            Self::Line => p[0] + p[1] * t,
            Self::Parabola => p[0] + p[1] * t + p[2] * t * t / 2.0,
            Self::Sine => p[0] + p[1] * (p[3] * t + p[2]).sin(),
            Self::DampedSine => p[0] + p[1] * (-p[4] * t).exp() * (p[3] * t + p[2]).sin(),
            Self::Exponential => p[0] + p[1] * (-p[2] * t).exp(),
        }
    }
}

impl Fit {
    pub fn at(&self, time: f64) -> f64 {
        let mut p: Vec<f64> = self.parameters.iter().map(|m| m.value).collect();
        if matches!(self.model, Model::Sine | Model::DampedSine) {
            p[3] = TAU / p[3];
        }
        if self.model == Model::DampedSine {
            p[4] = 1.0 / p[4];
        }
        self.model.inner(&p, time - self.start)
    }
}

/// Weighted least squares. The points may be in any order.
pub fn fit(model: Model, data: &[Datum]) -> Result<Fit, FitError> {
    fit_runs(model, &[data], earliest(&[data]))
}

/// As [`fit`], for points that come in runs, each followed from a click of its own.
/// The points of a run share the error of its click, so every run but the first may
/// lie a little off the curve, by an amount found along with it. The curve's `t`
/// counts from `start`.
pub fn fit_runs<R: AsRef<[Datum]>>(model: Model, runs: &[R], start: f64) -> Result<Fit, FitError> {
    let count = model.parameters().len();
    // Counting from the first point keeps growing and turning terms well scaled.
    let first = earliest(runs);
    let runs = from_first(runs, first);
    let points: usize = runs.iter().map(Vec::len).sum();
    let unknown = count + runs.len().saturating_sub(1);
    if points <= unknown {
        return Err(FitError::TooFewPoints(unknown + 1));
    }
    let best = solve(model, &runs)?;
    let (normal, _, chi2) = normal_equations(model, &runs, &best);
    let cov = normal.try_inverse().ok_or(FitError::Undetermined)?;
    // The scatter about the curve sets the noise level, as for derivatives.
    let freedom = points - unknown;
    let noise = (chi2 / freedom as f64).sqrt() * small_sample_widening(freedom);
    let square: f64 = runs
        .iter()
        .enumerate()
        .flat_map(|(k, run)| misses(model, run, &best, k > 0))
        .map(|miss| miss * miss)
        .sum();
    let (best, cov) = origin::moved(model, &best, &cov, first - start);
    let sigma = |k: usize| cov[(k, k)].max(0.0).sqrt() * noise;
    let mut parameters: Vec<Measured> = (0..count)
        .map(|k| Measured::new(best[k], sigma(k)))
        .collect();
    if parameters
        .iter()
        .any(|p| !p.value.is_finite() || !p.sigma.is_finite())
    {
        return Err(FitError::Undetermined);
    }
    tidy(model, &mut parameters);
    Ok(Fit {
        model,
        start,
        parameters,
        rms: (square / points as f64).sqrt(),
    })
}

fn earliest<R: AsRef<[Datum]>>(runs: &[R]) -> f64 {
    let times = runs.iter().flat_map(|run| run.as_ref()).map(|d| d.time);
    times.fold(f64::INFINITY, f64::min)
}

/// Runs in order of time, counted from the first point of all. A later run of one point is
/// left out: its own offset takes it to any curve, so it says nothing.
fn from_first<R: AsRef<[Datum]>>(runs: &[R], first: f64) -> Vec<Vec<Datum>> {
    let shifted = |d: &Datum| Datum {
        time: d.time - first,
        ..*d
    };
    runs.iter()
        .enumerate()
        .filter(|(k, run)| *k == 0 || run.as_ref().len() > 1)
        .map(|(_, run)| {
            let mut run: Vec<Datum> = run.as_ref().iter().map(shifted).collect();
            run.sort_by(|a, b| a.time.total_cmp(&b.time));
            run
        })
        .collect()
}

/// The best curve. Steps between runs can hide the shape from the first guess, so
/// with several runs try a guess from the first alone as well.
fn solve(model: Model, runs: &[Vec<Datum>]) -> Result<DVector<f64>, FitError> {
    // Guessing a period needs the points in order of time.
    let mut all = runs.concat();
    all.sort_by(|a, b| a.time.total_cmp(&b.time));
    let enough = runs[0].len() > model.parameters().len();
    let alone = (runs.len() > 1 && enough).then(|| runs[0].as_slice());
    [Some(all.as_slice()), alone]
        .into_iter()
        .flatten()
        .filter_map(|data| guess::start(model, data))
        .map(|guess| {
            let best = refine(model, runs, guess);
            let chi2 = normal_equations(model, runs, &best).2;
            (best, chi2)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(best, _)| best)
        .ok_or(FitError::Undetermined)
}

/// How far each point of a run lies from the curve, less the run's own offset if it
/// may have one.
fn misses(model: Model, run: &[Datum], p: &DVector<f64>, free: bool) -> Vec<f64> {
    let miss = |d: &Datum| d.value - model.inner(p.as_slice(), d.time);
    let weight = |d: &Datum| d.sigma.powi(-2);
    let total: f64 = run.iter().map(weight).sum();
    let offset = if free {
        run.iter().map(|d| miss(d) * weight(d)).sum::<f64>() / total
    } else {
        0.0
    };
    run.iter().map(|d| miss(d) - offset).collect()
}

/// Turn rates into periods, and keep amplitude positive and phase in one turn.
fn tidy(model: Model, p: &mut [Measured]) {
    let invert = |m: Measured, top: f64| {
        Measured::new(top / m.value, (top * m.sigma / (m.value * m.value)).abs())
    };
    if matches!(model, Model::Sine | Model::DampedSine) {
        if p[1].value < 0.0 {
            p[1].value = -p[1].value;
            p[2].value += TAU / 2.0;
        }
        p[2].value = p[2].value.rem_euclid(TAU);
        p[3] = invert(p[3], TAU);
    }
    if model == Model::DampedSine {
        p[4] = invert(p[4], 1.0);
    }
}

fn normal_equations(
    model: Model,
    runs: &[Vec<Datum>],
    p: &DVector<f64>,
) -> (DMatrix<f64>, DVector<f64>, f64) {
    let n = p.len();
    let (mut normal, mut right, mut chi2) = (DMatrix::zeros(n, n), DVector::zeros(n), 0.0);
    for (k, run) in runs.iter().enumerate() {
        // Sums that take the run's own offset out again. This gives the same answer
        // as solving for it, without a row for each of what may be many runs.
        let (mut slopes, mut missed, mut weight) = (DVector::zeros(n), 0.0, 0.0);
        for d in run {
            let slope = slope(model, p, d);
            let miss = (d.value - model.inner(p.as_slice(), d.time)) / d.sigma;
            normal += &slope * slope.transpose();
            right += &slope * miss;
            chi2 += miss * miss;
            if k > 0 {
                slopes += slope / d.sigma;
                missed += miss / d.sigma;
                weight += d.sigma.powi(-2);
            }
        }
        if weight > 0.0 {
            normal -= &slopes * slopes.transpose() / weight;
            right -= slopes * (missed / weight);
            chi2 -= missed * missed / weight;
        }
    }
    // Rounding can take a perfect fit just below nothing.
    (normal, right, chi2.max(0.0))
}

/// How the curve at one point changes with each parameter, over the point's error.
fn slope(model: Model, p: &DVector<f64>, d: &Datum) -> DVector<f64> {
    DVector::from_fn(p.len(), |k, _| {
        let h = 1e-6 * p[k].abs().max(1e-3);
        let (mut up, mut down) = (p.clone(), p.clone());
        up[k] += h;
        down[k] -= h;
        (model.inner(up.as_slice(), d.time) - model.inner(down.as_slice(), d.time))
            / (2.0 * h * d.sigma)
    })
}

/// Levenberg-Marquardt from a good start.
fn refine(model: Model, runs: &[Vec<Datum>], mut p: DVector<f64>) -> DVector<f64> {
    let mut damping = 1e-3;
    let (mut normal, mut right, mut chi2) = normal_equations(model, runs, &p);
    for _ in 0..100 {
        let mut damped = normal.clone();
        for k in 0..p.len() {
            damped[(k, k)] *= 1.0 + damping;
        }
        let Some(step) = damped.cholesky().map(|c| c.solve(&right)) else {
            return p;
        };
        let next = &p + &step;
        let (n, r, c) = normal_equations(model, runs, &next);
        if c.is_finite() && c <= chi2 {
            let done = chi2 - c <= 1e-12 * chi2;
            (p, normal, right, chi2) = (next, n, r, c);
            damping /= 10.0;
            if done {
                break;
            }
        } else {
            damping *= 10.0;
            if damping > 1e12 {
                break;
            }
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    fn data(n: usize, sigma: f64, rng: &mut Noise, f: impl Fn(f64) -> f64) -> Vec<Datum> {
        (0..n)
            .map(|i| {
                let time = (i as f64 + 0.3 * rng.uniform()) / 30.0;
                Datum {
                    time,
                    value: f(time) + sigma * rng.gaussian(),
                    sigma,
                }
            })
            .collect()
    }

    fn check(model: Model, truth: &[f64], n: usize) {
        // Late in a long video, where times are large.
        const LATE: f64 = 600.0;
        const RUNS: u32 = 400;
        let mut rng = Noise::new(3);
        let mut inside = vec![0u32; truth.len()];
        for _ in 0..RUNS {
            let mut p = truth.to_vec();
            if matches!(model, Model::Sine | Model::DampedSine) {
                p[3] = TAU / p[3];
            }
            if model == Model::DampedSine {
                p[4] = 1.0 / p[4];
            }
            let mut points = data(n, 0.0, &mut rng, |_| 0.0);
            let first = points[0].time;
            for d in &mut points {
                let t = d.time - first;
                d.time = LATE + t;
                d.value = model.inner(&p, t) + 0.002 * rng.gaussian();
                d.sigma = 0.002;
            }
            let found = fit(model, &points).unwrap();
            assert!(found.rms < 0.004, "{model:?} rms {}", found.rms);
            assert!((found.at(LATE + 0.5) - model.inner(&p, 0.5)).abs() < 0.004);
            for (k, (m, t)) in found.parameters.iter().zip(truth).enumerate() {
                inside[k] += u32::from((m.value - t).abs() < 1.96 * m.sigma);
            }
        }
        for (count, (name, ..)) in inside.iter().zip(model.parameters()) {
            let coverage = f64::from(*count) / f64::from(RUNS);
            println!(
                "PASSMARK coverage of {model:?} {name}: {:.1} %",
                100.0 * coverage
            );
            assert!(
                (0.90..=0.98).contains(&coverage),
                "{model:?} {name} {coverage}"
            );
        }
    }

    #[test]
    fn every_model_finds_its_parameters_with_honest_uncertainties() {
        check(Model::Line, &[0.2, 1.5], 30);
        check(Model::Parabola, &[0.2, 4.0, -9.81], 30);
        check(Model::Sine, &[0.1, 0.3, 1.0, 1.4], 90);
        check(Model::DampedSine, &[0.1, 0.3, 1.0, 0.8, 2.5], 120);
        check(Model::Exponential, &[1.0, -0.8, 2.0], 60);
    }

    #[test]
    fn half_a_swing_and_many_swings_are_both_found() {
        for (period, n) in [
            (2.5, 45),
            (0.25, 150),
            (0.8, 1800),
            (0.97, 1800),
            (0.51, 1800),
            // Many turns, each seen about five times.
            (0.16, 3600),
        ] {
            let mut rng = Noise::new(5);
            let points = data(n, 1e-4, &mut rng, |t| (TAU * t / period).sin());
            let found = fit(Model::Sine, &points).unwrap();
            assert!((found.parameters[3].value - period).abs() < 0.01 * period);
        }
    }

    #[test]
    fn a_long_gap_does_not_hide_the_period() {
        let mut rng = Noise::new(8);
        for (missing, period) in [(120, 0.987), (120, 0.71), (260, 1.13), (260, 0.64)] {
            let mut points = data(80 + missing, 1e-3, &mut rng, |t| (TAU * t / period).sin());
            points.drain(40..40 + missing);
            let found = fit(Model::Sine, &points).unwrap().parameters[3];
            assert!(
                (found.value - period).abs() < 0.001 * period,
                "{found:?} for {period}"
            );
        }
    }

    #[test]
    fn hopeless_data_is_refused() {
        let d = |time| Datum {
            time,
            value: 1.0,
            sigma: 1.0,
        };
        assert_eq!(
            fit(Model::Parabola, &[d(0.0); 3]),
            Err(FitError::TooFewPoints(4))
        );
        assert_eq!(fit(Model::Line, &[d(1.0); 5]), Err(FitError::Undetermined));
    }
}
