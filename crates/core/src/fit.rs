//! Fit standard curves to a position against time.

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
    /// Time of the first point. The curve's `t` counts from here.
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

/// Weighted least squares.
pub fn fit(model: Model, data: &[Datum]) -> Result<Fit, FitError> {
    let count = model.parameters().len();
    if data.len() <= count {
        return Err(FitError::TooFewPoints(count + 1));
    }
    // Counting from the first point keeps growing and turning terms well scaled.
    let start = data.iter().map(|d| d.time).fold(f64::INFINITY, f64::min);
    let data: Vec<Datum> = data
        .iter()
        .map(|d| Datum {
            time: d.time - start,
            ..*d
        })
        .collect();
    let guess = first_guess(model, &data).ok_or(FitError::Undetermined)?;
    let best = refine(model, &data, guess);
    let (normal, _, chi2) = normal_equations(model, &data, &best);
    let cov = normal.try_inverse().ok_or(FitError::Undetermined)?;
    // The scatter about the curve sets the noise level, as for derivatives.
    let freedom = data.len() - count;
    let noise = (chi2 / freedom as f64).sqrt() * small_sample_widening(freedom);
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
    let square: f64 = data
        .iter()
        .map(|d| (d.value - model.inner(best.as_slice(), d.time)).powi(2))
        .sum();
    Ok(Fit {
        model,
        start,
        parameters,
        rms: (square / data.len() as f64).sqrt(),
    })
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

/// Best linear mix of the given shapes, and its misfit.
fn linear(data: &[Datum], shapes: &[&dyn Fn(f64) -> f64]) -> Option<(DVector<f64>, f64)> {
    let a = DMatrix::from_fn(data.len(), shapes.len(), |i, j| {
        shapes[j](data[i].time) / data[i].sigma
    });
    let b = DVector::from_fn(data.len(), |i, _| data[i].value / data[i].sigma);
    let c = (a.transpose() * &a)
        .cholesky()?
        .solve(&(a.transpose() * &b));
    let misfit = (&a * &c - b).norm_squared();
    misfit.is_finite().then_some((c, misfit))
}

/// Only the frequency and decay rate are hard to guess, so try many of each and
/// solve for the rest directly.
fn first_guess(model: Model, data: &[Datum]) -> Option<DVector<f64>> {
    let span = data.iter().map(|d| d.time).fold(0.0, f64::max);
    if span <= 0.0 {
        return None;
    }
    let one = |_: f64| 1.0;
    let best = |tries: Vec<Option<(DVector<f64>, f64)>>| {
        tries
            .into_iter()
            .flatten()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    };
    let wave = |rates: &[f64]| {
        // From a third of a turn in the whole clip up to three samples a turn.
        // Half-turn steps are the widest that cannot miss a peak.
        const MOST_TURNS: usize = 300;
        let top = (data.len() / 3).clamp(1, MOST_TURNS);
        let turns = std::iter::once(0.33).chain((1..=2 * top).map(|i| i as f64 / 2.0));
        let tries = turns.flat_map(|n| {
            let w = TAU * n / span;
            rates.iter().map(move |rate| (w, *rate))
        });
        best(
            tries
                .map(|(w, k)| {
                    let sin = move |t: f64| (-k * t).exp() * (w * t).sin();
                    let cos = move |t: f64| (-k * t).exp() * (w * t).cos();
                    let (c, misfit) = linear(data, &[&one, &sin, &cos])?;
                    let p = vec![c[0], c[1].hypot(c[2]), c[2].atan2(c[1]), w, k];
                    Some((DVector::from_vec(p), misfit))
                })
                .collect(),
        )
    };
    match model {
        Model::Line => linear(data, &[&one, &|t| t]).map(|(c, _)| c),
        Model::Parabola => linear(data, &[&one, &|t| t, &|t| t * t / 2.0]).map(|(c, _)| c),
        Model::Sine => wave(&[0.0]).map(|p| p.rows(0, 4).into_owned()),
        Model::DampedSine => wave(&[0.1, 0.5, 1.0, 2.0, 4.0].map(|k| k / span)),
        Model::Exponential => best(
            (-20..=20)
                .filter(|i| *i != 0)
                .map(|i: i32| {
                    let k = f64::from(i.signum()) * 0.1 * 1.3f64.powi(i.abs()) / span;
                    let (c, misfit) = linear(data, &[&one, &move |t| (-k * t).exp()])?;
                    Some((DVector::from_vec(vec![c[0], c[1], k]), misfit))
                })
                .collect(),
        ),
    }
}

fn normal_equations(
    model: Model,
    data: &[Datum],
    p: &DVector<f64>,
) -> (DMatrix<f64>, DVector<f64>, f64) {
    let n = p.len();
    let (mut normal, mut right, mut chi2) = (DMatrix::zeros(n, n), DVector::zeros(n), 0.0);
    for d in data {
        let slope = DVector::from_fn(n, |k, _| {
            let h = 1e-6 * p[k].abs().max(1e-3);
            let (mut up, mut down) = (p.clone(), p.clone());
            up[k] += h;
            down[k] -= h;
            (model.inner(up.as_slice(), d.time) - model.inner(down.as_slice(), d.time))
                / (2.0 * h * d.sigma)
        });
        let miss = (d.value - model.inner(p.as_slice(), d.time)) / d.sigma;
        normal += &slope * slope.transpose();
        right += slope * miss;
        chi2 += miss * miss;
    }
    (normal, right, chi2)
}

/// Levenberg-Marquardt from a good start.
fn refine(model: Model, data: &[Datum], mut p: DVector<f64>) -> DVector<f64> {
    let mut damping = 1e-3;
    let (mut normal, mut right, mut chi2) = normal_equations(model, data, &p);
    for _ in 0..100 {
        let mut damped = normal.clone();
        for k in 0..p.len() {
            damped[(k, k)] *= 1.0 + damping;
        }
        let Some(step) = damped.cholesky().map(|c| c.solve(&right)) else {
            return p;
        };
        let next = &p + &step;
        let (n, r, c) = normal_equations(model, data, &next);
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
        ] {
            let mut rng = Noise::new(5);
            let points = data(n, 1e-4, &mut rng, |t| (TAU * t / period).sin());
            let found = fit(Model::Sine, &points).unwrap();
            assert!((found.parameters[3].value - period).abs() < 0.01 * period);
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
