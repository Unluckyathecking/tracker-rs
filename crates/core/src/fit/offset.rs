//! How far each run lies from the curve.

use super::equations::slope;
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
    cov: &DMatrix<f64>,
    noise: f64,
) -> Vec<Option<Measured>> {
    let offset = |(k, run): (usize, &Vec<Datum>)| {
        if k == reference || run.is_empty() {
            return None;
        }
        let (mut slopes, mut value, mut weight) = (DVector::zeros(best.len()), 0.0, 0.0);
        for d in run {
            let w = d.sigma.powi(-2);
            slopes += slope(model, best, d.time) * w;
            value += (d.value - model.inner(best.as_slice(), d.time)) * w;
            weight += w;
        }
        slopes /= weight;
        let variance = 1.0 / weight + slopes.dot(&(cov * &slopes));
        Some(Measured::new(value / weight, variance.sqrt() * noise))
    };
    runs.iter().enumerate().map(offset).collect()
}
