//! The sums behind a least-squares fit of points in runs.

use super::{Datum, Model};
use nalgebra::{DMatrix, DVector, Dim, Dyn, Matrix, StorageMut};

/// How the curve meets the points for one choice of parameters: a row for each
/// point, in units of its uncertainty.
///
/// Every run but the first may have an offset. Taking the run's means out gives the
/// same answer as solving for that, without a column for each of what may be many
/// runs.
pub struct Meeting {
    pub slopes: DMatrix<f64>,
    pub misses: DVector<f64>,
}

impl Meeting {
    pub fn new(model: Model, runs: &[&[Datum]], p: &DVector<f64>) -> Self {
        let points: Vec<&Datum> = runs.iter().copied().flatten().collect();
        let mut slopes = DMatrix::zeros(points.len(), p.len());
        let mut misses = DVector::zeros(points.len());
        for (i, d) in points.iter().enumerate() {
            slopes.set_row(i, &(slope(model, p, d.time) / d.sigma).transpose());
            misses[i] = (d.value - model.inner(p.as_slice(), d.time)) / d.sigma;
        }
        take_means_out(runs, &mut slopes);
        take_means_out(runs, &mut misses);
        Self { slopes, misses }
    }

    pub fn normal(&self) -> DMatrix<f64> {
        self.slopes.tr_mul(&self.slopes)
    }

    pub fn chi2(&self) -> f64 {
        self.misses.norm_squared()
    }
}

/// Take from each column what an offset of each run but the first could explain.
pub fn take_means_out<C: Dim, S: StorageMut<f64, Dyn, C>>(
    runs: &[&[Datum]],
    columns: &mut Matrix<f64, Dyn, C, S>,
) {
    for mut column in columns.column_iter_mut() {
        let mut from = 0;
        for (k, run) in runs.iter().enumerate() {
            if k > 0 {
                let mut part = column.rows_mut(from, run.len());
                let weight: f64 = run.iter().map(|d| d.sigma.powi(-2)).sum();
                let sum: f64 = part.iter().zip(*run).map(|(v, d)| v / d.sigma).sum();
                for (v, d) in part.iter_mut().zip(*run) {
                    *v -= sum / weight / d.sigma;
                }
            }
            from += run.len();
        }
    }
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
