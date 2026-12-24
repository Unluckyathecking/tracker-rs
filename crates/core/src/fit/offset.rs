//! How far each run lies from the curve.

use super::equations::slope;
use super::related::Scatter;
use super::{Datum, Model};
use crate::geom::Measured;
use nalgebra::{DMatrix, DVector};

/// How far each run lies above the curve, which goes through the `reference` run.
/// None for that run, and for one without points.
///
/// The noise in a run's mean has no part in the curve, since the run's own offset
/// was free. So the two uncertainties are separate. This holds for a run of one
/// point as well.
pub fn offsets(
    model: Model,
    runs: &[Vec<Datum>],
    reference: usize,
    best: &DVector<f64>,
    scatter: &Scatter,
) -> Vec<Option<Measured>> {
    if runs.len() < 2 {
        return vec![None; runs.len()];
    }
    let count = best.len();
    let one = |k: usize| DVector::from_fn(count, |i, _| f64::from(u8::from(i == k)));
    // How much larger each parameter's uncertainty is than the sums alone give.
    let excess: Vec<f64> = (0..count)
        .map(|k| scatter.of(&scatter.shares(&one(k))).sigma / scatter.cov[(k, k)].sqrt())
        .collect();
    let cov = DMatrix::from_fn(count, count, |i, j| {
        scatter.cov[(i, j)] * excess[i] * excess[j]
    });
    let noise = scatter.separate();
    let offset = |(k, run): (usize, &Vec<Datum>)| {
        if k == reference || run.is_empty() {
            return None;
        }
        let (mut slopes, mut value, mut weight) = (DVector::zeros(count), 0.0, 0.0);
        for d in run {
            let w = d.sigma.powi(-2);
            slopes += slope(model, best, d.time) * w;
            value += (d.value - model.inner(best.as_slice(), d.time)) * w;
            weight += w;
        }
        slopes /= weight;
        // Links make a mean as uncertain as they make the curve's own level, the
        // first parameter, but never more so than a single point.
        let mean = excess[0].min(noise * (run.len() as f64).sqrt());
        let variance = mean.powi(2) / weight + slopes.dot(&(&cov * &slopes));
        Some(Measured::new(value / weight, variance.sqrt()))
    };
    runs.iter().enumerate().map(offset).collect()
}
