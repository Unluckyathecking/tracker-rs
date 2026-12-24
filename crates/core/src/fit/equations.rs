//! The sums behind a least-squares fit of points in runs.

use super::{Datum, Model};
use nalgebra::{DMatrix, DVector};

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

/// Typical distance of a point from the curve, less its run's offset.
pub fn rms(model: Model, runs: &[&[Datum]], p: &DVector<f64>) -> f64 {
    let all = runs.iter().enumerate();
    let misses: Vec<f64> = all
        .flat_map(|(k, run)| misses(model, run, p, k > 0))
        .collect();
    let square: f64 = misses.iter().map(|miss| miss * miss).sum();
    (square / misses.len() as f64).sqrt()
}

pub fn normal_equations(
    model: Model,
    runs: &[&[Datum]],
    p: &DVector<f64>,
) -> (DMatrix<f64>, DVector<f64>, f64) {
    let n = p.len();
    let (mut normal, mut right, mut chi2) = (DMatrix::zeros(n, n), DVector::zeros(n), 0.0);
    for (k, run) in runs.iter().enumerate() {
        let miss = misses(model, run, p, k > 0);
        let mut slopes: Vec<DVector<f64>> = run.iter().map(|d| slope(model, p, d.time)).collect();
        if k > 0 {
            // Taking a run's means out gives the same answer as solving for its own
            // offset, without a row for each of what may be many runs.
            let weight = |d: &Datum| d.sigma.powi(-2);
            let total: f64 = run.iter().map(weight).sum();
            let each = slopes.iter().zip(*run).map(|(s, d)| s * weight(d));
            let mean = each.fold(DVector::zeros(n), |sum, s| sum + s) / total;
            slopes.iter_mut().for_each(|s| *s -= &mean);
        }
        for ((slope, miss), d) in slopes.into_iter().zip(miss).zip(*run) {
            let (slope, miss) = (slope / d.sigma, miss / d.sigma);
            normal += &slope * slope.transpose();
            right += &slope * miss;
            chi2 += miss * miss;
        }
    }
    (normal, right, chi2)
}

/// How the curve at one time changes with each parameter.
pub fn slope(model: Model, p: &DVector<f64>, time: f64) -> DVector<f64> {
    DVector::from_fn(p.len(), |k, _| {
        let h = 1e-6 * p[k].abs().max(1e-3);
        let (mut up, mut down) = (p.clone(), p.clone());
        up[k] += h;
        down[k] -= h;
        (model.inner(up.as_slice(), time) - model.inner(down.as_slice(), time)) / (2.0 * h)
    })
}

/// None unless every direction is pinned down, so that no variance comes out as
/// nothing or less. Taking out each parameter's size first makes that independent of
/// units.
pub fn inverse(normal: &DMatrix<f64>) -> Option<DMatrix<f64>> {
    let size = normal.diagonal().map(f64::sqrt);
    if !size.iter().all(|s| s.is_finite() && *s > 0.0) {
        return None;
    }
    let sizes = &size * size.transpose();
    let scaled = normal.component_div(&sizes).cholesky()?.inverse();
    Some(scaled.component_div(&sizes))
}
